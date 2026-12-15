//! Modulation: 4 envelopes (ENV 1 is the amp), 10 LFOs, 8 macros and a 64-slot matrix whose
//! destinations are parameter ids (synth, FX, sidechain and dynamic EQ).

pub use crate::envelope::{EnvParams, EnvState};
use crate::math::{flush_denormal, Rng};
use std::f32::consts::TAU;

pub const NUM_ENVS: usize = 4;
pub const NUM_LFOS: usize = 10;
pub const NUM_MACROS: usize = 8;
pub const LFO_CUSTOM_POINTS: usize = 16;
pub const LFO_MAX_POINTS: usize = 64;
pub const LFO_MAX_HZ: f32 = 1000.0;
/// Graph transport: [on, grid x, grid y, point count, then x, y, curve per point, then a bus byte per point
/// when any point is on an LFO bus].
pub const LFO_GRAPH_BLOB_LEN: usize = 4 + 4 * LFO_MAX_POINTS;
/// Point modulation busses per LFO; bus `b` of LFO `l` is the matrix destination `LFO_BUS_PARAM_BASE + 8 * l + b`.
pub const LFO_BUSSES: usize = 8;
pub const LFO_BUS_PARAM_BASE: u32 = 3400;
pub const NUM_MOD_SLOTS: usize = 64;
/// 100% modulation spans the whole knob: 20 Hz..20 kHz and 0.05..1000 Hz.
pub const CUTOFF_MOD_OCT: f32 = 9.965_784;
pub const LFO_MIN_HZ: f32 = 0.01;
/// Top of the Hz rate knob (100 * knob^4); x10 reaches `LFO_MAX_HZ`.
pub const LFO_KNOB_MAX_HZ: f32 = 100.0;

/// Full knob range of a destination in the unit its modulation is applied in; 100% moves this far.
pub fn mod_span(dest: u32) -> f32 {
    match dest {
        4 | 402 => 48.0,
        3700..=3702 => 128.0,
        100..=159 => match (dest - 100) % 20 {
            3 => 8.0,
            4 => 24.0,
            5 => 2.0,
            17 => 2.0,
            18 => 1.25,
            _ => 1.0,
        },
        163 => 1.25,
        164 | 177 => 2.0,
        1360..=1399 => match (dest - 1360) % 4 {
            2 => 32.0,
            _ => 1.0,
        },
        1502 | 1902 => 6.0,
        1504 => 2.0,
        1505 => 0.75,
        2330 | 2331 => 48.0,
        230..=269 | 1100..=1159 => match dest % 10 {
            8 => 2000.0,
            9 => 4000.0,
            _ => 1.0,
        },
        200..=229 | 290..=297 => match dest % 10 {
            0 => 10_000.0_f32.log2(),
            2 | 4 => 1600.0_f32.log2(),
            1 | 5 => 2000.0,
            6 => 2.0,
            _ => 1.0,
        },
        500..=709 => match (dest - 500) % 30 {
            2 => 12.0 * 1000.0_f32.log2(),
            3 | 8 => 48.0,
            _ => 1.0,
        },
        _ => 1.0,
    }
}

/// Continuous arp knobs the matrix moves besides RATE and GATE: SWING, RATE Hz, CHANCE, velocity DECAY and
/// TARGET, pattern ACCENT.
pub const ARP_EXTRA: usize = 6;
pub const ARP_EXTRA_IDS: [u32; ARP_EXTRA] = [1505, 1903, 1912, 1921, 1922, 5017];

pub fn arp_extra_slot(dest: u32) -> Option<usize> {
    ARP_EXTRA_IDS.iter().position(|&d| d == dest)
}

pub const MOD_SLOT_PARAM_BASE: u32 = 800;
pub const MOD_SLOT_PARAM_STRIDE: u32 = 8;
pub const MOD_SLOT_OUTPUT_BASE: u32 = 1820;
pub const MOD_SLOT_AUX_CURVE_BASE: u32 = 2360;
/// Slots 32-63: 8 params each from 3000, then output 3256.. and aux curve 3288..
pub const MOD_SLOT_PARAM_BASE_HI: u32 = 3000;
pub const MOD_SLOT_OUTPUT_BASE_HI: u32 = 3256;
pub const MOD_SLOT_AUX_CURVE_BASE_HI: u32 = 3288;

/// Parameter id of field `k` (0..8) of matrix slot `slot`.
pub fn mod_slot_param_id(slot: usize, k: u32) -> u32 {
    if slot < 32 {
        MOD_SLOT_PARAM_BASE + slot as u32 * MOD_SLOT_PARAM_STRIDE + k
    } else {
        MOD_SLOT_PARAM_BASE_HI + (slot as u32 - 32) * MOD_SLOT_PARAM_STRIDE + k
    }
}

/// Any parameter of a matrix row: the 8 slot fields, OUTPUT and the aux CRV.
pub fn is_matrix_param(id: u32) -> bool {
    matches!(id, 800..=1055 | 1820..=1851 | 2360..=2391 | 3000..=3319)
}

/// (slot, field) of a matrix slot parameter id in 800..=1055 or 3000..=3255.
pub fn mod_slot_field(id: u32) -> (usize, u32) {
    if id >= MOD_SLOT_PARAM_BASE_HI {
        (
            32 + ((id - MOD_SLOT_PARAM_BASE_HI) / MOD_SLOT_PARAM_STRIDE) as usize,
            (id - MOD_SLOT_PARAM_BASE_HI) % MOD_SLOT_PARAM_STRIDE,
        )
    } else {
        (
            ((id - MOD_SLOT_PARAM_BASE) / MOD_SLOT_PARAM_STRIDE) as usize,
            (id - MOD_SLOT_PARAM_BASE) % MOD_SLOT_PARAM_STRIDE,
        )
    }
}
/// Pitch bend that reads as a full-scale source: the whole range of param 4.
pub const PITCH_BEND_RANGE_ST: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoMode {
    Normal = 0,
    ChaosLorenz = 1,
    ChaosRossler = 2,
    SampleAndHold = 3,
    Path = 4,
    Custom = 5,
}

impl LfoMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::ChaosLorenz,
            2 => Self::ChaosRossler,
            3 => Self::SampleAndHold,
            4 => Self::Path,
            5 => Self::Custom,
            _ => Self::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LfoTrig {
    Free = 0,
    Retrig = 1,
    Envelope = 2,
}

impl LfoTrig {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Retrig,
            2 => Self::Envelope,
            _ => Self::Free,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LfoParams {
    pub mode: LfoMode,
    pub shape: u8, // 0..7 for Normal
    pub trig: LfoTrig,
    pub rate_hz: f32, // Hz knob, LFO_MIN_HZ..LFO_KNOB_MAX_HZ; x10 (rate_opts bit 2) multiplies
    pub bpm_sync: bool,
    pub sync_div: u8,  // index into rhythmic divisions
    pub smooth: f32,   // 0..1
    pub phase: f32,    // 0..1
    pub delay_ms: f32, // 0..2000
    pub rise_ms: f32,  // 0..4000
    pub delay_div: u8, // with BPM and timing_sync: 0 none, else 1 + index into LFO_TIME_DIVS
    pub rise_div: u8,
    pub timing_sync: bool, // DELAY / RISE follow BPM as note values
    pub depth: f32,        // 0..1 output scale
    pub skew: f32,         // 0..1 phase warp, 0.5 neutral
    pub steps: u8,         // 0 = smooth, 2..32 = quantised levels
    pub invert: bool,
    pub direction: u8, // 0 forward, 1 reverse, 2 ping-pong
    pub mono: bool,
    pub loop_pt: u8,  // ENVELOPE loopback: 0 none (play once and hold), else 1 + graph point
    pub trip_dot: u8, // 0 straight, 1 triplet, 2 dotted
    pub host: bool,   // free-running phase anchored to the transport
    pub custom: [f32; LFO_CUSTOM_POINTS], // drawn shape, 0..1 per point
    pub graph_on: bool, // Normal type plays `graph` instead of the legacy shape
    pub rate_opts: u8, // bit 0 TRIP, bit 1 DOT: note values the rate control offers; bit 2: Hz x10
    pub swing: bool,  // synced rate follows the global swing
    pub phase_snap: bool, // PHASE snaps to the vertical grid lines
    pub sh_view: u8,  // S&H display: 2^sh_view cycles
    pub rate_scale: f32, // global LFO rate scaling, the same on every LFO
    pub graph: LfoGraph,
}

impl Default for LfoParams {
    fn default() -> Self {
        Self {
            mode: LfoMode::Normal,
            shape: 0,
            trig: LfoTrig::Retrig,
            rate_hz: 2.0,
            bpm_sync: true,
            sync_div: 4, // 1/4 note
            smooth: 0.0,
            phase: 0.0,
            delay_ms: 0.0,
            rise_ms: 0.0,
            delay_div: 0,
            rise_div: 0,
            timing_sync: true,
            depth: 1.0,
            skew: 0.5,
            steps: 0,
            invert: false,
            direction: 0,
            mono: false,
            loop_pt: 0,
            trip_dot: 0,
            host: true,
            custom: default_custom_shape(),
            graph_on: false,
            rate_opts: 0,
            swing: false,
            phase_snap: false,
            sh_view: 3,
            rate_scale: 1.0,
            graph: LfoGraph::default(),
        }
    }
}

/// reference-style LFO graph: points sorted by x with a curve tension on the segment that follows each point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LfoGraph {
    pub n: u8,
    pub grid_x: u8,
    pub grid_y: u8,
    pub x: [f32; LFO_MAX_POINTS],
    pub y: [f32; LFO_MAX_POINTS],
    pub curve: [f32; LFO_MAX_POINTS],
    /// Point modulation busses per point, a nibble each (1..=LFO_BUSSES, 0 = none): bits 0-3 move X,
    /// 4-7 move Y, 8-11 bend the curve after the point.
    pub bus: [u16; LFO_MAX_POINTS],
}

impl Default for LfoGraph {
    fn default() -> Self {
        Self::from_points(&[(0.0, 0.0, 0.0), (0.5, 1.0, 0.0), (1.0, 0.0, 0.0)])
    }
}

/// Position 0..1 along a segment bent by `curve` (-1..1); the midpoint lands at 0.5 + 0.48 * curve.
#[inline(always)]
pub fn bend_segment(t: f32, curve: f32) -> f32 {
    if curve == 0.0 {
        return t;
    }
    let c = curve.clamp(-1.0, 1.0) * 0.96;
    let a = (1.0 - c) / (1.0 + c);
    t / (t + a * (1.0 - t))
}

impl LfoGraph {
    pub const GRID_MAX: u8 = 32;

    /// Builds a valid graph from (x, y, curve) triples: values clamped, x made non-decreasing, ends pinned to 0 and 1.
    pub fn from_points(pts: &[(f32, f32, f32)]) -> Self {
        let mut g = Self {
            n: 0,
            grid_x: 8,
            grid_y: 8,
            x: [0.0; LFO_MAX_POINTS],
            y: [0.0; LFO_MAX_POINTS],
            curve: [0.0; LFO_MAX_POINTS],
            bus: [0; LFO_MAX_POINTS],
        };
        let fin = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo.max(0.0) };
        let n = pts.len().min(LFO_MAX_POINTS);
        if n < 2 {
            let y = pts.first().map(|p| fin(p.1, 0.0, 1.0)).unwrap_or(0.0);
            g.n = 2;
            g.y[0] = y;
            g.x[1] = 1.0;
            g.y[1] = y;
            return g;
        }
        let mut last = 0.0_f32;
        for (i, &(x, y, c)) in pts[..n].iter().enumerate() {
            last = fin(x, 0.0, 1.0).max(last);
            g.x[i] = last;
            g.y[i] = fin(y, 0.0, 1.0);
            g.curve[i] = fin(c, -1.0, 1.0);
        }
        g.x[0] = 0.0;
        g.x[n - 1] = 1.0;
        g.n = n as u8;
        g
    }

    pub fn len(&self) -> usize {
        (self.n as usize).clamp(2, LFO_MAX_POINTS)
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// Value at `phase`; at a vertical edge the right-hand point wins.
    #[inline]
    pub fn eval(&self, phase: f32) -> f32 {
        let p = phase.clamp(0.0, 1.0);
        let n = self.len();
        let (mut lo, mut hi) = (1, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.x[mid] <= p {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let i = lo - 1;
        if i >= n - 1 {
            return self.y[n - 1];
        }
        let w = self.x[i + 1] - self.x[i];
        let t = if w > 1e-9 { (p - self.x[i]) / w } else { 1.0 };
        self.y[i] + (self.y[i + 1] - self.y[i]) * bend_segment(t, self.curve[i])
    }

    /// Fits one bent segment between each pair of breakpoints of `f`, keeping jumps at breakpoints.
    fn fit(f: impl Fn(f32) -> f32, breaks: &[f32]) -> Self {
        const EPS: f32 = 1e-4;
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); LFO_MAX_POINTS];
        let mut n = 0;
        for w in breaks.windows(2) {
            let (a, b) = (w[0], w[1]);
            let snap = |v: f32| (v * 1024.0).round() / 1024.0;
            let (ya, yb) = (snap(f(a + EPS)), snap(f(b - EPS)));
            let d = yb - ya;
            let curve = if d.abs() > 1e-3 {
                let m = ((f(0.5 * (a + b)) - ya) / d).clamp(0.02, 0.98);
                (2.0 * m - 1.0) / 0.96
            } else {
                0.0
            };
            if n > 0 && (pts[n - 1].1 - ya).abs() < 2e-3 {
                pts[n - 1].2 = curve;
            } else if n < LFO_MAX_POINTS {
                pts[n] = (a, ya, curve);
                n += 1;
            }
            if n < LFO_MAX_POINTS {
                pts[n] = (b, yb, 0.0);
                n += 1;
            }
        }
        Self::from_points(&pts[..n])
    }

    /// Point version of a built-in legacy shape (`LfoParams::shape`).
    pub fn from_legacy_shape(shape: u8) -> Self {
        const HALVES: [f32; 3] = [0.0, 0.5, 1.0];
        const QUARTERS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];
        const EIGHTHS: [f32; 9] = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
        let mut sixteenths = [0.0_f32; 17];
        for (i, v) in sixteenths.iter_mut().enumerate() {
            *v = i as f32 / 16.0;
        }
        let breaks: &[f32] = match shape {
            0 | 7 => &HALVES,
            1 | 2 | 3 | 13 => &QUARTERS,
            4 | 5 | 12 => &EIGHTHS,
            6 => &[0.0, 0.25, 0.625, 1.0],
            8 | 9 => &[0.0, 1.0],
            10 => &[0.0, 0.125, 0.25, 0.5, 1.0],
            _ => &sixteenths,
        };
        Self::fit(|p| eval_lfo_shape(shape, p), breaks)
    }

    /// Point version of the 16-step drawn table (`LfoMode::Custom`).
    pub fn from_custom_table(table: &[f32; LFO_CUSTOM_POINTS]) -> Self {
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); LFO_CUSTOM_POINTS + 1];
        for (i, p) in pts.iter_mut().enumerate() {
            *p = (i as f32 / LFO_CUSTOM_POINTS as f32, table[i % LFO_CUSTOM_POINTS], 0.0);
        }
        Self::from_points(&pts)
    }

    pub fn has_bus(&self) -> bool {
        self.bus[..self.len()].iter().any(|&b| b != 0)
    }

    pub fn write_blob(&self, on: bool, dst: &mut [f32]) -> usize {
        let n = self.len();
        let len = if self.has_bus() { 4 + 4 * n } else { 4 + 3 * n };
        if dst.len() < len {
            return 0;
        }
        dst[0] = if on { 1.0 } else { 0.0 };
        dst[1] = self.grid_x as f32;
        dst[2] = self.grid_y as f32;
        dst[3] = n as f32;
        for i in 0..n {
            dst[4 + 3 * i] = self.x[i];
            dst[5 + 3 * i] = self.y[i];
            dst[6 + 3 * i] = self.curve[i];
        }
        if len > 4 + 3 * n {
            for i in 0..n {
                dst[4 + 3 * n + i] = self.bus[i] as f32;
            }
        }
        len
    }

    /// Returns the graph and its on flag, or None when the blob is malformed.
    pub fn from_blob(src: &[f32]) -> Option<(Self, bool)> {
        if src.len() < 4 || !src[3].is_finite() {
            return None;
        }
        let n = src[3] as usize;
        if !(2..=LFO_MAX_POINTS).contains(&n) || src.len() < 4 + 3 * n {
            return None;
        }
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); LFO_MAX_POINTS];
        for (i, p) in pts[..n].iter_mut().enumerate() {
            *p = (src[4 + 3 * i], src[5 + 3 * i], src[6 + 3 * i]);
        }
        let mut g = Self::from_points(&pts[..n]);
        g.set_grid(src[1], src[2]);
        if src.len() >= 4 + 4 * n {
            for i in 0..n {
                g.bus[i] = bus_bits(src[4 + 3 * n + i]);
            }
        }
        Some((g, src[0] >= 0.5))
    }

    pub fn set_grid(&mut self, gx: f32, gy: f32) {
        let fix = |v: f32| {
            if v.is_finite() {
                v.clamp(1.0, Self::GRID_MAX as f32) as u8
            } else {
                8
            }
        };
        self.grid_x = fix(gx);
        self.grid_y = fix(gy);
    }

    /// Patch text: `gridx,gridy;x,y,curve[,bus];x,y,curve[,bus];...`
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(16 + self.len() * 20);
        let _ = write!(out, "{},{}", self.grid_x, self.grid_y);
        for i in 0..self.len() {
            let _ = write!(out, ";{},{},{}", self.x[i], self.y[i], self.curve[i]);
            if self.bus[i] != 0 {
                let _ = write!(out, ",{}", self.bus[i]);
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let mut parts = text.trim().split(';');
        let mut grid = parts.next()?.split(',').map(|v| v.trim().parse::<f32>());
        let (gx, gy) = (grid.next()?.ok()?, grid.next()?.ok()?);
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); LFO_MAX_POINTS];
        let mut bus = [0u16; LFO_MAX_POINTS];
        let mut n = 0;
        for part in parts {
            if n >= LFO_MAX_POINTS {
                break;
            }
            let mut v = part.split(',').map(|v| v.trim().parse::<f32>());
            pts[n] = (
                v.next()?.ok()?,
                v.next()?.ok()?,
                v.next().and_then(Result::ok).unwrap_or(0.0),
            );
            bus[n] = v.next().and_then(Result::ok).map_or(0, bus_bits);
            n += 1;
        }
        if n < 2 {
            return None;
        }
        let mut g = Self::from_points(&pts[..n]);
        g.set_grid(gx, gy);
        g.bus = bus;
        Some(g)
    }

    /// `with_bus_offsets(off).eval(phase)` without building the moved graph.
    pub fn eval_with_bus(&self, phase: f32, off: &[f32]) -> f32 {
        let p = phase.clamp(0.0, 1.0);
        let n = self.len();
        let at = |b: u16| {
            if b == 0 {
                0.0
            } else {
                off.get((b as usize - 1) % LFO_BUSSES).copied().unwrap_or(0.0)
            }
        };
        let pt = |i: usize, xl: f32| {
            let b = self.bus[i];
            let x = if i > 0 && i + 1 < n {
                (self.x[i] + at(b & 15)).clamp(xl, self.x[i + 1])
            } else {
                self.x[i]
            };
            (
                x,
                (self.y[i] + at((b >> 4) & 15)).clamp(0.0, 1.0),
                (self.curve[i] + at((b >> 8) & 15)).clamp(-1.0, 1.0),
            )
        };
        let mut a = pt(0, 0.0);
        for i in 1..n {
            let b = pt(i, a.0);
            if b.0 > p {
                let w = b.0 - a.0;
                let t = if w > 1e-9 { (p - a.0) / w } else { 1.0 };
                return a.1 + (b.1 - a.1) * bend_segment(t, a.2);
            }
            a = b;
        }
        a.1
    }

    /// The graph with each bus-assigned point moved by its bus offset; x stays between its neighbours.
    pub fn with_bus_offsets(&self, off: &[f32; LFO_BUSSES]) -> Self {
        let mut g = *self;
        let n = self.len();
        let at = |b: u16| {
            if b == 0 {
                0.0
            } else {
                off[(b as usize - 1) % LFO_BUSSES]
            }
        };
        for i in 0..n {
            let b = self.bus[i];
            g.y[i] = (g.y[i] + at((b >> 4) & 15)).clamp(0.0, 1.0);
            g.curve[i] = (g.curve[i] + at((b >> 8) & 15)).clamp(-1.0, 1.0);
            if i > 0 && i + 1 < n {
                g.x[i] = (g.x[i] + at(b & 15)).clamp(g.x[i - 1], self.x[i + 1]);
            }
        }
        g
    }
}

fn bus_bits(v: f32) -> u16 {
    let b = if v.is_finite() { v.clamp(0.0, 4095.0) as u16 } else { 0 };
    let ok = |s: u16| ((b >> s) & 15) as usize <= LFO_BUSSES;
    if ok(0) && ok(4) && ok(8) {
        b
    } else {
        0
    }
}

/// Song position in beats as the swung notes hear it: of each pair of `div` beat notes the first lasts `1 + swing`, the second `1 - swing`.
pub fn swing_beats(beats: f64, swing: f32, div: f32) -> f64 {
    let s = swing.clamp(0.0, 0.75) as f64;
    if s <= 0.0 {
        return beats;
    }
    let k = 1.0 / (2.0 * div.max(1e-3) as f64);
    let pair = (beats * k).floor();
    let t = beats * k - pair;
    let u = if t < 0.5 * (1.0 + s) {
        t / (1.0 + s)
    } else {
        0.5 + (t - 0.5 * (1.0 + s)) / (1.0 - s)
    };
    (pair + u) / k
}

/// Clock time (in beats) at which the swung grid reaches `beats`: the inverse of `swing_beats`.
pub fn swing_time(beats: f64, swing: f32, div: f32) -> f64 {
    let s = swing.clamp(0.0, 0.75) as f64;
    if s <= 0.0 {
        return beats;
    }
    let k = 1.0 / (2.0 * div.max(1e-3) as f64);
    let pair = (beats * k).floor();
    let u = beats * k - pair;
    let t = if u < 0.5 {
        u * (1.0 + s)
    } else {
        0.5 * (1.0 + s) + (u - 0.5) * (1.0 - s)
    };
    (pair + t) / k
}

/// Rate factor of a swung clock at `beats`: the slope of `swing_beats`.
pub fn swing_rate(beats: f64, swing: f32, div: f32) -> f32 {
    let s = swing.clamp(0.0, 0.75);
    if s <= 0.0 {
        return 1.0;
    }
    let t = (beats / (2.0 * div.max(1e-3) as f64)).rem_euclid(1.0) as f32;
    if t < 0.5 * (1.0 + s) {
        1.0 / (1.0 + s)
    } else {
        1.0 / (1.0 - s)
    }
}

/// Hz of the reference synth's free rate knob at 0..1 (x10 multiplies).
pub fn ref_rate_hz(knob: f32, x10: bool) -> f32 {
    100.0 * knob.clamp(0.0, 1.0).powi(4) * if x10 { 10.0 } else { 1.0 }
}

/// Sync division index of the reference synth's synced rate, stored as the knob's Hz value: the knob
/// steps through 32 bars (128 beats) down to 1/128 (1/32 beat), halving each step.
pub fn ref_sync_div(stored_hz: f32) -> u8 {
    // the knob labels floor: 0.125 (j = 1.75) is still 16 bars
    let step = (14.0 * (stored_hz.max(0.0) / 100.0).powf(0.25) + 1e-4)
        .floor()
        .clamp(0.0, 12.0);
    let beats = (7.0 - step).exp2();
    SYNC_BEATS.iter().position(|&b| (b - beats).abs() < 1e-6).unwrap_or(0) as u8
}

impl LfoParams {
    pub fn hz_scale(&self) -> f32 {
        if self.rate_opts & 4 != 0 {
            10.0
        } else {
            1.0
        }
    }

    /// PHASE as stored: on the vertical grid lines while `phase_snap` is on.
    pub fn snapped_phase(&self, v: f32) -> f32 {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        if !self.phase_snap {
            return v;
        }
        let gx = self.graph.grid_x.max(1) as f32;
        (v * gx).round() / gx
    }

    /// The graph the editor shows: the stored points, or the legacy shape as points.
    pub fn graph_view(&self) -> LfoGraph {
        if self.graph_on {
            return self.graph;
        }
        let mut g = if self.mode == LfoMode::Custom {
            LfoGraph::from_custom_table(&self.custom)
        } else {
            LfoGraph::from_legacy_shape(self.shape)
        };
        g.grid_x = self.graph.grid_x;
        g.grid_y = self.graph.grid_y;
        g
    }

    /// The loopback point's index; the last point (or none) means no loopback.
    pub fn loop_index(&self) -> Option<usize> {
        let i = (self.loop_pt as usize).checked_sub(1)?;
        (self.graph_on && i + 1 < self.graph.len()).then_some(i)
    }

    /// Where the loop restarts: the loopback point's x.
    pub fn loop_x(&self) -> Option<f32> {
        self.loop_index().map(|i| self.graph.x[i])
    }

    /// Loopback at the point at or nearest `x` (>= 0.999: none). The LFO plays its graph from then on.
    pub fn set_loop_x(&mut self, x: f32) {
        if !(x < 0.999) {
            self.loop_pt = 0;
            return;
        }
        if !self.graph_on {
            self.graph = self.graph_view();
            self.graph_on = true;
            if self.mode == LfoMode::Custom {
                self.mode = LfoMode::Normal;
            }
        }
        self.loop_pt = nearest_loop_point(&self.graph, x).map_or(0, |i| i as u8 + 1);
    }
}

/// The point at or nearest `x` that can be a loopback point (any but the last).
pub fn nearest_loop_point(g: &LfoGraph, x: f32) -> Option<usize> {
    let n = g.len().checked_sub(1)?;
    (0..n).min_by(|&a, &b| (g.x[a] - x).abs().total_cmp(&(g.x[b] - x).abs()))
}

impl crate::BassSynthEngine {
    pub fn lfo_graph_blob(&self, lfo: usize, dst: &mut [f32]) -> usize {
        match self.params.lfo_params.get(lfo) {
            Some(p) => p.graph_view().write_blob(p.graph_on, dst),
            None => 0,
        }
    }

    pub fn set_lfo_graph_blob(&mut self, lfo: usize, src: &[f32]) -> bool {
        let (Some(p), Some((g, on))) = (self.params.lfo_params.get_mut(lfo), LfoGraph::from_blob(src)) else {
            return false;
        };
        p.graph = g;
        p.graph_on = on;
        true
    }

    /// The keyboard's swing division: LFO swing, ARP and CLIP grids.
    pub fn set_swing_div(&mut self, i: u8) {
        self.params.swing_div = i.min(SWING_DIV_BEATS.len() as u8 - 1);
        self.params.arp_params.swing_div = SWING_DIV_BEATS[self.params.swing_div as usize];
        self.params.clip_params.swing_div = self.params.arp_params.swing_div;
    }

    pub fn reset_lfo_graphs(&mut self) {
        self.set_swing_div(DEFAULT_SWING_DIV);
        for p in &mut self.params.lfo_params {
            p.graph = LfoGraph::default();
            p.graph_on = false;
            p.rate_opts = 0;
            p.rate_scale = 1.0;
            p.timing_sync = false;
            p.delay_div = 0;
            p.rise_div = 0;
            p.loop_pt = 0;
        }
    }
}

pub fn default_custom_shape() -> [f32; LFO_CUSTOM_POINTS] {
    let mut pts = [0.0; LFO_CUSTOM_POINTS];
    for (i, p) in pts.iter_mut().enumerate() {
        *p = 1.0 - i as f32 / (LFO_CUSTOM_POINTS - 1) as f32;
    }
    pts
}

pub fn eval_custom_shape(pts: &[f32; LFO_CUSTOM_POINTS], phase: f32) -> f32 {
    let x = phase.clamp(0.0, 1.0) * LFO_CUSTOM_POINTS as f32;
    let i0 = (x as usize).min(LFO_CUSTOM_POINTS - 1);
    let i1 = (i0 + 1) % LFO_CUSTOM_POINTS;
    let f = x - i0 as f32;
    pts[i0] + (pts[i1] - pts[i0]) * f
}

/// Beats per cycle: 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32, 8 bars, 1/64, 16 bars, 32 bars, 1/128
pub const SYNC_BEATS: [f32; 15] = [
    16.0,
    8.0,
    4.0,
    2.0,
    1.0,
    0.5,
    1.0 / 3.0,
    0.25,
    1.0 / 6.0,
    0.125,
    32.0,
    0.0625,
    64.0,
    128.0,
    0.03125,
];
pub const LFO_SYNC_DIVS: u8 = SYNC_BEATS.len() as u8;

/// Position of the Hz RATE knob (0.01 + 99.99 * t^4) for `hz`.
pub fn lfo_rate_knob(hz: f32) -> f32 {
    ((hz - LFO_MIN_HZ) / (LFO_KNOB_MAX_HZ - LFO_MIN_HZ))
        .clamp(0.0, 1.0)
        .sqrt()
        .sqrt()
}

pub fn lfo_rate_from_knob(t: f32) -> f32 {
    LFO_MIN_HZ + (LFO_KNOB_MAX_HZ - LFO_MIN_HZ) * t.clamp(0.0, 1.0).powi(4)
}

/// Rate multiplier for a matrix offset of `k` knob fractions on RATE: the knob moves along its curve (synced,
/// one note value per 1/14), and the modulated rate stays on the knob.
pub fn lfo_rate_mod_mul(p: &LfoParams, k: f32) -> f32 {
    if p.bpm_sync {
        let j = 7.0 - (sync_beats(p) * p.rate_scale).log2();
        ((j + 14.0 * k).clamp(j.min(0.0), j.max(14.0)) - j).exp2()
    } else {
        let hz = p.rate_hz.clamp(LFO_MIN_HZ, LFO_KNOB_MAX_HZ);
        lfo_rate_from_knob(lfo_rate_knob(hz) + k) / hz
    }
}

pub fn sync_beats(p: &LfoParams) -> f32 {
    let b = SYNC_BEATS[(p.sync_div as usize).min(SYNC_BEATS.len() - 1)];
    let b = match p.trip_dot {
        1 => b * 2.0 / 3.0,
        2 => b * 1.5,
        _ => b,
    };
    b / p.rate_scale
}

/// Matrix offsets an LFO reads each tick: smooth, phase, delay, rise (fractions of each knob), then the point
/// busses, then depth, skew, steps and invert.
pub const LFO_MOD_SMOOTH: usize = 0;
pub const LFO_MOD_PHASE: usize = 1;
pub const LFO_MOD_DELAY: usize = 2;
pub const LFO_MOD_RISE: usize = 3;
/// First point-bus offset: bus `b` of an LFO is field `LFO_MOD_BUS + b`.
pub const LFO_MOD_BUS: usize = 4;
pub const LFO_MOD_DEPTH: usize = LFO_MOD_BUS + LFO_BUSSES;
pub const LFO_MOD_SKEW: usize = LFO_MOD_DEPTH + 1;
pub const LFO_MOD_STEPS: usize = LFO_MOD_DEPTH + 2;
pub const LFO_MOD_INVERT: usize = LFO_MOD_DEPTH + 3;
pub const LFO_MOD_FIELDS: usize = LFO_MOD_DEPTH + 4;

/// Note values DELAY and RISE step through while BPM is on, short to long (`SYNC_BEATS` indices); knob 0 is none.
pub const LFO_TIME_DIVS: [u8; 13] = [14, 11, 9, 7, 5, 4, 3, 2, 1, 0, 10, 12, 13];

/// Swing division choices in beats: 1/2 .. 1/128; swing delays every second note of this length.
pub const SWING_DIV_BEATS: [f32; 7] = [2.0, 1.0, 0.5, 0.25, 0.125, 0.0625, 0.03125];
pub const DEFAULT_SWING_DIV: u8 = 3;

impl LfoParams {
    /// DELAY and RISE in seconds: note values at `bpm` while BPM and timing sync are on, otherwise ms.
    pub fn timing_secs(&self, bpm: f32, m: Option<&[f32; LFO_MOD_FIELDS]>) -> (f32, f32) {
        let (md, mr) = m.map_or((0.0, 0.0), |m| (m[LFO_MOD_DELAY], m[LFO_MOD_RISE]));
        if self.bpm_sync && self.timing_sync {
            let n = LFO_TIME_DIVS.len() as f32;
            let at = |div: u8, o: f32| {
                let i = (div as f32 + o * n).round().clamp(0.0, n) as usize;
                if i == 0 {
                    0.0
                } else {
                    SYNC_BEATS[LFO_TIME_DIVS[i - 1] as usize] * 60.0 / bpm.max(1.0)
                }
            };
            (at(self.delay_div, md), at(self.rise_div, mr))
        } else {
            (
                (self.delay_ms + md * 2000.0).clamp(0.0, 2000.0) * 0.001,
                (self.rise_ms + mr * 4000.0).clamp(0.0, 4000.0) * 0.001,
            )
        }
    }
}

/// The DELAY / RISE note value (1 + index into `LFO_TIME_DIVS`) closest to `secs` at `bpm`; 0 when shorter than half the first.
pub fn nearest_time_div(secs: f32, bpm: f32) -> u8 {
    let beats = secs * bpm.max(1.0) / 60.0;
    if beats <= 0.5 * SYNC_BEATS[LFO_TIME_DIVS[0] as usize] {
        return 0;
    }
    let err = |i: u8| (SYNC_BEATS[i as usize].log2() - beats.log2()).abs();
    let best = (0..LFO_TIME_DIVS.len()).min_by(|&a, &b| err(LFO_TIME_DIVS[a]).total_cmp(&err(LFO_TIME_DIVS[b])));
    best.map_or(0, |k| k as u8 + 1)
}

/// A chaos LFO's attractor state. The LFO and its figure preview both step it with `advance` and show it with `vis`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChaosPoint {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl ChaosPoint {
    /// Where the figure preview starts before it settles.
    pub fn start(mode: LfoMode) -> Self {
        if mode == LfoMode::ChaosLorenz {
            Self {
                x: 1.0,
                y: 1.0,
                z: 20.0,
            }
        } else {
            Self {
                x: 4.0,
                y: -4.0,
                z: 0.05,
            }
        }
    }

    /// Integrates `adv` LFO cycles of the Lorenz (sigma 10, rho 28, beta 8/3) or Rossler (0.2, 0.2, 5.7) flow.
    pub fn advance(&mut self, mode: LfoMode, adv: f32) {
        match mode {
            LfoMode::ChaosLorenz => {
                let (n, step) = sub_steps(adv * 0.35, 0.012);
                let sigma = 10.0_f32;
                let rho = 28.0_f32;
                let beta = 8.0 / 3.0_f32;
                for _ in 0..n {
                    let dx = sigma * (self.y - self.x);
                    let dy = self.x * (rho - self.z) - self.y;
                    let dz = self.x * self.y - beta * self.z;
                    self.x = (self.x + dx * step).clamp(-30.0, 30.0);
                    self.y = (self.y + dy * step).clamp(-35.0, 35.0);
                    self.z = (self.z + dz * step).clamp(0.0, 55.0);
                    if !self.x.is_finite() || (self.x.abs() + self.y.abs() < 1e-4) {
                        *self = Self { x: 0.2, y: 0.1, z: 1.0 };
                    }
                }
            }
            LfoMode::ChaosRossler => {
                let (n, step) = sub_steps(adv * 2.4, 0.03);
                let a = 0.2_f32;
                let b = 0.2_f32;
                let c = 5.7_f32;
                for _ in 0..n {
                    if self.x.abs() + self.y.abs() < 1.0 {
                        self.x = 4.0;
                        self.y = -4.0;
                    }
                    let dx = -self.y - self.z;
                    let dy = self.x + a * self.y;
                    let dz = b + self.z * (self.x - c);
                    self.x = (self.x + dx * step).clamp(-20.0, 20.0);
                    self.y = (self.y + dy * step).clamp(-20.0, 20.0);
                    self.z = (self.z + dz * step).clamp(-5.0, 30.0);
                }
            }
            _ => {}
        }
    }

    /// Display position in 0..1: x is the main output, y the second output.
    pub fn vis(&self, mode: LfoMode) -> (f32, f32) {
        let (x, y) = if mode == LfoMode::ChaosLorenz {
            ((self.x / 22.0) * 0.5 + 0.5, self.z / 48.0)
        } else {
            ((self.x / 14.0) * 0.5 + 0.5, (self.y / 14.0) * 0.5 + 0.5)
        };
        (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
    }
}

/// Points in a chaos figure preview.
pub const CHAOS_FIGURE_POINTS: usize = 1024;
/// LFO cycles between figure points; the live tail uses the same spacing.
pub const CHAOS_FIGURE_STEP: f32 = 1.0 / 32.0;
const CHAOS_FIGURE_SETTLE: usize = 256;

/// The display positions of `start` advanced `step` cycles per point: what the LFO itself would show.
pub fn chaos_trace(mode: LfoMode, start: ChaosPoint, step: f32, out: &mut [(f32, f32)]) {
    let mut c = start;
    for o in out {
        c.advance(mode, step);
        *o = c.vis(mode);
    }
}

/// The attractor's shape for the display, computed once per type: a settled run of `CHAOS_FIGURE_POINTS`.
/// Rate only sets how fast the LFO travels this figure, so the figure does not depend on it.
pub fn chaos_figure(mode: LfoMode) -> &'static [(f32, f32)] {
    use std::sync::OnceLock;
    static FIGURES: [OnceLock<Vec<(f32, f32)>>; 2] = [OnceLock::new(), OnceLock::new()];
    let k = match mode {
        LfoMode::ChaosLorenz => 0,
        LfoMode::ChaosRossler => 1,
        _ => return &[],
    };
    FIGURES[k].get_or_init(|| {
        let mut c = ChaosPoint::start(mode);
        for _ in 0..CHAOS_FIGURE_SETTLE {
            c.advance(mode, CHAOS_FIGURE_STEP);
        }
        let mut out = vec![(0.0, 0.0); CHAOS_FIGURE_POINTS];
        chaos_trace(mode, c, CHAOS_FIGURE_STEP, &mut out);
        out
    })
}

/// Points in an LFO's live tail.
pub const LFO_TAIL_LEN: usize = 128;
/// S&H levels a tail keeps (the most `sh_view` shows).
const SH_LEVELS: usize = 8;

/// LFO cycles a live tail spans; 0 for types without one.
pub fn lfo_tail_cycles(mode: LfoMode) -> f32 {
    match mode {
        LfoMode::ChaosLorenz | LfoMode::ChaosRossler => CHAOS_FIGURE_STEP * LFO_TAIL_LEN as f32,
        LfoMode::Path => 0.5,
        _ => 0.0,
    }
}

/// An LFO's recent display positions, recorded on the audio clock: one point per `lfo_tail_cycles / LFO_TAIL_LEN`
/// cycles for chaos and path, the held levels for S&H.
#[derive(Clone, Copy, Debug)]
pub struct LfoTail {
    mode: LfoMode,
    x: [f32; LFO_TAIL_LEN],
    y: [f32; LFO_TAIL_LEN],
    head: usize,
    len: usize,
    acc: f32,
    levels: [f32; SH_LEVELS],
    n_levels: usize,
    last_x: f32,
}

impl Default for LfoTail {
    fn default() -> Self {
        Self {
            mode: LfoMode::Normal,
            x: [0.0; LFO_TAIL_LEN],
            y: [0.0; LFO_TAIL_LEN],
            head: 0,
            len: 0,
            acc: 0.0,
            levels: [0.0; SH_LEVELS],
            n_levels: 0,
            last_x: 0.0,
        }
    }
}

impl LfoTail {
    /// One audio sample of an LFO of type `mode` at display position (x, y), moving `adv` cycles per sample.
    pub fn record(&mut self, mode: LfoMode, x: f32, y: f32, adv: f32) {
        if mode != self.mode {
            *self = Self {
                mode,
                ..Self::default()
            };
        }
        if mode == LfoMode::SampleAndHold {
            let n = self.n_levels;
            if n == 0 || y != self.levels[(n - 1) % SH_LEVELS] || x < self.last_x - 0.5 {
                self.levels[n % SH_LEVELS] = y;
                self.n_levels = n + 1;
                if self.n_levels >= 2 * SH_LEVELS {
                    self.n_levels -= SH_LEVELS;
                }
            }
            self.last_x = x;
            return;
        }
        let spacing = lfo_tail_cycles(mode) / LFO_TAIL_LEN as f32;
        if spacing <= 0.0 {
            return;
        }
        self.acc += adv;
        if self.len > 0 && self.acc < spacing {
            return;
        }
        self.acc = (self.acc - spacing).clamp(0.0, spacing);
        self.x[self.head] = x;
        self.y[self.head] = y;
        self.head = (self.head + 1) % LFO_TAIL_LEN;
        self.len = (self.len + 1).min(LFO_TAIL_LEN);
    }

    /// The tail's points, oldest first.
    pub fn points(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        let start = (self.head + LFO_TAIL_LEN - self.len) % LFO_TAIL_LEN;
        (0..self.len).map(move |i| {
            let k = (start + i) % LFO_TAIL_LEN;
            (self.x[k].clamp(0.0, 1.0), self.y[k].clamp(0.0, 1.0))
        })
    }

    /// What the display draws for LFO `p` now at (x, y): the live dot, then the tail as (x, y) pairs, in 0..1.
    /// S&H shows its last `2^sh_view` held levels as steps, the dot on the newest. Returns the floats written.
    pub fn write(&self, p: &LfoParams, x: f32, y: f32, out: &mut [f32]) -> usize {
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        if out.len() < 2 {
            return 0;
        }
        if p.mode != self.mode {
            out[..2].copy_from_slice(&[x, y]);
            return 2;
        }
        let mut n = 2;
        let mut put = |a: f32, b: f32| {
            if n + 2 <= out.len() {
                out[n] = a;
                out[n + 1] = b;
                n += 2;
            }
        };
        if p.mode == LfoMode::SampleAndHold {
            let steps = 1usize << p.sh_view.min(3);
            let k = self.n_levels.min(steps);
            for s in 0..k {
                let v = self.levels[(self.n_levels - k + s) % SH_LEVELS];
                put(s as f32 / steps as f32, v);
                put((s + 1) as f32 / steps as f32, v);
            }
            out[..2].copy_from_slice(&[(k.max(1) - 1) as f32 / steps as f32 + x / steps as f32, y]);
        } else {
            for (a, b) in self.points() {
                put(a, b);
            }
            out[..2].copy_from_slice(&[x, y]);
        }
        n
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LfoState {
    /// Position in the cycle; f64 so slow cycles keep their length.
    pub phase: f64,
    pub value: f32,
    pub x_vis: f32,
    pub y_vis: f32,
    /// Second output ("LFO n Y"): Path y, chaos second axis, otherwise the main output.
    pub y_out: f32,
    smoothed: f32,
    smoothed_y: f32,
    hold_y: f32,
    seed: u32,
    notes: u32,
    sh_val: f32,
    finished: bool,
    reversing: bool,
    sh_fresh: bool,
    sh_ext: bool,
    snap: bool,
    hold: f32,
    hold_set: bool,
    age_s: f64,
    chaos: ChaosPoint,
}

impl Default for LfoState {
    fn default() -> Self {
        Self {
            phase: 0.0,
            value: 0.0,
            x_vis: 0.0,
            y_vis: 0.0,
            y_out: 0.0,
            smoothed: 0.0,
            smoothed_y: 0.0,
            hold_y: 0.0,
            seed: 0,
            notes: 0,
            sh_val: 0.0,
            finished: false,
            reversing: false,
            sh_fresh: true,
            sh_ext: false,
            snap: true,
            hold: 0.0,
            hold_set: false,
            age_s: 0.0,
            chaos: ChaosPoint { x: 0.1, y: 0.0, z: 0.0 },
        }
    }
}

fn seed_unit(seed: u32, k: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 8_388_608.0 - 1.0
}

/// Splits an ODE step longer than `max` into equal sub-steps (at most 64).
#[inline]
fn sub_steps(step: f32, max: f32) -> (usize, f32) {
    let n = (step / max).ceil().clamp(1.0, 64.0);
    (n as usize, (step / n).min(max))
}

impl LfoState {
    /// A state whose chaos attractors start and restart from points of their own, so voices drift apart.
    pub fn with_seed(seed: u32) -> Self {
        let mut s = Self {
            seed: seed.wrapping_add(1),
            ..Self::default()
        };
        s.chaos.x += 0.05 * seed_unit(s.seed, 0);
        s
    }

    fn restart_chaos(&mut self, mode: LfoMode) {
        self.notes = self.notes.wrapping_add(1);
        let k = self.notes.wrapping_mul(3);
        let (a, b, c) = (
            seed_unit(self.seed, k),
            seed_unit(self.seed, k + 1),
            seed_unit(self.seed, k + 2),
        );
        self.chaos = if mode == LfoMode::ChaosLorenz {
            ChaosPoint {
                x: 1.0 + 4.0 * a,
                y: 1.0 + 4.0 * b,
                z: 20.0 + 4.0 * c,
            }
        } else {
            ChaosPoint {
                x: 4.0 + 2.0 * a,
                y: -4.0 + 2.0 * b,
                z: 0.05 + 0.05 * c.abs(),
            }
        };
    }

    /// A new note: DELAY, RISE and SMOOTH start over; RETRIG and ENVELOPE also restart the cycle.
    pub fn note_on(&mut self, p: &LfoParams) {
        self.age_s = 0.0;
        self.hold_set = false;
        self.snap = true;
        if p.trig != LfoTrig::Free {
            self.phase = p.phase as f64;
            self.finished = false;
            self.reversing = false;
            self.sh_fresh = true;
            if matches!(p.mode, LfoMode::ChaosLorenz | LfoMode::ChaosRossler) {
                self.restart_chaos(p.mode);
            }
        }
    }

    /// FREE mode: the engine clock supplies the phase and the S&H step value.
    pub fn sync_free(&mut self, phase: f64, sh: f32) {
        self.phase = phase;
        self.sh_val = sh;
        self.sh_ext = true;
    }

    pub fn set_free_sh(&mut self, sh: f32) {
        self.sh_val = sh;
        self.sh_ext = true;
    }

    /// FREE mode: the position the shared clock dictates, including the ping-pong pass.
    pub fn set_free_position(&mut self, phase: f64, odd_cycle: bool) {
        self.phase = phase;
        self.reversing = odd_cycle;
    }

    pub fn effective_rate_hz(p: &LfoParams, bpm: f32) -> f32 {
        if p.bpm_sync {
            (bpm.max(1.0) / 60.0) / sync_beats(p)
        } else {
            (p.rate_hz * p.hz_scale() * p.rate_scale).clamp(LFO_MIN_HZ, LFO_MAX_HZ)
        }
    }

    /// Tick at control rate (`dt` seconds). Returns output in [0, 1].
    pub fn tick(&mut self, p: &LfoParams, bpm: f32, dt: f32, rate_mul: f32, rng: &mut Rng) -> f32 {
        self.tick_mod(p, None, bpm, dt, rate_mul, rng)
    }

    /// `tick` with matrix offsets on smooth, delay, rise, the point busses and depth / skew / steps /
    /// invert (`m`), read in place. PHASE is applied by the caller before the tick.
    pub fn tick_mod(
        &mut self,
        p: &LfoParams,
        m: Option<&[f32; LFO_MOD_FIELDS]>,
        bpm: f32,
        dt: f32,
        rate_mul: f32,
        rng: &mut Rng,
    ) -> f32 {
        let rate = Self::effective_rate_hz(p, bpm) * rate_mul;
        let (delay_s, rise_s) = p.timing_secs(bpm, m);
        let md = |k: usize| m.map_or(0.0, |m| m[k]);
        let skew = (p.skew + md(LFO_MOD_SKEW)).clamp(0.0, 1.0);
        let steps_f = p.steps as f32 + md(LFO_MOD_STEPS) * 32.0;
        let steps = if steps_f < 2.0 { 0 } else { steps_f.min(32.0) as u8 };
        // A switch destination: knob plus row, on from the middle up, so either polarity can flip it
        let invert = (p.invert as u8 as f32 + md(LFO_MOD_INVERT)) >= 0.5;
        let depth = (p.depth + md(LFO_MOD_DEPTH)).clamp(0.0, 1.0);
        let env = p.trig == LfoTrig::Envelope;
        // ENVELOPE waits at its start until DELAY is over
        let adv = if env && self.age_s < delay_s as f64 {
            0.0
        } else {
            rate as f64 * dt as f64
        };
        let bus = match m {
            Some(m) if p.graph_on && m[LFO_MOD_BUS..LFO_MOD_BUS + LFO_BUSSES].iter().any(|&b| b != 0.0) => {
                Some(&m[LFO_MOD_BUS..LFO_MOD_BUS + LFO_BUSSES])
            }
            _ => None,
        };
        let sh_ext = std::mem::take(&mut self.sh_ext);
        let raw = match p.mode {
            LfoMode::Normal | LfoMode::Custom => {
                let lb = p.loop_x().map_or(1.0, |x| x.clamp(0.0, 1.0)) as f64;
                // ENVELOPE ping-pong bounces inside the loop: lb -> 1, then 1 -> lb
                let env_pp = env && p.direction == 2;
                if !self.finished {
                    self.phase += adv;
                    if self.phase >= 1.0 {
                        if env {
                            // the loop is the drawn region: x from lb to 1, or from lb down to 0 when reversed
                            let (start, len) = if p.direction == 1 {
                                (1.0 - lb, lb)
                            } else {
                                (lb, 1.0 - lb)
                            };
                            if lb < 0.999 && len > 1e-3 {
                                self.phase = start + (self.phase - 1.0) % len;
                                if env_pp {
                                    self.reversing = !self.reversing;
                                }
                            } else {
                                self.phase = 1.0;
                                self.finished = true;
                            }
                        } else {
                            self.phase = self.phase.fract();
                            self.reversing = !self.reversing;
                        }
                    }
                }
                let reversed = p.direction == 1 || (p.direction == 2 && self.reversing && !env_pp);
                let graph = |x: f32| {
                    let ph = skew_phase(x, skew);
                    if p.graph_on {
                        match bus {
                            Some(b) => p.graph.eval_with_bus(ph, b),
                            None => p.graph.eval(ph),
                        }
                    } else if p.mode == LfoMode::Custom {
                        eval_custom_shape(&p.custom, ph)
                    } else {
                        eval_lfo_shape(p.shape, ph)
                    }
                };
                let x = if env_pp && self.reversing {
                    lb + 1.0 - self.phase
                } else if reversed {
                    1.0 - self.phase
                } else {
                    self.phase
                } as f32;
                let v = graph(x);
                // before DELAY and during RISE the output holds the graph's left-most point
                if !self.hold_set {
                    self.hold = graph(0.0);
                    self.hold_set = true;
                }
                self.x_vis = x;
                self.y_vis = v;
                v
            }
            LfoMode::ChaosLorenz | LfoMode::ChaosRossler => {
                self.chaos.advance(p.mode, adv as f32);
                (self.x_vis, self.y_vis) = self.chaos.vis(p.mode);
                self.x_vis
            }
            LfoMode::SampleAndHold => {
                if sh_ext {
                    self.sh_fresh = false;
                } else if !self.finished {
                    self.phase += adv;
                }
                if !self.finished && (self.phase >= 1.0 || self.sh_fresh) {
                    // ENVELOPE: one step, then hold
                    if env && self.phase >= 1.0 {
                        self.phase = 1.0;
                        self.finished = true;
                    } else {
                        self.phase = self.phase.fract();
                        self.sh_val = rng.next_f32();
                    }
                    self.sh_fresh = false;
                }
                self.x_vis = self.phase as f32;
                self.y_vis = self.sh_val;
                self.sh_val
            }
            LfoMode::Path => {
                // 2D Lissajous path: the main output is x, LFO Y is y
                if !self.finished {
                    self.phase += adv;
                    if self.phase >= 1.0 {
                        if env {
                            self.phase = 1.0;
                            self.finished = true;
                        } else {
                            self.phase = self.phase.fract();
                        }
                    }
                }
                let (px, py) = path_point(self.phase as f32);
                self.x_vis = px;
                self.y_vis = py;
                px
            }
        };

        let smooth = m.map_or(p.smooth, |m| (p.smooth + m[LFO_MOD_SMOOTH]).clamp(0.0, 1.0));
        let sm = if smooth <= 1e-4 {
            0.0
        } else {
            (-dt / (smooth * smooth * 0.12 + 1e-5)).exp()
        };
        self.age_s += dt as f64;
        let since = (self.age_s - delay_s as f64) as f32;
        let fade = if since <= 0.0 {
            0.0
        } else if rise_s > 5e-4 {
            (since / rise_s).min(1.0)
        } else {
            1.0
        };
        let aux = match p.mode {
            LfoMode::ChaosLorenz | LfoMode::ChaosRossler => Some(self.y_vis.clamp(0.0, 1.0)),
            LfoMode::Path => Some(self.y_vis),
            _ => None,
        };
        if !self.hold_set {
            self.hold = raw;
            self.hold_set = true;
            self.hold_y = aux.unwrap_or(raw);
        }
        let post = |mut x: f32| {
            if steps >= 2 {
                let n = (steps - 1) as f32;
                x = (x.clamp(0.0, 1.0) * n).round() / n;
            }
            if invert {
                1.0 - x
            } else {
                x
            }
        };
        let held = post(self.hold);
        let raw = (held + (post(raw) - held) * fade) * depth;
        if self.snap {
            self.smoothed = raw;
        }
        self.smoothed = flush_denormal(self.smoothed * sm + raw * (1.0 - sm));
        self.value = self.smoothed;
        if let Some(y) = aux {
            let held = post(self.hold_y);
            let y = (held + (post(y) - held) * fade) * depth;
            if self.snap {
                self.smoothed_y = y;
            }
            self.smoothed_y = flush_denormal(self.smoothed_y * sm + y * (1.0 - sm));
            self.y_out = self.smoothed_y;
        } else {
            self.y_out = self.value;
        }
        self.snap = false;
        self.value
    }
}

/// Point of the Path LFO's 2D curve at `phase`: (main output, LFO Y).
#[inline(always)]
pub fn path_point(phase: f32) -> (f32, f32) {
    let a = TAU * phase;
    (0.5 + 0.45 * a.sin(), 0.5 + 0.45 * (2.0 * a + 0.5).cos())
}

#[inline(always)]
pub fn skew_phase(phase: f32, skew: f32) -> f32 {
    let k = skew.clamp(0.02, 0.98);
    if (k - 0.5).abs() < 1e-3 {
        phase
    } else if phase < k {
        0.5 * phase / k
    } else {
        0.5 + 0.5 * (phase - k) / (1.0 - k)
    }
}

pub fn eval_lfo_shape(shape: u8, phase: f32) -> f32 {
    let p = phase.clamp(0.0, 1.0);
    match shape {
        0 => 1.0 - (2.0 * p - 1.0).abs(),        // Triangle (the reference synth default)
        1 => 0.5 - 0.5 * (TAU * p).cos(),        // Sine Wobble
        2 => (1.0 - p).powf(2.2),                // Pluck / Bass Stab Decay
        3 => p.powf(1.8),                        // Swell / Rise
        4 => ((TAU * p).sin().abs()).powf(0.75), // Double-Bump Dubstep
        5 => (((p * 8.0).floor().min(7.0) / 7.0) * 0.85 + 0.15) * (1.0 - (p * 8.0).fract() * 0.4), // Step 8
        6 => {
            if p < 0.25 {
                p * 4.0
            } else {
                (1.0 - (p - 0.25) / 0.75).powf(1.6)
            }
        } // Sharkfin Growl
        7 => {
            if p < 0.5 {
                1.0
            } else {
                0.0
            }
        } // Gate / Square
        8 => 1.0 - p,                            // Saw Down
        9 => p,                                  // Saw Up
        10 => (-6.0 * p).exp(),                  // Exp Spike
        11 => 0.5 + 0.5 * (TAU * p).sin() * (TAU * 3.0 * p).cos(), // Wub Triplet
        12 => {
            if (p * 4.0).fract() < 0.5 {
                1.0 - p * 0.6
            } else {
                0.0
            }
        } // Trance Gate
        _ => {
            let h = (p * 2.0).fract();
            (1.0 - h).powf(3.0)
        } // Double Pluck
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ModSource {
    None = 0,
    Env1 = 1,
    Env2 = 2,
    Env3 = 3,
    Lfo1 = 4,
    Lfo2 = 5,
    Lfo3 = 6,
    Lfo4 = 7,
    Macro1 = 8,
    Macro2 = 9,
    Macro3 = 10,
    Macro4 = 11,
    Velocity = 12,
    NotePitch = 13,
    Env4 = 14,
    Lfo5 = 15,
    Lfo6 = 16,
    Lfo7 = 17,
    Lfo8 = 18,
    Lfo9 = 19,
    Lfo10 = 20,
    Macro5 = 21,
    Macro6 = 22,
    Macro7 = 23,
    Macro8 = 24,
    ModWheel = 25,
    Aftertouch = 26,
    PitchBend = 27,
    NoteOnRand1 = 28,
    NoteOnRand2 = 29,
    NoteOnRandDiscrete = 30,
    NoteOnAlt1 = 31,
    NoteOnAlt2 = 32,
    ReleaseVelocity = 33,
    Fixed = 34,
    ActiveVoices = 35,
    EqGr1 = 36,
    EqGr2 = 37,
    EqGr3 = 38,
    EqGr4 = 39,
    EqGr5 = 40,
    EqGr6 = 41,
    EqGr7 = 42,
    EqLevel1 = 43,
    EqLevel2 = 44,
    EqLevel3 = 45,
    EqLevel4 = 46,
    EqLevel5 = 47,
    EqLevel6 = 48,
    EqLevel7 = 49,
    EqInput = 50,
    PolyAftertouch = 51,
    NoteExprX = 52,
    NoteExprY = 53,
    VoiceIndex = 54,
    OscA = 55,
    OscB = 56,
    OscC = 57,
    Sub = 58,
    Noise = 59,
    Filter1 = 60,
    Filter2 = 61,
    LfoY1 = 62,
    LfoY2 = 63,
    LfoY3 = 64,
    LfoY4 = 65,
    LfoY5 = 66,
    LfoY6 = 67,
    LfoY7 = 68,
    LfoY8 = 69,
    LfoY9 = 70,
    LfoY10 = 71,
    VoiceMod = 72,
}

pub const NUM_MOD_SOURCES: usize = 73;
/// Audio outputs a voice reports as sources: OSC A/B/C, SUB, NOISE, FILTER 1/2.
pub const NUM_FOLLOW_SOURCES: usize = 7;
/// Source id of LFO 1's second output ("LFO n Y"): the Path curve's x, the chaos attractor's second axis.
pub const LFO_Y_SOURCE_BASE: u8 = 62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    None,
    Env(usize),
    Lfo(usize),
    Macro(usize),
    Velocity,
    NotePitch,
    ModWheel,
    Aftertouch,
    PitchBend,
    NoteOnRand(usize),
    NoteOnRandDiscrete,
    NoteOnAlt(usize),
    ReleaseVelocity,
    Fixed,
    ActiveVoices,
    /// Dynamic EQ: band gain reduction 0..6, band detector level 7..13, input level 14.
    Eq(usize),
    PolyAftertouch,
    /// Per-note expression: 0 = X (per-note bend, centre 0.5), 1 = Y (slide).
    NoteExpr(usize),
    VoiceIndex,
    /// A voice output, its last sample: OSC A/B/C, SUB, NOISE, FILTER 1/2.
    Follow(usize),
    LfoY(usize),
    /// Per-voice calibration mod offset from `VoiceControlParams` (`-1..+1`, bipolar).
    VoiceMod,
}

impl SourceKind {
    /// The LFO either output of which this source reads.
    pub fn lfo(self) -> Option<usize> {
        match self {
            SourceKind::Lfo(i) | SourceKind::LfoY(i) => Some(i),
            _ => None,
        }
    }
}

impl ModSource {
    pub fn kind(self) -> SourceKind {
        match self as u8 {
            0 => SourceKind::None,
            n @ 1..=3 => SourceKind::Env(n as usize - 1),
            n @ 4..=7 => SourceKind::Lfo(n as usize - 4),
            n @ 8..=11 => SourceKind::Macro(n as usize - 8),
            12 => SourceKind::Velocity,
            13 => SourceKind::NotePitch,
            14 => SourceKind::Env(3),
            n @ 15..=20 => SourceKind::Lfo(n as usize - 11),
            n @ 21..=24 => SourceKind::Macro(n as usize - 17),
            25 => SourceKind::ModWheel,
            26 => SourceKind::Aftertouch,
            27 => SourceKind::PitchBend,
            n @ 28..=29 => SourceKind::NoteOnRand(n as usize - 28),
            30 => SourceKind::NoteOnRandDiscrete,
            n @ 31..=32 => SourceKind::NoteOnAlt(n as usize - 31),
            33 => SourceKind::ReleaseVelocity,
            34 => SourceKind::Fixed,
            n @ 36..=50 => SourceKind::Eq(n as usize - 36),
            51 => SourceKind::PolyAftertouch,
            n @ 52..=53 => SourceKind::NoteExpr(n as usize - 52),
            54 => SourceKind::VoiceIndex,
            n @ 55..=61 => SourceKind::Follow(n as usize - 55),
            n @ 62..=71 => SourceKind::LfoY(n as usize - 62),
            72 => SourceKind::VoiceMod,
            35 => SourceKind::ActiveVoices,
            _ => SourceKind::None,
        }
    }

    /// Signed sources: -1..1 (stored as 0.5 + x / 2), resting at 0 so a row adds nothing at rest. Pitch bend,
    /// MPE X, oscillator / filter outputs, and per-voice calibration mod.
    pub fn is_bipolar(self) -> bool {
        matches!(
            self.kind(),
            SourceKind::PitchBend | SourceKind::NoteExpr(0) | SourceKind::Follow(_) | SourceKind::VoiceMod
        )
    }
}

impl ModSource {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Env1,
            2 => Self::Env2,
            3 => Self::Env3,
            4 => Self::Lfo1,
            5 => Self::Lfo2,
            6 => Self::Lfo3,
            7 => Self::Lfo4,
            8 => Self::Macro1,
            9 => Self::Macro2,
            10 => Self::Macro3,
            11 => Self::Macro4,
            12 => Self::Velocity,
            13 => Self::NotePitch,
            14 => Self::Env4,
            15 => Self::Lfo5,
            16 => Self::Lfo6,
            17 => Self::Lfo7,
            18 => Self::Lfo8,
            19 => Self::Lfo9,
            20 => Self::Lfo10,
            21 => Self::Macro5,
            22 => Self::Macro6,
            23 => Self::Macro7,
            24 => Self::Macro8,
            25 => Self::ModWheel,
            26 => Self::Aftertouch,
            27 => Self::PitchBend,
            28 => Self::NoteOnRand1,
            29 => Self::NoteOnRand2,
            30 => Self::NoteOnRandDiscrete,
            31 => Self::NoteOnAlt1,
            32 => Self::NoteOnAlt2,
            33 => Self::ReleaseVelocity,
            34 => Self::Fixed,
            35 => Self::ActiveVoices,
            36 => Self::EqGr1,
            37 => Self::EqGr2,
            38 => Self::EqGr3,
            39 => Self::EqGr4,
            40 => Self::EqGr5,
            41 => Self::EqGr6,
            42 => Self::EqGr7,
            43 => Self::EqLevel1,
            44 => Self::EqLevel2,
            45 => Self::EqLevel3,
            46 => Self::EqLevel4,
            47 => Self::EqLevel5,
            48 => Self::EqLevel6,
            49 => Self::EqLevel7,
            50 => Self::EqInput,
            51 => Self::PolyAftertouch,
            52 => Self::NoteExprX,
            53 => Self::NoteExprY,
            54 => Self::VoiceIndex,
            55 => Self::OscA,
            56 => Self::OscB,
            57 => Self::OscC,
            58 => Self::Sub,
            59 => Self::Noise,
            60 => Self::Filter1,
            61 => Self::Filter2,
            62 => Self::LfoY1,
            63 => Self::LfoY2,
            64 => Self::LfoY3,
            65 => Self::LfoY4,
            66 => Self::LfoY5,
            67 => Self::LfoY6,
            68 => Self::LfoY7,
            69 => Self::LfoY8,
            70 => Self::LfoY9,
            71 => Self::LfoY10,
            72 => Self::VoiceMod,
            _ => Self::None,
        }
    }
}

/// Named shortcuts for common destinations. A slot's destination is a parameter id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModDest {
    None,
    OscAWtPos,
    OscAWarp1,
    OscAWarp2,
    OscBWtPos,
    OscBWarp1,
    OscCWtPos,
    Filter1Cutoff,
    Filter1Res,
    Filter2Cutoff,
    Filter2Res,
    DistDrive,
    PitchAll,
    EqShift,
    EqBand1Freq,
    EqBand2Freq,
    EqBand3Freq,
    EqBand3DynGain,
    EqBand4Freq,
    EqBand4Gain,
}

impl ModDest {
    pub fn param_id(self) -> u32 {
        match self {
            Self::None => 0,
            Self::OscAWtPos => 106,
            Self::OscAWarp1 => 114,
            Self::OscAWarp2 => 116,
            Self::OscBWtPos => 126,
            Self::OscBWarp1 => 134,
            Self::OscCWtPos => 146,
            Self::Filter1Cutoff => 182,
            Self::Filter1Res => 183,
            Self::Filter2Cutoff => 192,
            Self::Filter2Res => 193,
            Self::DistDrive => 272,
            Self::PitchAll => 4,
            Self::EqShift => 402,
            Self::EqBand1Freq => 502,
            Self::EqBand2Freq => 532,
            Self::EqBand3Freq => 562,
            Self::EqBand3DynGain => 568,
            Self::EqBand4Freq => 592,
            Self::EqBand4Gain => 593,
        }
    }
}

/// True when a parameter id can be driven by the modulation matrix.
pub fn is_mod_dest(id: u32) -> bool {
    if crate::mod_dest::scope(id).is_some() {
        return true;
    }
    match id {
        4 | 10..=17 => true,
        100..=159 => matches!((id - 100) % 20, 3..=6 | 8 | 9 | 10 | 14 | 16 | 17 | 18),
        163 | 164 | 172 | 173 | 176 | 177 => true,
        180..=199 => matches!(id % 10, 2..=6 | 8),
        230..=269 | 1100..=1159 => matches!(id % 10, 3 | 6..=9),
        LFO_BUS_PARAM_BASE..=3479 => (id - LFO_BUS_PARAM_BASE) % 8 < LFO_BUSSES as u32,
        1360..=1399 => true,
        1502 | 1504 | 1902 => true,
        1505 | 1903 | 1912 | 1921 | 1922 | 5017 => true,
        200..=229 | 290..=297 => id % 10 <= 6,
        270..=287 | 1420..=1431 | 1440..=1484 | 2000..=2199 => {
            crate::fx::fx_mod_spec(id).is_some() || crate::fx::fx_switch_spec(id).is_some()
        }
        402 => true,
        3700..=3702 => true,
        2600..=2823 => crate::sidechain::mod_range(id).is_some(),
        500..=709 => matches!((id - 500) % 30, 2 | 3 | 8) || crate::dynamic_eq::eq_mod_spec(id).is_some(),
        400..=420 | 720..=751 => crate::dynamic_eq::eq_mod_spec(id).is_some(),
        2330 | 2331 => true,
        2500..=2559 => matches!((id - 2500) % 20, 8 | 9),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModSlot {
    pub source: ModSource,
    pub dest: u32,
    pub amount: f32, // -1.0..+1.0
    pub bipolar: bool,
    pub bypass: bool,
    pub aux: ModSource,
    pub curve: f32, // -1..+1 shaping of the source
    pub aux_invert: bool,
    pub output: f32,    // 0..1 scale of the final modulation
    pub aux_curve: f32, // -1..+1 shaping of the aux source
}

impl ModSlot {
    pub fn new(source: ModSource, dest: ModDest, amount: f32, bipolar: bool) -> Self {
        Self {
            source,
            dest: dest.param_id(),
            amount,
            bipolar,
            bypass: false,
            aux: ModSource::None,
            curve: 0.0,
            aux_invert: false,
            output: 1.0,
            aux_curve: 0.0,
        }
    }

    pub fn to(source: ModSource, param_id: u32, amount: f32, bipolar: bool) -> Self {
        let dest = if is_mod_dest(param_id) { param_id } else { 0 };
        Self {
            source,
            dest,
            amount,
            bipolar,
            bypass: false,
            aux: ModSource::None,
            curve: 0.0,
            aux_invert: false,
            output: 1.0,
            aux_curve: 0.0,
        }
    }
}

impl Default for ModSlot {
    fn default() -> Self {
        Self {
            source: ModSource::None,
            dest: 0,
            amount: 0.0,
            bipolar: false,
            bypass: false,
            aux: ModSource::None,
            curve: 0.0,
            aux_invert: false,
            output: 1.0,
            aux_curve: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ModTargets {
    pub osc_wt: [f32; 3],
    pub osc_w1: [f32; 3],
    pub osc_w2: [f32; 3],
    pub osc_level: [f32; 3],
    pub osc_pitch_st: [f32; 3],
    pub osc_coarse_st: [f32; 3],
    pub osc_oct: [f32; 3],
    pub osc_semi: [f32; 3],
    pub f1_cutoff_oct: f32,
    pub f1_res: f32,
    pub f2_cutoff_oct: f32,
    pub f2_res: f32,
    pub pitch_st: f32,
    pub lfo_rate_knob: [f32; NUM_LFOS],
    pub eq_shift_st: f32,
    pub eq_band_freq_st: [f32; 7],
    pub eq_band_gain_db: [f32; 7],
    pub eq_band_dyn_db: [f32; 7],
    /// Filter 1/2 output level offsets in dB (mixer 2330/2331).
    pub f_level_db: [f32; 2],
    /// Arpeggiator rate-index and gate offsets (1502/1902 and 1504), applied on the next arp tick.
    pub arp_rate: f32,
    pub arp_gate: f32,
    /// Offsets of the other continuous arp knobs, in `arp_extra_slot` order, in the knobs' own units.
    pub arp_extra: [f32; ARP_EXTRA],
}

impl Default for ModTargets {
    fn default() -> Self {
        Self {
            osc_wt: [0.0; 3],
            osc_w1: [0.0; 3],
            osc_w2: [0.0; 3],
            osc_level: [0.0; 3],
            osc_pitch_st: [0.0; 3],
            osc_coarse_st: [0.0; 3],
            osc_oct: [0.0; 3],
            osc_semi: [0.0; 3],
            f1_cutoff_oct: 0.0,
            f1_res: 0.0,
            f2_cutoff_oct: 0.0,
            f2_res: 0.0,
            pitch_st: 0.0,
            lfo_rate_knob: [0.0; NUM_LFOS],
            eq_shift_st: 0.0,
            eq_band_freq_st: [0.0; 7],
            eq_band_gain_db: [0.0; 7],
            eq_band_dyn_db: [0.0; 7],
            f_level_db: [0.0; 2],
            arp_rate: 0.0,
            arp_gate: 0.0,
            arp_extra: [0.0; ARP_EXTRA],
        }
    }
}

/// Parameter id of field `k` of LFO `idx` (LFO 1-4 at 230.., LFO 5-10 at 1100..).
pub fn lfo_param_id(idx: usize, k: u32) -> u32 {
    if idx < 4 {
        230 + idx as u32 * 10 + k
    } else {
        1100 + (idx as u32 - 4) * 10 + k
    }
}

#[cfg(test)]
mod lfo_tests {
    use super::*;

    const DT: f32 = 1.0 / 1000.0;

    fn run(p: &LfoParams, secs: f32) -> Vec<f32> {
        let mut st = LfoState::default();
        let mut rng = Rng::new(7);
        st.note_on(p);
        (0..(secs / DT) as usize)
            .map(|_| st.tick(p, 120.0, DT, 1.0, &mut rng))
            .collect()
    }

    fn hz(shape: u8, rate: f32) -> LfoParams {
        LfoParams {
            shape,
            rate_hz: rate,
            bpm_sync: false,
            smooth: 0.0,
            ..Default::default()
        }
    }

    fn run_mod(p: &LfoParams, m: &[f32; LFO_MOD_FIELDS], ticks: usize) -> f32 {
        let mut st = LfoState::default();
        let mut rng = Rng::new(7);
        st.note_on(p);
        (0..ticks)
            .map(|_| st.tick_mod(p, Some(m), 120.0, DT, 1.0, &mut rng))
            .last()
            .unwrap()
    }

    #[test]
    fn matrix_offsets_move_depth_skew_steps_and_invert() {
        // 100 Hz at 1 ms per tick: after three ticks the triangle sits at phase 0.3 (value 0.6)
        let p = hz(0, 100.0);
        let mut m = [0.0; LFO_MOD_FIELDS];
        let base = run_mod(&p, &m, 3);
        assert!((base - 0.6).abs() < 0.02, "{base}");
        m[LFO_MOD_DEPTH] = -1.0;
        assert_eq!(run_mod(&p, &m, 3), 0.0, "depth offset reaches zero");
        m[LFO_MOD_DEPTH] = 0.0;
        m[LFO_MOD_INVERT] = 1.0;
        assert!(
            (run_mod(&p, &m, 3) - (1.0 - base)).abs() < 1e-6,
            "invert flips the output"
        );
        let mut inverted = p;
        inverted.invert = true;
        m[LFO_MOD_INVERT] = -1.0;
        assert!(
            (run_mod(&inverted, &m, 3) - base).abs() < 1e-6,
            "a negative row switches INVERT off"
        );
        m[LFO_MOD_INVERT] = 0.0;
        m[LFO_MOD_SKEW] = 1.0;
        let skewed = run_mod(&p, &m, 3);
        // skew 0.98 maps 0.3 to 0.153: the triangle drops to 0.306
        assert!((skewed - 0.306).abs() < 0.02, "{skewed}");
        m[LFO_MOD_SKEW] = 0.0;
        m[LFO_MOD_STEPS] = 0.1; // 3.2 levels -> 3 steps: 0.6 snaps to the middle step 0.5
        assert!((run_mod(&p, &m, 3) - 0.5).abs() < 1e-6, "steps quantise 0.6 to 0.5");
    }

    #[test]
    fn bus_offsets_do_not_leak_into_the_other_lfo_fields() {
        // Point 1's Y follows bus 1; 25 Hz at 1 ms per tick lands on phase 0.25 (half the first segment)
        let mut g = LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.4, 0.0), (1.0, 0.0, 0.0)]);
        g.bus[1] = 0x0010;
        let p = LfoParams {
            graph_on: true,
            graph: g,
            ..hz(0, 25.0)
        };
        let mut m = [0.0; LFO_MOD_FIELDS];
        m[LFO_MOD_BUS] = 1.0; // point 1's Y: 0.4 -> 1.0, so half way up the segment is 0.5
        let bus_only = run_mod(&p, &m, 10);
        assert!((bus_only - 0.5).abs() < 0.01, "the bus moves the point: {bus_only}");
        // DEPTH is its own field: it scales the bus-moved output instead of moving the point again
        m[LFO_MOD_DEPTH] = -0.5;
        let half = run_mod(&p, &m, 10);
        assert!(
            (half - 0.25).abs() < 0.01,
            "depth scales without touching the bus: {half}"
        );
        // On its own it only scales: no bus movement
        let mut d = [0.0; LFO_MOD_FIELDS];
        d[LFO_MOD_DEPTH] = -0.5;
        let depth_only = run_mod(&p, &d, 10);
        assert!((depth_only - 0.1).abs() < 0.01, "depth alone scales: {depth_only}");
    }

    #[test]
    fn delay_and_rise_hold_the_leftmost_graph_value() {
        let p = LfoParams {
            delay_ms: 300.0,
            rise_ms: 400.0,
            ..hz(8, 10.0)
        };
        let out = run(&p, 1.5);
        assert!(
            out[..290].iter().all(|v| (v - 1.0).abs() < 1e-3),
            "saw-down holds 1.0 during delay"
        );
        let mid = out[450..550].iter().cloned().fold(1.0_f32, f32::min);
        assert!(mid > 0.4, "half-risen shape stays near the held value: {mid}");
        let late = out[1200..].iter().cloned().fold(1.0_f32, f32::min);
        assert!(late < 0.05, "full shape after rise: {late}");
    }

    #[test]
    fn direction_reverse_and_ping_pong() {
        let fwd = run(&hz(9, 1.0), 2.0);
        let rev = run(
            &LfoParams {
                direction: 1,
                ..hz(9, 1.0)
            },
            2.0,
        );
        let pp = run(
            &LfoParams {
                direction: 2,
                ..hz(9, 1.0)
            },
            2.0,
        );
        assert!(fwd[250] < 0.3 && rev[250] > 0.7);
        assert!((pp[250] - fwd[250]).abs() < 0.01, "first pass forward");
        assert!((pp[1250] - rev[250]).abs() < 0.02, "second pass backward: {}", pp[1250]);
        assert!((pp[990] - pp[1010]).abs() < 0.05, "ping-pong has no jump at the turn");
    }

    #[test]
    fn envelope_mode_stops_or_loops_back() {
        let once = LfoParams {
            trig: LfoTrig::Envelope,
            ..hz(9, 2.0)
        };
        let out = run(&once, 2.0);
        assert!(
            out[600..].iter().all(|v| (v - 1.0).abs() < 1e-3),
            "holds the last point"
        );
        let mut looped = LfoParams {
            graph: LfoGraph::from_points(&[(0.0, 0.0, 0.0), (0.5, 0.5, 0.0), (1.0, 1.0, 0.0)]),
            graph_on: true,
            ..once
        };
        looped.set_loop_x(0.5);
        let out = run(&looped, 2.0);
        let (lo, hi) = out[600..]
            .iter()
            .fold((1.0_f32, 0.0_f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(
            lo > 0.49 && lo < 0.53 && hi > 0.97,
            "cycles between loopback and end: {lo}..{hi}"
        );
    }

    #[test]
    fn triplet_and_dotted_scale_the_synced_rate() {
        let base = LfoParams {
            sync_div: 4,
            ..Default::default()
        };
        let r = LfoState::effective_rate_hz(&base, 120.0);
        assert!((r - 2.0).abs() < 1e-4);
        assert!((LfoState::effective_rate_hz(&LfoParams { trip_dot: 1, ..base }, 120.0) - 3.0).abs() < 1e-4);
        assert!((LfoState::effective_rate_hz(&LfoParams { trip_dot: 2, ..base }, 120.0) - 4.0 / 3.0).abs() < 1e-4);
    }

    #[test]
    fn retrigger_starts_at_the_shape_not_a_stale_value() {
        let p = LfoParams {
            smooth: 0.8,
            ..hz(8, 1.0)
        };
        let mut st = LfoState::default();
        let mut rng = Rng::new(1);
        st.note_on(&p);
        for _ in 0..900 {
            st.tick(&p, 120.0, DT, 1.0, &mut rng);
        }
        st.note_on(&p);
        let first = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        assert!(
            first > 0.95,
            "smoothing must not drag the restart from the old value: {first}"
        );
    }

    #[test]
    fn hz_rate_reaches_one_kilohertz() {
        // the knob stops at 100 Hz; x10 takes it to 1 kHz
        let mut eng = crate::BassSynthEngine::new(48_000.0);
        eng.set_param(lfo_param_id(5, 3), 1000.0);
        assert_eq!(eng.get_param(lfo_param_id(5, 3)), 100.0);
        eng.set_param(lfo_param_id(5, 3), 5000.0);
        assert_eq!(eng.get_param(lfo_param_id(5, 3)), 100.0);
        let p = LfoParams {
            bpm_sync: false,
            rate_hz: 100.0,
            rate_opts: 4,
            ..Default::default()
        };
        assert_eq!(LfoState::effective_rate_hz(&p, 120.0), 1000.0);
        let mut st = LfoState::default();
        let mut rng = Rng::new(1);
        st.note_on(&p);
        let dt = 1.0 / 48_000.0;
        let mut wraps = 0;
        let mut last = 0.0;
        for _ in 0..4800 {
            st.tick(&p, 120.0, dt, 1.0, &mut rng);
            if st.phase < last {
                wraps += 1;
            }
            last = st.phase;
        }
        assert!((99..=100).contains(&wraps), "1 kHz for 0.1 s: {wraps} cycles");
    }

    #[test]
    fn host_anchors_a_free_hz_lfo_to_the_transport() {
        let phase_after_restart = |host: f32| {
            let mut eng = crate::BassSynthEngine::new(48_000.0);
            eng.init_patch();
            for (id, v) in [
                (232, 0.0),
                (234, 0.0),
                (233, 1.0),
                (1704, host),
                (800, 4.0),
                (801, 182.0),
                (802, 0.5),
            ] {
                eng.set_param(id, v);
            }
            eng.note_on(45, 1.0);
            let (mut l, mut r) = ([0.0_f32; 480], [0.0_f32; 480]);
            for _ in 0..30 {
                eng.process_block(&mut l, &mut r);
            }
            eng.set_pattern_playing(true);
            eng.process_block(&mut l, &mut r);
            eng.lfo_vis_x[0]
        };
        let anchored = phase_after_restart(1.0);
        let free = phase_after_restart(0.0);
        assert!(
            anchored < 0.02,
            "HOST on: transport start puts the phase at its start: {anchored}"
        );
        assert!((free - 0.31).abs() < 0.02, "HOST off: the phase keeps running: {free}");
    }

    #[test]
    fn chaos_speed_follows_the_rate_at_audio_rate_ticks() {
        let travel = |mode: LfoMode, rate: f32| {
            let p = LfoParams { mode, ..hz(0, rate) };
            let mut st = LfoState::default();
            let mut rng = Rng::new(5);
            st.note_on(&p);
            let dt = 1.0 / 48_000.0;
            let mut last = st.tick(&p, 120.0, dt, 1.0, &mut rng);
            let mut path = 0.0;
            for _ in 0..96_000 {
                let v = st.tick(&p, 120.0, dt, 1.0, &mut rng);
                path += (v - last).abs();
                last = v;
            }
            path
        };
        for mode in [LfoMode::ChaosLorenz, LfoMode::ChaosRossler] {
            let (slow, fast) = (travel(mode, 0.25), travel(mode, 2.0));
            assert!(
                fast > 3.0 * slow,
                "{mode:?}: 8x the rate must move much faster: {slow} vs {fast}"
            );
        }
    }

    #[test]
    fn chaos_figure_is_a_settled_attractor_in_display_units() {
        for mode in [LfoMode::ChaosLorenz, LfoMode::ChaosRossler] {
            let fig = chaos_figure(mode);
            assert_eq!(fig.len(), CHAOS_FIGURE_POINTS, "{mode:?}");
            assert!(fig
                .iter()
                .all(|&(x, y)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)));
            let span = |f: fn(&(f32, f32)) -> f32| {
                let v: Vec<f32> = fig.iter().map(f).collect();
                v.iter().cloned().fold(0.0, f32::max) - v.iter().cloned().fold(1.0, f32::min)
            };
            assert!(span(|p| p.0) > 0.3 && span(|p| p.1) > 0.3, "{mode:?} fills the display");
            assert!(std::ptr::eq(fig, chaos_figure(mode)), "computed once");
        }
        assert!(chaos_figure(LfoMode::Normal).is_empty());
    }

    #[test]
    fn chaos_figure_steps_like_the_lfo() {
        for mode in [LfoMode::ChaosLorenz, LfoMode::ChaosRossler] {
            let start = ChaosPoint {
                x: 3.0,
                y: -2.0,
                z: 18.0,
            };
            let mut fig = [(0.0, 0.0); 200];
            chaos_trace(mode, start, CHAOS_FIGURE_STEP, &mut fig);
            let p = LfoParams { mode, ..hz(0, 1.0) };
            let mut st = LfoState {
                chaos: start,
                ..LfoState::default()
            };
            let mut rng = Rng::new(1);
            for &(x, y) in &fig {
                st.tick(&p, 120.0, CHAOS_FIGURE_STEP, 1.0, &mut rng);
                assert_eq!((st.x_vis, st.y_vis), (x, y), "{mode:?}");
            }
        }
    }

    /// The tail of a `mode` LFO at `rate` Hz ticked at 48 kHz for `secs`, read every `read_every` samples, and the
    /// display positions a 60 Hz frame clock would have seen.
    type Pts = Vec<(f32, f32)>;

    fn tail_run(mode: LfoMode, rate: f32, secs: f32, read_every: usize) -> (Pts, Pts) {
        let p = LfoParams { mode, ..hz(0, rate) };
        let dt = 1.0 / 48_000.0;
        let mut st = LfoState::default();
        let mut tail = LfoTail::default();
        let mut rng = Rng::new(2);
        let mut frames = Vec::new();
        let mut reads = 0usize;
        for i in 0..(secs * 48_000.0) as usize {
            st.tick(&p, 120.0, dt, 1.0, &mut rng);
            tail.record(mode, st.x_vis, st.y_vis, LfoState::effective_rate_hz(&p, 120.0) * dt);
            if i % read_every == 0 {
                reads += tail.points().count();
            }
            if i % 800 == 0 {
                frames.push((st.x_vis, st.y_vis));
            }
        }
        assert!(reads > 0);
        (tail.points().collect(), frames)
    }

    fn max_step(pts: &[(f32, f32)]) -> f32 {
        pts.windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .fold(0.0, f32::max)
    }

    #[test]
    fn lfo_tail_spacing_is_set_by_the_audio_clock() {
        let a = tail_run(LfoMode::ChaosLorenz, 3.0, 2.0, 1).0;
        let b = tail_run(LfoMode::ChaosLorenz, 3.0, 2.0, 4_800).0;
        assert_eq!(a.len(), LFO_TAIL_LEN);
        assert_eq!(a, b, "reading the tail does not change it");
        // one point per CHAOS_FIGURE_STEP cycles: the tail spans lfo_tail_cycles at any rate
        let mut tail = LfoTail::default();
        let adv = 3.0 / 48_000.0;
        let mut pushes = 0;
        for i in 0..48_000 {
            let before: Vec<_> = tail.points().collect();
            tail.record(LfoMode::ChaosLorenz, (i % 97) as f32 / 97.0, 0.5, adv);
            pushes += (tail.points().collect::<Vec<_>>() != before) as usize;
        }
        let want = 3.0 / CHAOS_FIGURE_STEP;
        assert!(
            (pushes as f32 - want).abs() <= 2.0,
            "{pushes} points in 3 cycles, want {want}"
        );
        assert_eq!(
            lfo_tail_cycles(LfoMode::ChaosRossler),
            CHAOS_FIGURE_STEP * LFO_TAIL_LEN as f32
        );
    }

    #[test]
    fn lfo_tail_stays_continuous_at_high_rate() {
        for mode in [LfoMode::ChaosLorenz, LfoMode::ChaosRossler] {
            let (tail, frames) = tail_run(mode, 20.0, 2.0, 480);
            assert_eq!(tail.len(), LFO_TAIL_LEN);
            let (near, frame_jump) = (max_step(&tail), max_step(&frames));
            assert!(near < 0.15, "{mode:?}: tail step {near}");
            assert!(
                frame_jump > 2.0 * near,
                "{mode:?}: frame sampling jumps {frame_jump}, tail {near}"
            );
        }
    }

    #[test]
    fn lfo_tail_keeps_the_held_sample_and_hold_levels() {
        let p = LfoParams {
            mode: LfoMode::SampleAndHold,
            sh_view: 2,
            ..hz(0, 1.0)
        };
        let mut tail = LfoTail::default();
        let mut out = [0.0; 64];
        assert_eq!(tail.write(&p, 0.3, 0.6, &mut out), 2, "nothing recorded: the dot alone");
        for (k, v) in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6].into_iter().enumerate() {
            for i in 0..10 {
                tail.record(LfoMode::SampleAndHold, i as f32 / 10.0, v, 0.0);
            }
            assert_eq!(tail.n_levels.min(SH_LEVELS), (k + 1).min(SH_LEVELS));
        }
        let n = tail.write(&p, 0.5, 0.6, &mut out);
        // four steps of the last four levels, the dot halfway through the newest
        assert_eq!(n, 2 + 4 * 4);
        assert_eq!(&out[..2], &[0.875, 0.6]);
        assert_eq!(&out[2..6], &[0.0, 0.3, 0.25, 0.3]);
        assert_eq!(&out[14..18], &[0.75, 0.6, 1.0, 0.6]);
        let other = LfoParams {
            mode: LfoMode::ChaosLorenz,
            ..p
        };
        assert_eq!(
            tail.write(&other, 0.5, 0.6, &mut out),
            2,
            "another type: no stale history"
        );
    }

    #[test]
    fn sample_and_hold_draws_a_new_value_each_note() {
        let p = LfoParams {
            mode: LfoMode::SampleAndHold,
            phase: 0.3,
            ..hz(0, 0.5)
        };
        let mut st = LfoState::default();
        let mut rng = Rng::new(3);
        st.note_on(&p);
        let a = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        st.note_on(&p);
        let b = st.tick(&p, 120.0, DT, 1.0, &mut rng);
        assert!(a != b);
    }

    fn graph(pts: &[(f32, f32, f32)]) -> LfoGraph {
        LfoGraph::from_points(pts)
    }

    #[test]
    fn graph_is_linear_between_points_and_hits_the_ends() {
        let g = graph(&[(0.0, 0.2, 0.0), (0.25, 1.0, 0.0), (1.0, 0.0, 0.0)]);
        assert!((g.eval(0.0) - 0.2).abs() < 1e-6);
        assert!((g.eval(0.125) - 0.6).abs() < 1e-5);
        assert!((g.eval(0.25) - 1.0).abs() < 1e-6);
        assert!((g.eval(0.625) - 0.5).abs() < 1e-5);
        assert!(g.eval(1.0).abs() < 1e-6);
        assert_eq!(g.eval(-3.0), g.eval(0.0));
        assert_eq!(g.eval(7.0), g.eval(1.0));
    }

    #[test]
    fn graph_curve_tension_bends_a_segment_without_moving_its_ends() {
        let mid = |c: f32| graph(&[(0.0, 0.0, c), (1.0, 1.0, 0.0)]).eval(0.5);
        assert!((mid(0.0) - 0.5).abs() < 1e-6);
        assert!(
            (mid(0.5) - 0.74).abs() < 1e-4,
            "midpoint follows the handle: {}",
            mid(0.5)
        );
        assert!((mid(-0.5) - 0.26).abs() < 1e-4);
        assert!(mid(1.0) > 0.97 && mid(-1.0) < 0.03);
        for c in [-1.0_f32, -0.4, 0.3, 1.0] {
            let g = graph(&[(0.0, 0.1, c), (1.0, 0.9, 0.0)]);
            assert!((g.eval(0.0) - 0.1).abs() < 1e-6 && (g.eval(1.0) - 0.9).abs() < 1e-6);
            let mut last = g.eval(0.0);
            for i in 1..=200 {
                let v = g.eval(i as f32 / 200.0);
                assert!(v >= last - 1e-6 && v.is_finite(), "monotonic at curve {c}");
                last = v;
            }
        }
        let fall = graph(&[(0.0, 1.0, 0.5), (1.0, 0.0, 0.0)]);
        assert!(fall.eval(0.5) < 0.3, "positive curve moves toward the next point early");
    }

    #[test]
    fn graph_vertical_edge_jumps_to_the_right_hand_point() {
        let g = graph(&[(0.0, 1.0, 0.0), (0.5, 1.0, 0.0), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)]);
        assert_eq!(g.eval(0.4999), 1.0);
        assert_eq!(g.eval(0.5), 0.0);
        assert_eq!(g.eval(0.75), 0.0);
    }

    #[test]
    fn graph_input_is_sanitised() {
        let g = graph(&[
            (0.3, 2.0, 5.0),
            (0.2, -1.0, f32::NAN),
            (0.6, 0.5, 0.0),
            (0.4, 0.25, 0.0),
        ]);
        assert_eq!(g.n, 4);
        assert_eq!((g.x[0], g.x[3]), (0.0, 1.0));
        assert!(g.x[..4].windows(2).all(|w| w[0] <= w[1]));
        assert_eq!((g.y[0], g.y[1], g.curve[0]), (1.0, 0.0, 1.0));
        assert!(g.curve[1].is_finite());
        assert_eq!(graph(&[]).n, 2);
        let many = vec![(0.5, 0.5, 0.0); 200];
        assert_eq!(graph(&many).n as usize, LFO_MAX_POINTS);
        for i in 0..=100 {
            assert!(graph(&many).eval(i as f32 / 100.0).is_finite());
        }
    }

    #[test]
    fn lfo_plays_the_graph_when_it_is_on() {
        let g = graph(&[(0.0, 0.0, 0.0), (0.25, 1.0, 0.0), (0.25, 0.3, 0.0), (1.0, 0.3, 0.0)]);
        let p = LfoParams {
            graph_on: true,
            graph: g,
            ..hz(8, 1.0)
        };
        let out = run(&p, 1.0);
        assert!((out[124] - 0.5).abs() < 0.01, "ramp half way: {}", out[124]);
        assert!((out[600] - 0.3).abs() < 1e-4, "flat part: {}", out[600]);
        let off = run(&LfoParams { graph_on: false, ..p }, 1.0);
        assert!((off[600] - 0.4).abs() < 0.01, "legacy saw-down when the graph is off");
        let rev = run(&LfoParams { direction: 1, ..p }, 1.0);
        assert!(
            (rev[100] - 0.3).abs() < 1e-4 && rev[900] > 0.3,
            "reverse reads the graph right to left"
        );
    }

    #[test]
    fn playhead_position_follows_the_direction() {
        let p = LfoParams {
            direction: 1,
            ..hz(9, 1.0)
        };
        let mut st = LfoState::default();
        let mut rng = Rng::new(7);
        st.note_on(&p);
        for _ in 0..250 {
            st.tick(&p, 120.0, DT, 1.0, &mut rng);
        }
        assert!((st.x_vis - 0.75).abs() < 0.01, "{}", st.x_vis);
    }

    #[test]
    fn legacy_shapes_convert_to_matching_graphs() {
        for shape in 0..14u8 {
            let g = LfoGraph::from_legacy_shape(shape);
            let (mut worst, mut sum) = (0.0_f32, 0.0_f32);
            for i in 0..1000 {
                let ph = (i as f32 + 0.37) / 1000.0;
                let near_jump = (0..=16).any(|k| (ph - k as f32 / 16.0).abs() < 0.002);
                let err = (g.eval(ph) - eval_lfo_shape(shape, ph)).abs();
                sum += err;
                if !near_jump {
                    worst = worst.max(err);
                }
            }
            assert!(
                worst < 0.08 && sum / 1000.0 < 0.025,
                "shape {shape}: worst {worst}, mean {}",
                sum / 1000.0
            );
            assert!((g.n as usize) <= 40, "shape {shape} uses {} points", g.n);
        }
    }

    #[test]
    fn drawn_table_converts_exactly() {
        let mut table = [0.0; LFO_CUSTOM_POINTS];
        for (i, v) in table.iter_mut().enumerate() {
            *v = ((i * 7) % 16) as f32 / 15.0;
        }
        let g = LfoGraph::from_custom_table(&table);
        for i in 0..640 {
            let ph = i as f32 / 640.0;
            assert!((g.eval(ph) - eval_custom_shape(&table, ph)).abs() < 1e-4, "at {ph}");
        }
        let p = LfoParams {
            mode: LfoMode::Custom,
            custom: table,
            ..Default::default()
        };
        assert_eq!(p.graph_view(), g);
    }

    #[test]
    fn swing_warps_inside_each_eighth_and_keeps_the_grid() {
        assert_eq!(swing_beats(3.3, 0.0, 0.25), 3.3);
        for k in 0..8 {
            let b = k as f64 * 0.5;
            assert!((swing_beats(b, 0.5, 0.25) - b).abs() < 1e-9, "eighths stay on the grid");
        }
        // The first 16th lasts 1.5 x, so the swung clock reaches the offbeat 16th late
        assert!((swing_beats(0.375, 0.5, 0.25) - 0.25).abs() < 1e-9);
        let mut prev = -1.0;
        for i in 0..200 {
            let v = swing_beats(i as f64 * 0.01, 0.4, 0.25);
            assert!(v > prev);
            prev = v;
        }
        let avg: f32 = (0..1000).map(|i| swing_rate(i as f64 * 0.0005, 0.5, 0.25)).sum::<f32>() / 1000.0;
        assert!((avg - 1.0).abs() < 0.01, "same cycle length on average: {avg}");
    }

    #[test]
    fn swing_division_sets_the_swung_note_length() {
        // 1/8 swing: quarters stay on the grid, the off-beat eighth arrives late
        for k in 0..8 {
            assert!((swing_beats(k as f64, 0.5, 0.5) - k as f64).abs() < 1e-9);
        }
        assert!((swing_beats(0.75, 0.5, 0.5) - 0.5).abs() < 1e-9);
        // 1/32 swing: sixteenths stay on the grid
        for k in 0..16 {
            let b = k as f64 * 0.25;
            assert!((swing_beats(b, 0.5, 0.125) - b).abs() < 1e-9);
        }
        assert!((swing_beats(0.1875, 0.5, 0.125) - 0.125).abs() < 1e-9);
        assert_eq!(SWING_DIV_BEATS[DEFAULT_SWING_DIV as usize], 0.25, "default 1/16");
    }

    #[test]
    fn lfo_follows_swing_and_snaps_phase() {
        let mut e = crate::BassSynthEngine::new(48000.0);
        e.set_param(1505, 0.5);
        e.set_param(lfo_param_id(0, 4), 1.0);
        e.set_param(1704, 1.0);
        assert_eq!(e.get_param(1705), 0.0);
        e.set_param(1705, 1.0);
        assert!(e.params.lfo_params[0].swing);
        e.params.lfo_params[0].graph.set_grid(4.0, 4.0);
        e.set_param(1706, 1.0);
        e.set_param(lfo_param_id(0, 7), 0.3);
        assert_eq!(e.get_param(lfo_param_id(0, 7)), 0.25);
        e.set_param(1707, 9.0);
        assert_eq!(e.get_param(1707), 3.0);
        e.set_param(lfo_param_id(0, 5), 14.0);
        assert_eq!(sync_beats(&e.params.lfo_params[0]), 0.03125);
        e.set_param(lfo_param_id(0, 5), 13.0);
        assert_eq!(sync_beats(&e.params.lfo_params[0]), 128.0);
    }

    #[test]
    fn graph_blob_and_text_round_trip() {
        let mut g = graph(&[
            (0.0, 0.25, -0.5),
            (0.125, 1.0, 0.0),
            (0.125, 0.5, 0.75),
            (1.0, 0.0, 0.0),
        ]);
        g.set_grid(12.0, 5.0);
        let mut blob = [0.0; LFO_GRAPH_BLOB_LEN];
        let len = g.write_blob(true, &mut blob);
        assert_eq!(len, 4 + 3 * 4);
        assert_eq!(LfoGraph::from_blob(&blob[..len]), Some((g, true)));
        assert_eq!(LfoGraph::from_text(&g.to_text()), Some(g));
        assert_eq!(LfoGraph::from_blob(&[1.0, 8.0, 8.0, 99.0]), None);
        assert_eq!(LfoGraph::from_blob(&[1.0, 8.0, 8.0, 3.0, 0.0, 0.0]), None);
        assert_eq!(LfoGraph::from_text("8,8;0,1"), None);
        assert_eq!(LfoGraph::from_text("nonsense"), None);
    }

    #[test]
    fn patch_round_trip_keeps_lfo_graphs() {
        let mut a = crate::BassSynthEngine::new(48000.0);
        let mut g = graph(&[(0.0, 1.0, 0.6), (0.3, 0.2, 0.0), (0.3, 0.9, -0.3), (1.0, 0.0, 0.0)]);
        g.set_grid(16.0, 4.0);
        let mut blob = [0.0; LFO_GRAPH_BLOB_LEN];
        let len = g.write_blob(true, &mut blob);
        assert!(a.set_lfo_graph_blob(6, &blob[..len]));
        a.set_param(1790 + 6, 3.0);
        assert_eq!(a.get_param(1780 + 6), 1.0);
        let text = a.export_patch();
        assert!(text.starts_with(&format!("{}\n", crate::patch::PATCH_MAGIC)));

        let mut b = crate::BassSynthEngine::new(48000.0);
        assert!(b.import_patch(&text));
        assert!(b.params.lfo_params[6].graph_on);
        assert_eq!(b.params.lfo_params[6].graph, g);
        assert_eq!(b.params.lfo_params[6].rate_opts, 3);
        assert!(!b.params.lfo_params[0].graph_on);
        assert_eq!(b.export_patch(), text);
    }

    #[test]
    fn patch_without_graph_lines_loads_and_clears_graphs() {
        let fresh = crate::BassSynthEngine::new(48000.0);
        let old: String = fresh
            .export_patch()
            .lines()
            .filter(|l| {
                let id = l.split('=').next().and_then(|k| k.parse::<u32>().ok());
                !l.starts_with('L') && !matches!(id, Some(1780..=1799))
            })
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(old.lines().count() > 100);

        let mut eng = crate::BassSynthEngine::new(48000.0);
        let mut blob = [0.0; LFO_GRAPH_BLOB_LEN];
        let len = graph(&[(0.0, 1.0, 0.0), (1.0, 1.0, 0.0)]).write_blob(true, &mut blob);
        eng.set_lfo_graph_blob(2, &blob[..len]);
        assert!(eng.import_patch(&old));
        assert!(
            !eng.params.lfo_params[2].graph_on,
            "a patch without graph lines must not inherit the previous graph"
        );
        assert_eq!(eng.params.lfo_params[2].graph, LfoGraph::default());
        assert_eq!(eng.params.lfo_params[2].shape, fresh.params.lfo_params[2].shape);

        let mut v2 = eng.export_patch();
        v2.push_str("L1=8,8;0,0,0;1,1,0\nL77=8,8;0,0,0;1,1,0\nLx=junk\nL3=broken\n");
        assert!(eng.import_patch(&v2));
        assert!(eng.params.lfo_params[1].graph_on && !eng.params.lfo_params[3].graph_on);
    }

    #[test]
    fn graph_blob_api_reports_legacy_shapes_as_points() {
        let mut eng = crate::BassSynthEngine::new(48000.0);
        eng.set_param(lfo_param_id(4, 0), 0.0);
        eng.set_param(lfo_param_id(4, 1), 8.0);
        let mut blob = [0.0; LFO_GRAPH_BLOB_LEN];
        let len = eng.lfo_graph_blob(4, &mut blob);
        assert_eq!((blob[0], blob[3], len), (0.0, 2.0, 10));
        assert_eq!((blob[5], blob[8]), (1.0, 0.0));
        assert!(!eng.set_lfo_graph_blob(99, &blob[..len]));
        assert_eq!(eng.lfo_graph_blob(99, &mut blob), 0);
    }

    fn free_sh_engine(poly: bool) -> crate::BassSynthEngine {
        let mut eng = crate::BassSynthEngine::new(48_000.0);
        eng.init_patch();
        eng.params.mono_mode = !poly;
        for (id, v) in [
            (230, 3.0),
            (232, 0.0),
            (234, 0.0),
            (233, 20.0),
            (800, 4.0),
            (801, 182.0),
            (802, 0.5),
        ] {
            eng.set_param(id, v);
        }
        eng
    }

    #[test]
    fn free_sample_and_hold_steps_on_the_clock_without_a_voice() {
        let mut eng = free_sh_engine(false);
        let (mut l, mut r) = ([0.0_f32; 240], [0.0_f32; 240]);
        let mut seen = Vec::new();
        for _ in 0..40 {
            eng.process_block(&mut l, &mut r);
            if seen.last() != Some(&eng.lfo_vis_y[0]) {
                seen.push(eng.lfo_vis_y[0]);
            }
        }
        assert!((3..=5).contains(&seen.len()), "20 Hz for 0.2 s is four steps: {seen:?}");
        eng.process_block(&mut l, &mut r);
        eng.process_block(&mut l, &mut r);
        let held = eng.lfo_vis_y[0];
        eng.note_on(45, 1.0);
        eng.process_block(&mut l[..8], &mut r[..8]);
        assert_eq!(eng.lfo_vis_y[0], held, "a note joins the running step");
    }

    #[test]
    fn free_sample_and_hold_is_one_sequence_for_every_voice() {
        let mut eng = free_sh_engine(true);
        let (mut l, mut r) = ([0.0_f32; 240], [0.0_f32; 240]);
        eng.note_on(45, 1.0);
        eng.process_block(&mut l, &mut r);
        eng.note_on(52, 1.0);
        for _ in 0..40 {
            eng.process_block(&mut l, &mut r);
            let ys: Vec<f32> = eng
                .voices
                .iter()
                .filter(|v| v.active)
                .map(|v| v.lfos[0].y_vis)
                .collect();
            assert_eq!(ys.len(), 2);
            assert_eq!(ys[0], ys[1]);
        }
    }

    #[test]
    fn lfo_display_follows_the_newest_voice() {
        let mut eng = free_sh_engine(true);
        for (id, v) in [(230, 0.0), (232, 1.0), (233, 1.0)] {
            eng.set_param(id, v);
        }
        let (mut l, mut r) = ([0.0_f32; 480], [0.0_f32; 480]);
        eng.note_on(45, 1.0);
        for _ in 0..50 {
            eng.process_block(&mut l, &mut r);
        }
        eng.note_on(52, 1.0);
        eng.process_block(&mut l, &mut r);
        assert!(
            eng.lfo_vis_x[0] < 0.05,
            "the dot restarts with the new note: {}",
            eng.lfo_vis_x[0]
        );
    }
}

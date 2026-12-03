//! Arrangement automation: one breakpoint envelope per automatable parameter of a track, evaluated
//! every sample while the transport runs, written from control moves while recording, overridden by
//! touches outside recording until re-enabled, edited by range operations and saved in a tail section.

use super::{InstKind, Session, MAX_TRACKS, PPQN};

pub const DEV_MIXER: u8 = 0;
pub const DEV_SYNTH: u8 = 1;
pub const DEV_SAMPLER: u8 = 2;
pub const DEV_KIT: u8 = 3;
pub const DEV_FX: u8 = 4;
pub const DEV_MIDIFX: u8 = 5;
pub const DEV_SONG: u8 = 6;
pub const DEV_POLY: u8 = 7;
pub const DEV_SIMPLE: u8 = 8;

pub const KIND_LINEAR: u8 = 0;
pub const KIND_INT: u8 = 1;
pub const KIND_TOGGLE: u8 = 2;
pub const KIND_DB: u8 = 3;

/// DRUM KIT slots: 0 kit, 1 + pad the pad chain, `KIT_LAYER_SLOT` + pad * 4 + layer a layer.
pub const KIT_PAD_SLOT: u32 = 1;
pub const KIT_LAYER_SLOT: u32 = 1000;

pub const MAX_LANES: usize = 1024;
pub const MAX_POINTS: usize = 16384;
/// A recorded touch ends this long after the last control move without a release.
pub const TOUCH_HOLD_S: f32 = 0.5;
/// Recorded points closer than this (normalised) to the line through their neighbours are dropped.
pub const REC_TOL: f32 = 0.004;
/// Recorded points are at least about this far apart (beats).
pub const REC_MIN_GAP: f64 = 1.0 / 64.0;
const DB_FLOOR: f32 = -70.0;
const TAIL_MAGIC: &[u8; 4] = b"BSA1";
const BEAT_EPS: f64 = 1e-9;

/// MASTER track id (returns follow the ordinary tracks).
#[inline]
pub fn master_id() -> u32 {
    super::MASTER_ID as u32
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub beat: f64,
    pub value: f32,
    /// Bend of the segment from this point to the next, -1..1.
    pub curve: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub track: u32,
    pub dev: u8,
    pub slot: u32,
    pub param: u32,
}

impl Target {
    pub fn new(track: u32, dev: u8, slot: u32, param: u32) -> Self {
        Self { track, dev, slot, param }
    }
}

/// Name, range, default and value kind of an automatable parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParamSpec {
    pub param: u32,
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub kind: u8,
}

const fn ps(param: u32, name: &'static str, min: f32, max: f32, def: f32, kind: u8) -> ParamSpec {
    ParamSpec { param, name, min, max, def, kind }
}

#[derive(Clone, Debug)]
pub struct Lane {
    pub id: u32,
    pub target: Target,
    pub min: f32,
    pub max: f32,
    pub kind: u8,
    pub points: Vec<Point>,
    pub overridden: bool,
    /// Last value written to the target (normalised; NaN = not written since the last jump).
    pub last: f32,
    /// Samples left of a control touch (recording writes while it runs).
    pub touch: u32,
    /// Real value reported by the last touch (targets the session cannot read back).
    pub touch_val: f32,
    rec_beat: f64,
    rec_n: u32,
}

impl Lane {
    fn new(id: u32, target: Target, spec: Option<ParamSpec>) -> Self {
        let (min, max, kind) = spec.map_or((0.0, 1.0, KIND_LINEAR), |s| (s.min, s.max, s.kind));
        Self { id, target, min, max, kind, points: Vec::new(), overridden: false, last: f32::NAN, touch: 0, touch_val: f32::NAN, rec_beat: f64::NAN, rec_n: 0 }
    }

    /// Snaps a normalised value for stepped kinds.
    pub fn snap(&self, v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0);
        match self.kind {
            KIND_INT | KIND_TOGGLE => {
                let span = self.max - self.min;
                if span <= 0.0 {
                    return v;
                }
                let r = (self.min + span * v).round();
                ((r - self.min) / span).clamp(0.0, 1.0)
            }
            _ => v,
        }
    }

    pub fn to_real(&self, v: f32) -> f32 {
        let r = self.min + (self.max - self.min) * v.clamp(0.0, 1.0);
        match self.kind {
            KIND_INT | KIND_TOGGLE => r.round(),
            _ => r,
        }
    }

    pub fn to_norm(&self, real: f32) -> f32 {
        let span = self.max - self.min;
        if span.abs() < 1e-12 || !real.is_finite() {
            return 0.0;
        }
        ((real - self.min) / span).clamp(0.0, 1.0)
    }

    pub fn value_at(&self, beat: f64) -> Option<f32> {
        value_at(&self.points, beat).map(|v| self.snap(v))
    }
}

/// Segment shape: x^(2^(-3c)).
#[inline]
pub fn shape(x: f32, c: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if c.abs() < 1e-4 {
        x
    } else {
        x.powf(2f32.powf(-3.0 * c.clamp(-1.0, 1.0)))
    }
}

/// Envelope value at `beat` (first value before the first point, last after the last).
pub fn value_at(points: &[Point], beat: f64) -> Option<f32> {
    let first = points.first()?;
    let i = points.partition_point(|p| p.beat <= beat);
    if i == 0 {
        return Some(first.value);
    }
    if i >= points.len() {
        return Some(points[points.len() - 1].value);
    }
    let (a, b) = (points[i - 1], points[i]);
    let d = b.beat - a.beat;
    if d <= BEAT_EPS {
        return Some(b.value);
    }
    let x = ((beat - a.beat) / d) as f32;
    Some(a.value + (b.value - a.value) * shape(x, a.curve))
}

/// Value just left of `beat` (the value a segment arriving at `beat` has there).
fn value_left(points: &[Point], beat: f64) -> Option<f32> {
    let first = points.first()?;
    let i = points.partition_point(|p| p.beat < beat - BEAT_EPS);
    if i == 0 {
        return Some(first.value);
    }
    if i >= points.len() {
        return Some(points[points.len() - 1].value);
    }
    let (a, b) = (points[i - 1], points[i]);
    let d = b.beat - a.beat;
    if d <= BEAT_EPS {
        return Some(a.value);
    }
    Some(a.value + (b.value - a.value) * shape(((beat - a.beat) / d) as f32, a.curve))
}

fn sort_points(p: &mut Vec<Point>) {
    p.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    // At most two points per beat (a vertical jump); equal neighbours collapse.
    let mut out: Vec<Point> = Vec::with_capacity(p.len());
    for &q in p.iter() {
        let n = out.len();
        if n >= 1 && (out[n - 1].beat - q.beat).abs() <= BEAT_EPS {
            if (out[n - 1].value - q.value).abs() < 1e-6 {
                out[n - 1].curve = q.curve;
                continue;
            }
            if n >= 2 && (out[n - 2].beat - q.beat).abs() <= BEAT_EPS {
                out[n - 1] = q;
                continue;
            }
        }
        out.push(q);
    }
    out.truncate(MAX_POINTS);
    *p = out;
}

fn clean(p: Point) -> Option<Point> {
    (p.beat.is_finite() && p.value.is_finite()).then(|| Point { beat: p.beat.max(0.0), value: p.value.clamp(0.0, 1.0), curve: if p.curve.is_finite() { p.curve.clamp(-1.0, 1.0) } else { 0.0 } })
}

// ---- range operations on one envelope ----

/// Points of [b0, b1] relative to b0, with the envelope values at both edges.
pub fn copy_range(p: &[Point], b0: f64, b1: f64) -> Vec<Point> {
    let Some(v0) = value_at(p, b0) else { return Vec::new() };
    let v1 = value_left(p, b1).unwrap_or(v0);
    let mut out = vec![Point { beat: 0.0, value: v0, curve: 0.0 }];
    let i0 = p.partition_point(|q| q.beat <= b0);
    if i0 > 0 {
        out[0].curve = p[i0 - 1].curve;
    }
    for q in p.iter().filter(|q| q.beat > b0 + BEAT_EPS && q.beat < b1 - BEAT_EPS) {
        out.push(Point { beat: q.beat - b0, ..*q });
    }
    out.push(Point { beat: b1 - b0, value: v1, curve: 0.0 });
    out
}

/// Removes the points inside [b0, b1]; the envelope keeps its values at both edges (a line between).
pub fn delete_range(p: &mut Vec<Point>, b0: f64, b1: f64) -> usize {
    if p.is_empty() || b1 <= b0 {
        return 0;
    }
    let v0 = value_left(p, b0).unwrap_or(0.0);
    let v1 = value_at(p, b1).unwrap_or(v0);
    let n = p.len();
    p.retain(|q| q.beat < b0 - BEAT_EPS || q.beat > b1 + BEAT_EPS);
    let removed = n - p.len();
    p.push(Point { beat: b0, value: v0, curve: 0.0 });
    p.push(Point { beat: b1, value: v1, curve: 0.0 });
    sort_points(p);
    removed
}

/// Writes `clip` (relative points) at `at`, replacing [at, at + span]; outside values stay.
pub fn paste(p: &mut Vec<Point>, clip: &[Point], at: f64) -> usize {
    let Some(last) = clip.last() else { return 0 };
    let span = last.beat;
    let (vl, vr) = if p.is_empty() { (clip[0].value, last.value) } else { (value_left(p, at).unwrap_or(0.0), value_at(p, at + span).unwrap_or(0.0)) };
    let had = !p.is_empty();
    p.retain(|q| q.beat < at - BEAT_EPS || q.beat > at + span + BEAT_EPS);
    let mut add: Vec<Point> = Vec::with_capacity(clip.len() + 2);
    if had {
        add.push(Point { beat: at, value: vl, curve: 0.0 });
    }
    for q in clip {
        add.push(Point { beat: at + q.beat, ..*q });
    }
    if had {
        add.push(Point { beat: at + span, value: vr, curve: 0.0 });
    }
    let i = p.partition_point(|q| q.beat < at);
    let n = add.len();
    p.splice(i..i, add);
    sort_points(p);
    n
}

/// Adds `d` (normalised) inside [b0, b1); four points hold the edges.
pub fn level(p: &mut Vec<Point>, b0: f64, b1: f64, d: f32) -> usize {
    map_values(p, b0, b1, |v| v + d)
}

/// Scales the values inside [b0, b1) by `k` about `pivot`.
pub fn scale(p: &mut Vec<Point>, b0: f64, b1: f64, k: f32, pivot: f32) -> usize {
    map_values(p, b0, b1, |v| pivot + (v - pivot) * k)
}

fn map_values(p: &mut Vec<Point>, b0: f64, b1: f64, f: impl Fn(f32) -> f32) -> usize {
    if p.is_empty() || b1 <= b0 {
        return 0;
    }
    let mut clip = copy_range(p, b0, b1);
    for q in &mut clip {
        q.value = f(q.value).clamp(0.0, 1.0);
    }
    paste(p, &clip, b0)
}

/// Shifts every point at or after `at` by `len` beats, holding the value at `at` across the gap.
pub fn insert_time(p: &mut Vec<Point>, at: f64, len: f64) -> usize {
    if p.is_empty() || len <= 0.0 {
        return 0;
    }
    let v = value_left(p, at).unwrap_or(0.0);
    let vr = value_at(p, at).unwrap_or(v);
    let mut n = 0;
    for q in p.iter_mut().filter(|q| q.beat >= at - BEAT_EPS) {
        q.beat += len;
        n += 1;
    }
    p.push(Point { beat: at, value: v, curve: 0.0 });
    p.push(Point { beat: at + len, value: v, curve: 0.0 });
    if (vr - v).abs() > 1e-6 {
        p.push(Point { beat: at + len, value: vr, curve: 0.0 });
    }
    sort_points(p);
    n
}

/// Removes [b0, b1) and pulls later points left.
pub fn delete_time(p: &mut Vec<Point>, b0: f64, b1: f64) -> usize {
    if p.is_empty() || b1 <= b0 {
        return 0;
    }
    let len = b1 - b0;
    let vl = value_left(p, b0).unwrap_or(0.0);
    let vr = value_at(p, b1).unwrap_or(vl);
    let n = p.len();
    p.retain(|q| q.beat < b0 - BEAT_EPS || q.beat >= b1 - BEAT_EPS);
    let removed = n - p.len();
    for q in p.iter_mut().filter(|q| q.beat >= b1 - BEAT_EPS) {
        q.beat = (q.beat - len).max(b0);
    }
    p.push(Point { beat: b0, value: vl, curve: 0.0 });
    p.push(Point { beat: b0, value: vr, curve: 0.0 });
    sort_points(p);
    removed
}

pub use super::auto_ops::thin;

/// Relative points of a shape over `span` beats.
pub fn shape_points(shape: u32, span: f64, cycles: u32, lo: f32, hi: f32) -> Vec<Point> {
    let cycles = cycles.clamp(1, 256);
    let cl = span / cycles as f64;
    let mut out = Vec::new();
    let pt = |b: f64, v: f32| Point { beat: b, value: v.clamp(0.0, 1.0), curve: 0.0 };
    for c in 0..cycles {
        let s = c as f64 * cl;
        match shape {
            0 => {
                out.push(pt(s, lo));
                out.push(pt(s + cl, hi));
            }
            1 | 5 => {
                out.push(pt(s, hi));
                out.push(pt(s + cl, lo));
            }
            2 => {
                out.push(pt(s, lo));
                out.push(pt(s + cl * 0.5, hi));
                out.push(pt(s + cl, lo));
            }
            3 => {
                for k in 0..=16 {
                    let x = k as f64 / 16.0;
                    let v = 0.5 + 0.5 * (core::f64::consts::TAU * x).sin();
                    out.push(pt(s + cl * x, lo + (hi - lo) * v as f32));
                }
            }
            _ => {
                out.push(pt(s, hi));
                out.push(pt(s + cl * 0.5, hi));
                out.push(pt(s + cl * 0.5, lo));
                out.push(pt(s + cl, lo));
            }
        }
    }
    out
}

/// Clipboard lane: the target it came from, its range and points relative to the copy start.
#[derive(Clone, Debug)]
struct ClipLane {
    target: Target,
    min: f32,
    max: f32,
    kind: u8,
    points: Vec<Point>,
}

pub struct Automation {
    pub lanes: Vec<Lane>,
    next_id: u32,
    /// Automation arm: control moves write breakpoints while recording.
    pub arm: bool,
    /// Time edits on clips move the automation with them (the UI applies the matching range op).
    pub lock: bool,
    pub rev: u32,
    clip: Vec<ClipLane>,
    /// Main synth parameter writes of this sample, applied by the engine after `render`.
    main_out: Vec<(u32, f32)>,
    /// Tempo a SONG lane asks for.
    pub tempo: Option<f64>,
    /// Targets touched through a setter; resolved on the next sample.
    pending: Vec<Target>,
    last_beat: f64,
}

impl Default for Automation {
    fn default() -> Self {
        Self::new()
    }
}

impl Automation {
    pub fn new() -> Self {
        Self { lanes: Vec::new(), next_id: 1, arm: false, lock: true, rev: 0, clip: Vec::new(), main_out: Vec::with_capacity(32), tempo: None, pending: Vec::with_capacity(16), last_beat: -1.0 }
    }

    pub fn find(&self, t: Target) -> Option<usize> {
        self.lanes.iter().position(|l| l.target == t)
    }

    pub fn by_id(&self, id: u32) -> Option<usize> {
        self.lanes.iter().position(|l| l.id == id)
    }

    pub fn lane(&self, id: u32) -> Option<&Lane> {
        self.lanes.iter().find(|l| l.id == id)
    }

    pub fn lane_mut(&mut self, id: u32) -> Option<&mut Lane> {
        self.lanes.iter_mut().find(|l| l.id == id)
    }

    pub fn any_overridden(&self) -> bool {
        self.lanes.iter().any(|l| l.overridden)
    }

    /// Main synth parameter writes of the last sample.
    #[inline]
    pub fn main_len(&self) -> usize {
        self.main_out.len()
    }

    #[inline]
    pub fn main_at(&self, i: usize) -> (u32, f32) {
        self.main_out[i]
    }

    fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    /// Serialises the lanes as a trailer: payload, its length, magic.
    pub fn put_tail(&self, out: &mut Vec<u8>) {
        if self.lanes.is_empty() && !self.arm && self.lock {
            return;
        }
        let start = out.len();
        out.push(1);
        out.push(self.arm as u8);
        out.push(self.lock as u8);
        out.extend_from_slice(&self.next_id.to_le_bytes());
        out.extend_from_slice(&(self.lanes.len() as u32).to_le_bytes());
        for l in &self.lanes {
            out.extend_from_slice(&l.id.to_le_bytes());
            out.extend_from_slice(&l.target.track.to_le_bytes());
            out.push(l.target.dev);
            out.extend_from_slice(&l.target.slot.to_le_bytes());
            out.extend_from_slice(&l.target.param.to_le_bytes());
            out.extend_from_slice(&l.min.to_le_bytes());
            out.extend_from_slice(&l.max.to_le_bytes());
            out.push(l.kind);
            out.extend_from_slice(&(l.points.len() as u32).to_le_bytes());
            for p in &l.points {
                out.extend_from_slice(&p.beat.to_le_bytes());
                out.extend_from_slice(&p.value.to_le_bytes());
                out.extend_from_slice(&p.curve.to_le_bytes());
            }
        }
        let len = (out.len() - start) as u32;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(TAIL_MAGIC);
    }

    /// Lanes stored in a document's trailer; `None` when the document has none.
    pub fn parse_tail(doc: &[u8]) -> Option<(bool, bool, u32, Vec<Lane>)> {
        let n = doc.len();
        if n < 8 || &doc[n - 4..] != TAIL_MAGIC {
            return None;
        }
        let len = u32::from_le_bytes(doc[n - 8..n - 4].try_into().ok()?) as usize;
        let b = doc.get(n.checked_sub(8 + len)?..n - 8)?;
        let mut i = 0usize;
        let mut take = |k: usize| take_bytes(b, &mut i, k);
        let ver = take(1)?[0];
        if ver != 1 {
            return None;
        }
        let arm = take(1)?[0] != 0;
        let lock = take(1)?[0] != 0;
        let u32_ = |s: &[u8]| u32::from_le_bytes(s.try_into().unwrap_or([0; 4]));
        let f32_ = |s: &[u8]| f32::from_le_bytes(s.try_into().unwrap_or([0; 4]));
        let next_id = u32_(take(4)?);
        let nl = u32_(take(4)?) as usize;
        if nl > MAX_LANES {
            return None;
        }
        let mut lanes = Vec::with_capacity(nl);
        for _ in 0..nl {
            let id = u32_(take(4)?);
            let track = u32_(take(4)?);
            let dev = take(1)?[0];
            let slot = u32_(take(4)?);
            let param = u32_(take(4)?);
            let min = f32_(take(4)?);
            let max = f32_(take(4)?);
            let kind = take(1)?[0];
            let np = u32_(take(4)?) as usize;
            if np > MAX_POINTS || !(min.is_finite() && max.is_finite()) {
                return None;
            }
            let mut l = Lane::new(id, Target::new(track, dev, slot, param), None);
            l.min = min;
            l.max = max;
            l.kind = kind.min(KIND_DB);
            l.points.reserve(np);
            for _ in 0..np {
                let beat = f64::from_le_bytes(take(8)?.try_into().ok()?);
                let value = f32_(take(4)?);
                let curve = f32_(take(4)?);
                if let Some(p) = clean(Point { beat, value, curve }) {
                    l.points.push(p);
                }
            }
            sort_points(&mut l.points);
            lanes.push(l);
        }
        Some((arm, lock, next_id, lanes))
    }
}

fn take_bytes<'a>(b: &'a [u8], i: &mut usize, k: usize) -> Option<&'a [u8]> {
    let s = b.get(*i..i.checked_add(k)?)?;
    *i += k;
    Some(s)
}

/// Serialises `a` after the rest of a session document.
pub fn put_tail(out: &mut Vec<u8>, a: &Automation) {
    a.put_tail(out);
}

// ---- parameter tables ----

pub const MIXER_PARAMS: [ParamSpec; 5] = [
    ps(0, "VOLUME", DB_FLOOR, 12.0, 0.0, KIND_DB),
    ps(1, "PAN", -1.0, 1.0, 0.0, KIND_LINEAR),
    ps(2, "MUTE", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(3, "SEND A", DB_FLOOR, 12.0, DB_FLOOR, KIND_DB),
    ps(4, "SEND B", DB_FLOOR, 12.0, DB_FLOOR, KIND_DB),
];

pub const SONG_PARAMS: [ParamSpec; 1] = [ps(0, "TEMPO", 40.0, 240.0, 120.0, KIND_LINEAR)];

/// SAMPLER fields that can be automated (ids = `inst_sampler::field`).
pub const SAMPLER_PARAMS: [ParamSpec; 40] = [
    ps(1, "START", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(2, "END", 0.0, 1.0, 1.0, KIND_LINEAR),
    ps(4, "LOOP LENGTH", 0.0, 1.0, 1.0, KIND_LINEAR),
    ps(7, "GAIN", -70.0, 24.0, 0.0, KIND_LINEAR),
    ps(8, "VOLUME", -70.0, 6.0, 0.0, KIND_LINEAR),
    ps(9, "VEL > VOL", 0.0, 1.0, 0.35, KIND_LINEAR),
    ps(10, "PAN", -1.0, 1.0, 0.0, KIND_LINEAR),
    ps(11, "SPREAD", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(12, "TRANSPOSE", -48.0, 48.0, 0.0, KIND_INT),
    ps(13, "DETUNE", -50.0, 50.0, 0.0, KIND_LINEAR),
    ps(18, "GLIDE TIME", 0.0, 5.0, 0.05, KIND_LINEAR),
    ps(20, "FILTER ON", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(21, "FILTER TYPE", 0.0, 3.0, 0.0, KIND_INT),
    ps(23, "FILTER FREQ", 20.0, 20_000.0, 20_000.0, KIND_LINEAR),
    ps(24, "FILTER RES", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(25, "FILTER DRIVE", 0.0, 24.0, 0.0, KIND_LINEAR),
    ps(26, "FILTER VEL", -48.0, 48.0, 0.0, KIND_LINEAR),
    ps(27, "FILTER KEY", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(28, "FILTER ENV", -72.0, 72.0, 0.0, KIND_LINEAR),
    ps(29, "F ENV ATTACK", 0.0, 20.0, 0.001, KIND_LINEAR),
    ps(30, "F ENV DECAY", 0.0, 20.0, 0.6, KIND_LINEAR),
    ps(31, "F ENV SUSTAIN", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(32, "F ENV RELEASE", 0.0, 20.0, 0.05, KIND_LINEAR),
    ps(33, "ATTACK", 0.0, 20.0, 0.001, KIND_LINEAR),
    ps(34, "DECAY", 0.0, 20.0, 0.6, KIND_LINEAR),
    ps(35, "SUSTAIN", 0.0, 1.0, 1.0, KIND_LINEAR),
    ps(36, "RELEASE", 0.0, 20.0, 0.05, KIND_LINEAR),
    ps(37, "PITCH ENV", -48.0, 48.0, 0.0, KIND_LINEAR),
    ps(42, "LFO SHAPE", 0.0, 5.0, 0.0, KIND_INT),
    ps(44, "LFO RATE", 0.01, 30.0, 1.0, KIND_LINEAR),
    ps(45, "LFO DIV", 0.0, 12.0, 5.0, KIND_INT),
    ps(48, "LFO OFFSET", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(50, "LFO > VOL", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(51, "LFO > PITCH", 0.0, 24.0, 0.0, KIND_LINEAR),
    ps(52, "LFO > PAN", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(53, "LFO > FILTER", 0.0, 72.0, 0.0, KIND_LINEAR),
    ps(58, "FADE IN", 0.0, 2.0, 0.0, KIND_LINEAR),
    ps(59, "FADE OUT", 0.0, 2.0, 0.05, KIND_LINEAR),
    ps(19, "REVERSE", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(65, "ROOT", 0.0, 127.0, 60.0, KIND_INT),
];

pub const KIT_PARAMS: [ParamSpec; 11] = [
    ps(0, "KIT VOLUME", DB_FLOOR, 12.0, 0.0, KIND_DB),
    ps(1, "RETURN A", DB_FLOOR, 12.0, 0.0, KIND_DB),
    ps(2, "RETURN B", DB_FLOOR, 12.0, 0.0, KIND_DB),
    ps(10, "MACRO 1", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(11, "MACRO 2", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(12, "MACRO 3", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(13, "MACRO 4", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(14, "MACRO 5", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(15, "MACRO 6", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(16, "MACRO 7", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(17, "MACRO 8", 0.0, 1.0, 0.0, KIND_LINEAR),
];

pub const PAD_PARAMS: [ParamSpec; 7] = [
    ps(0, "MUTE", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(1, "SOLO", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(2, "VOLUME", DB_FLOOR, 12.0, 0.0, KIND_DB),
    ps(3, "PAN", -1.0, 1.0, 0.0, KIND_LINEAR),
    ps(4, "SEND A", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(5, "SEND B", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(6, "PLAY NOTE", 0.0, 127.0, 60.0, KIND_INT),
];

pub const LAYER_PARAMS: [ParamSpec; 21] = [
    ps(1, "START", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(2, "LENGTH", 0.0, 1.0, 1.0, KIND_LINEAR),
    ps(3, "GAIN", -70.0, 24.0, 0.0, KIND_LINEAR),
    ps(4, "ATTACK", 0.0, 10.0, 0.0, KIND_LINEAR),
    ps(5, "HOLD", 0.0, 60.0, 60.0, KIND_LINEAR),
    ps(6, "DECAY", 0.001, 60.0, 0.3, KIND_LINEAR),
    ps(7, "GATE MODE", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(8, "TRANSPOSE", -48.0, 48.0, 0.0, KIND_LINEAR),
    ps(9, "DETUNE", -50.0, 50.0, 0.0, KIND_LINEAR),
    ps(10, "VEL > VOL", 0.0, 1.0, 1.0, KIND_LINEAR),
    ps(11, "PAN", -1.0, 1.0, 0.0, KIND_LINEAR),
    ps(12, "REVERSE", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(13, "FILTER ON", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(14, "FILTER TYPE", 0.0, 3.0, 0.0, KIND_INT),
    ps(15, "FILTER FREQ", 20.0, 20_000.0, 20_000.0, KIND_LINEAR),
    ps(16, "FILTER RES", 0.0, 1.0, 0.0, KIND_LINEAR),
    ps(17, "PEAK GAIN", -24.0, 24.0, 0.0, KIND_LINEAR),
    ps(18, "EFFECT", 0.0, 9.0, 0.0, KIND_INT),
    ps(19, "EFFECT 1", 0.0, 1.0, 0.5, KIND_LINEAR),
    ps(20, "EFFECT 2", 0.0, 1.0, 0.5, KIND_LINEAR),
    ps(22, "VEL MOD AMOUNT", -1.0, 1.0, 0.0, KIND_LINEAR),
];

const ARP_PARAMS: [ParamSpec; 17] = [
    ps(0, "STYLE", 0.0, 10.0, 0.0, KIND_INT),
    ps(1, "SYNC", 0.0, 1.0, 1.0, KIND_TOGGLE),
    ps(2, "RATE", 0.0, 10.0, 7.0, KIND_INT),
    ps(3, "TIME", 1.0, 2000.0, 125.0, KIND_LINEAR),
    ps(4, "GATE", 1.0, 200.0, 50.0, KIND_LINEAR),
    ps(5, "STEPS", 0.0, 8.0, 0.0, KIND_INT),
    ps(6, "DISTANCE", -24.0, 24.0, 12.0, KIND_INT),
    ps(7, "REPEATS", 0.0, 16.0, 0.0, KIND_INT),
    ps(8, "OFFSET", 0.0, 16.0, 0.0, KIND_INT),
    ps(9, "GROOVE", 0.0, 100.0, 0.0, KIND_LINEAR),
    ps(10, "HOLD", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(11, "RETRIGGER", 0.0, 2.0, 0.0, KIND_INT),
    ps(12, "RETRIG BEATS", 1.0, 16.0, 4.0, KIND_INT),
    ps(13, "VEL DECAY ON", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(14, "VEL DECAY", 0.0, 10000.0, 1000.0, KIND_LINEAR),
    ps(15, "VEL TARGET", 0.0, 127.0, 0.0, KIND_INT),
    ps(16, "VEL RETRIG", 0.0, 1.0, 1.0, KIND_TOGGLE),
];

const CHORD_PARAMS: [ParamSpec; 12] = [
    ps(0, "SHIFT 1", -36.0, 36.0, 0.0, KIND_INT),
    ps(1, "SHIFT 2", -36.0, 36.0, 0.0, KIND_INT),
    ps(2, "SHIFT 3", -36.0, 36.0, 0.0, KIND_INT),
    ps(3, "SHIFT 4", -36.0, 36.0, 0.0, KIND_INT),
    ps(4, "SHIFT 5", -36.0, 36.0, 0.0, KIND_INT),
    ps(5, "SHIFT 6", -36.0, 36.0, 0.0, KIND_INT),
    ps(6, "VELOCITY 1", 1.0, 200.0, 100.0, KIND_LINEAR),
    ps(7, "VELOCITY 2", 1.0, 200.0, 100.0, KIND_LINEAR),
    ps(8, "VELOCITY 3", 1.0, 200.0, 100.0, KIND_LINEAR),
    ps(9, "VELOCITY 4", 1.0, 200.0, 100.0, KIND_LINEAR),
    ps(10, "VELOCITY 5", 1.0, 200.0, 100.0, KIND_LINEAR),
    ps(11, "VELOCITY 6", 1.0, 200.0, 100.0, KIND_LINEAR),
];

const NOTE_LENGTH_PARAMS: [ParamSpec; 8] = [
    ps(0, "TRIGGER", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(1, "SYNC", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(2, "RATE", 0.0, 10.0, 3.0, KIND_INT),
    ps(3, "TIME", 1.0, 10000.0, 250.0, KIND_LINEAR),
    ps(4, "GATE", 1.0, 1000.0, 100.0, KIND_LINEAR),
    ps(5, "RELEASE VEL", 0.0, 100.0, 0.0, KIND_LINEAR),
    ps(6, "DECAY", 0.0, 60000.0, 0.0, KIND_LINEAR),
    ps(7, "KEY SCALE", -100.0, 100.0, 0.0, KIND_LINEAR),
];

const PITCH_PARAMS: [ParamSpec; 4] = [
    ps(0, "TRANSPOSE", -48.0, 48.0, 0.0, KIND_INT),
    ps(1, "LOWEST", 0.0, 127.0, 0.0, KIND_INT),
    ps(2, "RANGE", 0.0, 127.0, 127.0, KIND_INT),
    ps(3, "MODE", 0.0, 2.0, 0.0, KIND_INT),
];

const RANDOM_PARAMS: [ParamSpec; 5] = [
    ps(0, "CHANCE", 0.0, 100.0, 50.0, KIND_LINEAR),
    ps(1, "CHOICES", 1.0, 24.0, 1.0, KIND_INT),
    ps(2, "INTERVAL", 1.0, 24.0, 12.0, KIND_INT),
    ps(3, "SIGN", 0.0, 2.0, 0.0, KIND_INT),
    ps(4, "MODE", 0.0, 1.0, 0.0, KIND_TOGGLE),
];

const SCALE_PARAMS: [ParamSpec; 6] = [
    ps(0, "ROOT", 0.0, 11.0, 0.0, KIND_INT),
    ps(1, "TYPE", 0.0, 15.0, 0.0, KIND_INT),
    ps(2, "TRANSPOSE", -36.0, 36.0, 0.0, KIND_INT),
    ps(3, "FOLD", 0.0, 1.0, 0.0, KIND_TOGGLE),
    ps(4, "LOWEST", 0.0, 127.0, 0.0, KIND_INT),
    ps(5, "RANGE", 0.0, 127.0, 127.0, KIND_INT),
];

const VELOCITY_PARAMS: [ParamSpec; 9] = [
    ps(0, "OPERATION", 0.0, 2.0, 0.0, KIND_INT),
    ps(1, "MODE", 0.0, 2.0, 0.0, KIND_INT),
    ps(2, "DRIVE", -64.0, 64.0, 0.0, KIND_LINEAR),
    ps(3, "COMPAND", -64.0, 64.0, 0.0, KIND_LINEAR),
    ps(4, "RANDOM", 0.0, 64.0, 0.0, KIND_LINEAR),
    ps(5, "OUT HI", 1.0, 127.0, 127.0, KIND_INT),
    ps(6, "OUT LOW", 1.0, 127.0, 1.0, KIND_INT),
    ps(7, "RANGE", 0.0, 127.0, 127.0, KIND_INT),
    ps(8, "LOWEST", 0.0, 127.0, 0.0, KIND_INT),
];

/// Fields of a MIDI effect kind (1 ARP .. 7 VELOCITY).
pub fn midifx_params(kind: u32) -> &'static [ParamSpec] {
    match kind {
        1 => &ARP_PARAMS,
        2 => &CHORD_PARAMS,
        3 => &NOTE_LENGTH_PARAMS,
        4 => &PITCH_PARAMS,
        5 => &RANDOM_PARAMS,
        6 => &SCALE_PARAMS,
        7 => &VELOCITY_PARAMS,
        _ => &[],
    }
}

#[inline]
fn db_to_gain(db: f32) -> f32 {
    if db <= DB_FLOOR + 0.01 {
        0.0
    } else {
        10f32.powf(db / 20.0).min(4.0)
    }
}

#[inline]
fn gain_to_db(g: f32) -> f32 {
    if g <= 1e-6 {
        DB_FLOOR
    } else {
        (20.0 * g.log10()).clamp(DB_FLOOR, 12.0)
    }
}

/// Decodes the undo-merge key of a setter into the target it edits.
fn target_of_edit(kind: u32, key: u32) -> Option<Target> {
    Some(match kind {
        1 => {
            let (track, field) = (key / 16, key % 16);
            let param = match field {
                0 => 0,
                1 => 1,
                2 => 2,
                4 => 3,
                5 => 4,
                _ => return None,
            };
            Target::new(track, DEV_MIXER, 0, param)
        }
        2 => Target::new(key / 4096, DEV_FX, 0, key % 4096),
        4 => Target::new(key / 8192, DEV_SYNTH, 0, key % 8192),
        20 => Target::new(key / 4096, DEV_KIT, KIT_PAD_SLOT + (key % 4096) / 32, key % 32),
        21 => {
            let (track, rest) = (key / 65536, key % 65536);
            let (pad, layer, field) = (rest / 512, (rest % 512) / 64, rest % 64);
            Target::new(track, DEV_KIT, KIT_LAYER_SLOT + pad * 4 + layer, field)
        }
        22 => Target::new(key / 64, DEV_KIT, 0, key % 64),
        26 => Target::new(key / 256, DEV_SAMPLER, 0, key % 256),
        70 => Target::new(key / 256, DEV_POLY, 0, key % 256),
        71 => Target::new(key / 256, DEV_SIMPLE, 0, key % 256),
        super::midifx::UNDO_KIND_FIELD => Target::new(key >> 16, DEV_MIDIFX, (key >> 8) & 0xFF, key & 0xFF),
        _ => return None,
    })
}

// ---- MIDI effect access (E1's chain API) ----

impl Session {
    fn mfx_count(&self, track: u32) -> u32 {
        if track as usize >= MAX_TRACKS {
            return 0;
        }
        self.midifx_count(track as usize) as u32
    }

    fn mfx_kind(&self, track: u32, slot: u32) -> u32 {
        if track as usize >= MAX_TRACKS {
            return 0;
        }
        self.midifx_kind(track as usize, slot as usize) as u32
    }

    fn mfx_get(&self, track: u32, slot: u32, field: u32) -> Option<f32> {
        if track as usize >= MAX_TRACKS {
            return None;
        }
        self.midifx_get(track as usize, slot as usize, field as usize)
    }

    fn mfx_set(&mut self, track: u32, slot: u32, field: u32, v: f32) {
        if let Some(t) = self.tracks.get_mut(track as usize).filter(|t| t.used) {
            t.mfx.set(slot as usize, field as usize, v);
        }
    }
}

impl Session {
    // ---- parameter catalogue ----

    fn ordinary(&self, track: u32) -> Option<&super::Track> {
        self.tracks.get(track as usize).filter(|t| t.used && (track as usize) < MAX_TRACKS)
    }

    /// The instrument device of a track for automation (track 0 with the main engine = SYNTH).
    fn auto_inst(&self, track: u32) -> InstKind {
        match self.ordinary(track) {
            Some(t) if t.is_midi() => t.inst,
            _ => InstKind::None,
        }
    }

    /// Name / range of a target the engine knows; `None` for SYNTH and AUDIO FX params.
    pub fn auto_spec(&self, t: Target) -> Option<ParamSpec> {
        let find = |list: &[ParamSpec]| list.iter().copied().find(|p| p.param == t.param);
        match t.dev {
            DEV_MIXER => find(&MIXER_PARAMS),
            DEV_SONG => find(&SONG_PARAMS),
            DEV_SAMPLER => find(&SAMPLER_PARAMS),
            DEV_KIT if t.slot == 0 => find(&KIT_PARAMS),
            DEV_KIT if t.slot >= KIT_LAYER_SLOT => find(&LAYER_PARAMS),
            DEV_KIT => find(&PAD_PARAMS),
            DEV_MIDIFX => find(midifx_params(self.mfx_kind(t.track, t.slot))),
            DEV_POLY => super::inst_poly::PARAMS.get(t.param as usize).map(|p| p.spec(t.param)),
            DEV_SIMPLE => super::inst_simple::PARAMS.get(t.param as usize).map(|p| p.spec(t.param)),
            _ => None,
        }
    }

    /// Devices of a track that own automatable parameters: (dev, slot, sub-kind, lanes with points).
    pub fn auto_devices(&self, track: u32) -> Vec<(u8, u32, u32, u32)> {
        let lanes = |dev: u8, slot: u32| self.auto.lanes.iter().filter(|l| l.target.track == track && l.target.dev == dev && l.target.slot == slot && !l.points.is_empty()).count() as u32;
        let mut out = Vec::new();
        let ordinary = self.ordinary(track).is_some();
        if ordinary {
            for s in 0..self.mfx_count(track) {
                out.push((DEV_MIDIFX, s, self.mfx_kind(track, s), lanes(DEV_MIDIFX, s)));
            }
            match self.auto_inst(track) {
                InstKind::Synth => out.push((DEV_SYNTH, 0, 1, lanes(DEV_SYNTH, 0))),
                InstKind::Sampler => out.push((DEV_SAMPLER, 0, 2, lanes(DEV_SAMPLER, 0))),
                InstKind::DrumKit => {
                    out.push((DEV_KIT, 0, 3, lanes(DEV_KIT, 0)));
                    if let Some(k) = self.tracks[track as usize].kit() {
                        for pad in k.pads_used() {
                            let slot = KIT_PAD_SLOT + pad as u32;
                            out.push((DEV_KIT, slot, 3, lanes(DEV_KIT, slot)));
                        }
                    }
                }
                InstKind::PolySynth => out.push((DEV_POLY, 0, 4, lanes(DEV_POLY, 0))),
                InstKind::SimpleSampler => out.push((DEV_SIMPLE, 0, 5, lanes(DEV_SIMPLE, 0))),
                InstKind::None => {}
            }
        }
        if ordinary || self.chain(track as usize).is_some() || track == master_id() {
            out.push((DEV_FX, 0, 0, lanes(DEV_FX, 0)));
            out.push((DEV_MIXER, 0, 0, lanes(DEV_MIXER, 0)));
        }
        if track == master_id() {
            out.push((DEV_SONG, 0, 0, lanes(DEV_SONG, 0)));
        }
        // Lanes on devices no longer listed (e.g. a layer) stay reachable.
        for l in self.auto.lanes.iter().filter(|l| l.target.track == track) {
            if !out.iter().any(|d| d.0 == l.target.dev && d.1 == l.target.slot) {
                out.push((l.target.dev, l.target.slot, 0, lanes(l.target.dev, l.target.slot)));
            }
        }
        out
    }

    /// Parameters of one device: (spec, lane id or -1, overridden, current norm). Lanes first.
    pub fn auto_params(&mut self, track: u32, dev: u8, slot: u32) -> Vec<(ParamSpec, i32, bool, f32)> {
        let mut specs: Vec<ParamSpec> = match dev {
            DEV_MIXER if track == master_id() => MIXER_PARAMS[..3].to_vec(),
            DEV_MIXER => MIXER_PARAMS.to_vec(),
            DEV_SONG => SONG_PARAMS.to_vec(),
            DEV_SAMPLER => SAMPLER_PARAMS.to_vec(),
            DEV_KIT if slot == 0 => KIT_PARAMS.to_vec(),
            DEV_KIT if slot >= KIT_LAYER_SLOT => LAYER_PARAMS.to_vec(),
            DEV_KIT => PAD_PARAMS.to_vec(),
            DEV_MIDIFX => midifx_params(self.mfx_kind(track, slot)).to_vec(),
            DEV_POLY => super::inst_poly::PARAMS.iter().enumerate().map(|(i, p)| p.spec(i as u32)).collect(),
            DEV_SIMPLE => super::inst_simple::PARAMS.iter().enumerate().map(|(i, p)| p.spec(i as u32)).collect(),
            _ => Vec::new(),
        };
        for l in self.auto.lanes.iter().filter(|l| l.target.track == track && l.target.dev == dev && l.target.slot == slot) {
            if !specs.iter().any(|s| s.param == l.target.param) {
                specs.push(ps(l.target.param, "", l.min, l.max, l.min, l.kind));
            }
        }
        let mut out: Vec<(ParamSpec, i32, bool, f32)> = Vec::with_capacity(specs.len());
        for s in specs {
            let t = Target::new(track, dev, slot, s.param);
            let (id, ov) = match self.auto.find(t) {
                Some(i) => (self.auto.lanes[i].id as i32, self.auto.lanes[i].overridden),
                None => (-1, false),
            };
            let cur = self.auto_read(t, None).map_or(f32::NAN, |r| {
                let span = s.max - s.min;
                if span.abs() < 1e-12 {
                    0.0
                } else {
                    ((r - s.min) / span).clamp(0.0, 1.0)
                }
            });
            out.push((s, id, ov, cur));
        }
        out.sort_by_key(|e| e.1 < 0);
        out
    }

    // ---- target access ----

    /// Current real value of a target (`fallback` for the main synth, which the session cannot read).
    pub fn auto_read(&mut self, t: Target, fallback: Option<f32>) -> Option<f32> {
        let ti = t.track as usize;
        match t.dev {
            DEV_MIXER => {
                let st = self.strip_mut(ti)?;
                Some(match t.param {
                    0 => gain_to_db(st.gain),
                    1 => st.pan,
                    2 => st.mute as u8 as f32,
                    3 => gain_to_db(st.send[0]),
                    4 => gain_to_db(st.send[1]),
                    _ => return None,
                })
            }
            DEV_SYNTH => {
                if ti == 0 {
                    return fallback;
                }
                self.tracks.get(ti).filter(|t| t.used)?.synth.as_ref().map(|e| e.get_param(t.param))
            }
            DEV_SAMPLER => self.ordinary(t.track)?.smp().map(|s| s.get(t.param)),
            DEV_KIT => {
                let k = self.ordinary(t.track)?.kit()?;
                Some(if t.slot == 0 {
                    k.get(t.param)
                } else if t.slot >= KIT_LAYER_SLOT {
                    let s = (t.slot - KIT_LAYER_SLOT) as usize;
                    k.layer_get(s / 4, s % 4, t.param)
                } else {
                    k.pad_get((t.slot - KIT_PAD_SLOT) as usize, t.param)
                })
            }
            DEV_FX => self.chain(ti).map(|c| c.get(t.param)),
            DEV_MIDIFX => self.mfx_get(t.track, t.slot, t.param),
            DEV_SONG => Some(if self.bpm > 0.0 { self.bpm as f32 } else { 120.0 }),
            DEV_POLY => self.ordinary(t.track)?.poly().map(|s| s.get(t.param)),
            DEV_SIMPLE => self.ordinary(t.track)?.ssmp().map(|s| s.get(t.param)),
            _ => fallback,
        }
    }

    /// Writes a real value to a target without an undo step.
    pub fn auto_write(&mut self, t: Target, real: f32) {
        let ti = t.track as usize;
        match t.dev {
            DEV_MIXER => {
                let Some(st) = self.strip_mut(ti) else { return };
                match t.param {
                    0 => st.gain = db_to_gain(real),
                    1 => st.pan = real.clamp(-1.0, 1.0),
                    2 => st.mute = real >= 0.5,
                    3 => st.send[0] = db_to_gain(real),
                    4 => st.send[1] = db_to_gain(real),
                    _ => {}
                }
            }
            DEV_SYNTH => {
                if ti == 0 {
                    if self.auto.main_out.len() < 256 {
                        self.auto.main_out.push((t.param, real));
                    }
                } else if let Some(e) = self.tracks.get_mut(ti).filter(|t| t.used).and_then(|t| t.synth.as_deref_mut()) {
                    e.set_param(t.param, real);
                }
            }
            DEV_SAMPLER => {
                if let Some(s) = self.tracks.get_mut(ti).filter(|t| t.used).and_then(|t| t.smp_mut()) {
                    s.set(t.param, real);
                }
            }
            DEV_KIT => {
                let Some(k) = self.tracks.get_mut(ti).filter(|t| t.used).and_then(|t| t.kit_mut()) else { return };
                if t.slot == 0 {
                    k.set(t.param, real);
                } else if t.slot >= KIT_LAYER_SLOT {
                    let s = (t.slot - KIT_LAYER_SLOT) as usize;
                    if s / 4 < super::inst_drumkit::NUM_PADS && s % 4 < k.pad_get(s / 4, super::inst_drumkit::pf::LAYERS) as usize {
                        k.layer_set(s / 4, s % 4, t.param, real);
                    }
                } else {
                    k.pad_set((t.slot - KIT_PAD_SLOT) as usize, t.param, real);
                }
            }
            DEV_FX => {
                if let Some(c) = self.chain_mut(ti) {
                    c.set(t.param, real);
                }
            }
            DEV_MIDIFX => self.mfx_set(t.track, t.slot, t.param, real),
            DEV_SONG => self.auto.tempo = Some(real.clamp(40.0, 240.0) as f64),
            DEV_POLY => {
                if let Some(s) = self.tracks.get_mut(ti).filter(|t| t.used).and_then(|t| t.poly_mut()) {
                    s.set(t.param, real);
                }
            }
            DEV_SIMPLE => {
                if let Some(s) = self.tracks.get_mut(ti).filter(|t| t.used).and_then(|t| t.ssmp_mut()) {
                    s.set(t.param, real);
                }
            }
            _ => {}
        }
    }

    // ---- lanes ----

    /// The lane of a target; created (when `create`) with the engine's range for known targets.
    pub fn auto_lane(&mut self, t: Target, create: bool) -> Option<u32> {
        if let Some(i) = self.auto.find(t) {
            return Some(self.auto.lanes[i].id);
        }
        if !create || self.auto.lanes.len() >= MAX_LANES || t.dev > DEV_SIMPLE {
            return None;
        }
        let spec = self.auto_spec(t);
        let id = self.auto.next_id;
        self.auto.next_id = self.auto.next_id.wrapping_add(1).max(1);
        self.auto.lanes.push(Lane::new(id, t, spec));
        self.auto.bump();
        Some(id)
    }

    pub fn auto_lane_range(&mut self, lane: u32, min: f32, max: f32, kind: u8) -> bool {
        if !(min.is_finite() && max.is_finite()) || min == max {
            return false;
        }
        let Some(l) = self.auto.lane_mut(lane) else { return false };
        l.min = min;
        l.max = max;
        l.kind = kind.min(KIND_DB);
        l.last = f32::NAN;
        self.auto.bump();
        true
    }

    pub fn auto_lane_remove(&mut self, lane: u32) -> bool {
        let Some(i) = self.auto.by_id(lane) else { return false };
        self.auto.lanes.remove(i);
        self.auto.bump();
        true
    }

    /// Lanes on `track` (or every lane for `None`).
    pub fn auto_lane_ids(&self, track: Option<u32>) -> Vec<u32> {
        self.auto.lanes.iter().filter(|l| track.map_or(true, |t| l.target.track == t)).map(|l| l.id).collect()
    }

    fn edit_points<R>(&mut self, lane: u32, f: impl FnOnce(&mut Vec<Point>) -> R) -> Option<R> {
        let l = self.auto.lane_mut(lane)?;
        let r = f(&mut l.points);
        l.last = f32::NAN;
        self.auto.bump();
        Some(r)
    }

    pub fn auto_points_set(&mut self, lane: u32, pts: &[Point]) -> Option<usize> {
        self.edit_points(lane, |p| {
            p.clear();
            p.extend(pts.iter().filter_map(|&q| clean(q)));
            sort_points(p);
            p.len()
        })
    }

    pub fn auto_point_add(&mut self, lane: u32, beat: f64, value: f32, curve: f32) -> Option<usize> {
        let q = clean(Point { beat, value, curve })?;
        self.edit_points(lane, |p| {
            if p.len() >= MAX_POINTS {
                return None;
            }
            let i = p.partition_point(|x| x.beat < q.beat - BEAT_EPS);
            if i < p.len() && (p[i].beat - q.beat).abs() <= BEAT_EPS {
                p[i] = q;
            } else {
                p.insert(i, q);
            }
            Some(i)
        })
        .flatten()
    }

    pub fn auto_point_move(&mut self, lane: u32, index: usize, beat: f64, value: f32) -> Option<usize> {
        if !(beat.is_finite() && value.is_finite()) {
            return None;
        }
        self.edit_points(lane, |p| {
            if index >= p.len() {
                return None;
            }
            let lo = if index > 0 { p[index - 1].beat } else { 0.0 };
            let hi = if index + 1 < p.len() { p[index + 1].beat } else { f64::INFINITY };
            p[index].beat = beat.clamp(lo, hi).max(0.0);
            p[index].value = value.clamp(0.0, 1.0);
            Some(index)
        })
        .flatten()
    }

    pub fn auto_point_curve(&mut self, lane: u32, index: usize, curve: f32) -> bool {
        if !curve.is_finite() {
            return false;
        }
        self.edit_points(lane, |p| match p.get_mut(index) {
            Some(q) => {
                q.curve = curve.clamp(-1.0, 1.0);
                true
            }
            None => false,
        })
        .unwrap_or(false)
    }

    pub fn auto_point_remove(&mut self, lane: u32, index: usize) -> bool {
        self.edit_points(lane, |p| {
            if index < p.len() {
                p.remove(index);
                true
            } else {
                false
            }
        })
        .unwrap_or(false)
    }

    // ---- range operations ----

    /// Lanes a range command acts on: one lane id, or every lane of a track (`target` < 0).
    fn range_lanes(&self, target: i64) -> Vec<u32> {
        if target >= 0 {
            self.auto.lane(target as u32).map(|l| vec![l.id]).unwrap_or_default()
        } else {
            self.auto_lane_ids(Some((-target - 1) as u32))
        }
    }

    /// Range op `op` (see the contract) on a lane or on every lane of a track.
    pub fn auto_edit(&mut self, target: i64, op: u32, b0: f64, b1: f64, a: f64, b: f64) -> i32 {
        if !(b0.is_finite() && b1.is_finite()) {
            return 0;
        }
        let (b0, b1) = (b0.max(0.0), b1.max(0.0));
        let lanes = self.range_lanes(target);
        if op == 3 {
            return self.auto_paste(target, b0);
        }
        if op == 1 || op == 2 {
            self.auto.clip = lanes
                .iter()
                .filter_map(|&id| self.auto.lane(id))
                .filter(|l| !l.points.is_empty())
                .map(|l| ClipLane { target: l.target, min: l.min, max: l.max, kind: l.kind, points: copy_range(&l.points, b0, b1) })
                .collect();
            if op == 1 {
                return self.auto.clip.len() as i32;
            }
        }
        let mut n = 0i32;
        for id in lanes {
            let r = self.edit_points(id, |p| match op {
                0 | 2 => delete_range(p, b0, b1),
                4 => {
                    let c = copy_range(p, b0, b1);
                    paste(p, &c, b1)
                }
                5 => {
                    let c = copy_range(p, b0, b1);
                    delete_range(p, b0, b1);
                    paste(p, &c, (b0 + a).max(0.0))
                }
                6 => level(p, b0, b1, a as f32),
                7 => scale(p, b0, b1, a as f32, b as f32),
                8 => insert_time(p, b0, b1 - b0),
                9 => delete_time(p, b0, b1),
                10 => {
                    let c = copy_range(p, b0, b1);
                    insert_time(p, b1, b1 - b0);
                    paste(p, &c, b1)
                }
                11 => thin(p, b0, b1, a.max(0.0) as f32),
                12 => super::auto_ops::write_range(p, b0, b1, a as f32),
                13 => super::auto_ops::glide(p, b0, b1, a as f32),
                14 => super::auto_ops::trim(p, b0, b1, a as f32),
                _ => 0,
            });
            n += r.unwrap_or(0) as i32;
        }
        n
    }

    fn auto_paste(&mut self, target: i64, at: f64) -> i32 {
        let clip = self.auto.clip.clone();
        let mut n = 0;
        if target >= 0 {
            let Some(c) = clip.first() else { return 0 };
            return self.edit_points(target as u32, |p| paste(p, &c.points, at)).unwrap_or(0) as i32;
        }
        let track = (-target - 1) as u32;
        for c in clip {
            let t = Target { track, ..c.target };
            let Some(id) = self.auto_lane(t, true) else { continue };
            if let Some(l) = self.auto.lane_mut(id) {
                if l.points.is_empty() {
                    l.min = c.min;
                    l.max = c.max;
                    l.kind = c.kind;
                }
            }
            n += self.edit_points(id, |p| paste(p, &c.points, at)).unwrap_or(0) as i32;
        }
        n
    }

    /// SHAPES over [b0, b1) (overwrites the range).
    pub fn auto_shape(&mut self, target: i64, b0: f64, b1: f64, shape: u32, cycles: u32, lo: f32, hi: f32) -> i32 {
        if !(b0.is_finite() && b1.is_finite() && lo.is_finite() && hi.is_finite()) || b1 <= b0 {
            return 0;
        }
        let pts = shape_points(shape, b1 - b0, cycles, lo, hi);
        let mut n = 0;
        for id in self.range_lanes(target) {
            n += self.edit_points(id, |p| paste(p, &pts, b0.max(0.0))).unwrap_or(0) as i32;
        }
        n
    }

    // ---- override / re-enable / touches ----

    /// BACK TO ARRANGEMENT for one lane or all (`None`); returns lanes re-enabled.
    pub fn auto_reenable(&mut self, lane: Option<u32>) -> usize {
        let mut n = 0;
        for l in self.auto.lanes.iter_mut().filter(|l| lane.map_or(true, |id| l.id == id)) {
            if l.overridden {
                l.overridden = false;
                l.last = f32::NAN;
                n += 1;
            }
        }
        if n > 0 {
            self.auto.bump();
        }
        n
    }

    /// Setter hook: the undo-merge key of an edit names the target the user moved.
    pub fn auto_on_edit(&mut self, kind: u32, key: u32) {
        let Some(t) = target_of_edit(kind, key) else { return };
        if self.auto.lanes.is_empty() && !self.auto.arm && !self.amode_any_write() {
            return;
        }
        if !self.auto.pending.contains(&t) && self.auto.pending.len() < 64 {
            self.auto.pending.push(t);
        }
        if !self.auto_recording() {
            self.auto_touched(t, None);
        }
    }

    fn auto_recording(&self) -> bool {
        self.auto.arm && self.rec.state == super::input::REC_ON && self.playing
    }

    /// A control of target `t` moved (value `real` when the UI reports it).
    pub fn auto_touch(&mut self, t: Target, real: Option<f32>) {
        self.auto_touched(t, real);
    }

    fn auto_touched(&mut self, t: Target, real: Option<f32>) {
        if self.amode_touched(t, real) {
            return;
        }
        let hold = (TOUCH_HOLD_S * self.sample_rate()) as u32;
        if self.auto_recording() {
            let Some(id) = self.auto_lane(t, true) else { return };
            let Some(l) = self.auto.lane_mut(id) else { return };
            if l.touch == 0 {
                l.rec_beat = f64::NAN;
                l.rec_n = 0;
            }
            l.touch = hold.max(1);
            l.overridden = false;
            if let Some(v) = real.filter(|v| v.is_finite()) {
                l.touch_val = v;
            }
            return;
        }
        let Some(i) = self.auto.find(t) else { return };
        let l = &mut self.auto.lanes[i];
        if let Some(v) = real.filter(|v| v.is_finite()) {
            l.touch_val = v;
        }
        if !l.points.is_empty() && !l.overridden {
            l.overridden = true;
            self.auto.bump();
        }
    }

    /// Finger up: a recorded touch ends now.
    pub fn auto_release(&mut self, t: Target) {
        if let Some(i) = self.auto.find(t) {
            if self.auto.lanes[i].touch > 0 {
                self.auto.lanes[i].touch = 1;
            }
        }
    }

    /// Writes one recorded value at `beat` over what the lane had there.
    fn auto_rec_point(&mut self, i: usize, beat: f64, real: f32) {
        let l = &mut self.auto.lanes[i];
        let v = l.to_norm(real);
        let from = if l.rec_beat.is_finite() && l.rec_beat <= beat { l.rec_beat } else { beat };
        let p = &mut l.points;
        if from < beat {
            p.retain(|q| q.beat <= from + BEAT_EPS || q.beat > beat + BEAT_EPS);
        }
        let first = !l.rec_beat.is_finite() || l.rec_beat > beat;
        if first {
            // A new touch (or a loop wrap): keep the envelope up to here, then jump to the touched value.
            let before = value_left(p, beat);
            p.retain(|q| (q.beat - beat).abs() > BEAT_EPS);
            if let Some(b) = before {
                let i = p.partition_point(|q| q.beat < beat);
                p.insert(i, Point { beat, value: b, curve: 0.0 });
            }
            l.rec_n = 0;
        }
        let i = p.partition_point(|q| q.beat <= beat + BEAT_EPS);
        let q = Point { beat, value: v, curve: 0.0 };
        if l.rec_n >= 2 && i >= 2 {
            let (a, m) = (p[i - 2], p[i - 1]);
            if beat - a.beat < REC_MIN_GAP {
                p[i - 1] = q;
                l.rec_beat = beat;
                return;
            }
            if beat - a.beat > BEAT_EPS && m.beat > a.beat {
                let x = ((m.beat - a.beat) / (beat - a.beat)) as f32;
                if (a.value + (v - a.value) * x - m.value).abs() <= REC_TOL {
                    p[i - 1] = q;
                    l.rec_beat = beat;
                    return;
                }
            }
        }
        if i > 0 && l.rec_n > 0 && (p[i - 1].beat - beat).abs() <= BEAT_EPS {
            p[i - 1] = q;
        } else if p.len() < MAX_POINTS {
            p.insert(i, q);
            l.rec_n += 1;
        }
        l.rec_beat = beat;
    }

    /// One sample of automation: resolves touches, records, and writes every envelope that moved.
    pub(super) fn auto_tick(&mut self) {
        self.auto.main_out.clear();
        if self.auto.lanes.is_empty() && self.auto.pending.is_empty() {
            self.auto.tempo = None;
            return;
        }
        let playing = self.playing;
        let beat = self.current_tick() / PPQN;
        if beat < self.auto.last_beat - 1e-6 {
            for l in &mut self.auto.lanes {
                l.last = f32::NAN;
            }
        }
        self.auto.last_beat = beat;
        self.amodes_tick(beat);
        let recording = self.auto_recording();
        while let Some(t) = self.auto.pending.pop() {
            if recording {
                self.auto_touched(t, None);
            }
        }
        let mut tempo_lane = false;
        let mut changed = false;
        for i in 0..self.auto.lanes.len() {
            if self.amode_skips(i) {
                continue;
            }
            let (t, touch) = (self.auto.lanes[i].target, self.auto.lanes[i].touch);
            if t.dev == DEV_SONG && !self.auto.lanes[i].points.is_empty() && !self.auto.lanes[i].overridden {
                tempo_lane = true;
            }
            if touch > 0 {
                self.auto.lanes[i].touch = touch - 1;
                if recording {
                    let fb = Some(self.auto.lanes[i].touch_val).filter(|v| v.is_finite());
                    if let Some(real) = self.auto_read(t, fb) {
                        self.auto_rec_point(i, beat, real);
                        changed = true;
                    }
                    if touch == 1 {
                        self.auto.lanes[i].rec_beat = f64::NAN;
                    }
                }
                continue;
            }
            let l = &self.auto.lanes[i];
            if l.overridden || !playing {
                continue;
            }
            let Some(v) = l.value_at(beat) else { continue };
            if (v - l.last).abs() < 1e-5 {
                continue;
            }
            let real = l.to_real(v);
            self.auto.lanes[i].last = v;
            self.auto_write(t, real);
        }
        if changed {
            self.auto.bump();
        }
        if !tempo_lane {
            self.auto.tempo = None;
        }
    }

    // ---- track and time edits ----

    /// Time-range command on `tracks` (ticks): with "locked to clips" on, their lanes follow.
    pub fn auto_time_edit(&mut self, tracks: &[usize], op: super::tracks::TimeEdit) {
        use super::tracks::TimeEdit;
        if !self.auto.lock {
            return;
        }
        let ids: Vec<u32> = self.auto.lanes.iter().filter(|l| tracks.contains(&(l.target.track as usize)) && !l.points.is_empty()).map(|l| l.id).collect();
        let k = 1.0 / PPQN;
        for id in ids {
            self.edit_points(id, |p| match op {
                TimeEdit::DeleteShift { a, b } => delete_time(p, a * k, b * k),
                TimeEdit::Clear { a, b } => delete_range(p, a * k, b * k),
                TimeEdit::Insert { at, len } => insert_time(p, at * k, len * k),
                TimeEdit::Copy { a, b, to } => {
                    let c = copy_range(p, a * k, b * k);
                    paste(p, &c, to * k)
                }
            });
        }
    }

    /// Track `dst` was made as a copy of `src`: its lanes are copied.
    pub fn auto_copy_track(&mut self, src: u32, dst: u32) {
        let copies: Vec<Lane> = self.auto.lanes.iter().filter(|l| l.target.track == src).cloned().collect();
        for mut l in copies {
            if self.auto.lanes.len() >= MAX_LANES {
                break;
            }
            l.id = self.auto.next_id;
            self.auto.next_id = self.auto.next_id.wrapping_add(1).max(1);
            l.target.track = dst;
            l.overridden = false;
            l.last = f32::NAN;
            l.touch = 0;
            self.auto.lanes.retain(|x| x.target != l.target);
            self.auto.lanes.push(l);
        }
        self.auto.bump();
    }

    /// Track `id` was deleted: its lanes go.
    pub fn auto_track_removed(&mut self, id: u32) {
        let n = self.auto.lanes.len();
        self.auto.lanes.retain(|l| l.target.track != id);
        if n != self.auto.lanes.len() {
            self.auto.bump();
        }
    }

    // ---- document ----

    /// Takes the automation from a document's trailer (none: no automation). Overrides of lanes
    /// that survive stay.
    pub fn auto_from_doc(&mut self, doc: &[u8]) {
        let old: Vec<(u32, bool)> = self.auto.lanes.iter().map(|l| (l.id, l.overridden)).collect();
        match Automation::parse_tail(doc) {
            Some((arm, lock, next_id, mut lanes)) => {
                for l in &mut lanes {
                    l.overridden = old.iter().any(|&(id, o)| id == l.id && o);
                }
                self.auto.arm = arm;
                self.auto.lock = lock;
                self.auto.next_id = self.auto.next_id.max(next_id).max(lanes.iter().map(|l| l.id + 1).max().unwrap_or(1));
                self.auto.lanes = lanes;
            }
            None => {
                self.auto.lanes.clear();
                self.auto.arm = false;
                self.auto.lock = true;
            }
        }
        self.auto.tempo = None;
        self.auto.bump();
    }
}

// ---- per-track automation modes ----
// Write/Touch/Latch/Touch-latch/Trim follow SoundCraft (MIT OR Apache-2.0),
// crates/ui-egui/src/app/playback.rs write_automation and crates/scraft-format/src/automation.rs.

/// Track ids that carry a mode (tracks, returns, master).
pub const MODE_IDS: usize = 32;
/// Reads lanes; a touch overrides them (and records while armed and recording).
pub const AM_READ: u8 = 0;
/// Lanes of the track do not play.
pub const AM_OFF: u8 = 1;
/// Writes while a control is touched, then reads again.
pub const AM_TOUCH: u8 = 2;
/// Writes from the first touch until the transport stops.
pub const AM_LATCH: u8 = 3;
/// Touch for every control, latch for the volume fader.
pub const AM_TOUCH_LATCH: u8 = 4;
/// Writes every lane of the track while playing.
pub const AM_WRITE: u8 = 5;
/// A touch offsets the lane's existing values by the change the control made.
pub const AM_TRIM: u8 = 6;

#[derive(Clone, Debug)]
pub struct AutoModes {
    pub mode: [u8; MODE_IDS],
    latched: Vec<u32>,
    writing: Vec<u32>,
    trim: Vec<(u32, f32, Vec<Point>)>,
    pass_open: bool,
    was_playing: bool,
}

impl Default for AutoModes {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoModes {
    pub fn new() -> Self {
        Self { mode: [AM_READ; MODE_IDS], latched: Vec::with_capacity(16), writing: Vec::with_capacity(64), trim: Vec::new(), pass_open: false, was_playing: false }
    }

    fn any_write(&self) -> bool {
        self.mode.iter().any(|&m| m >= AM_TOUCH)
    }
}

/// Bytes the automation trailer takes at the end of a document (0 when it has none).
pub fn tail_size(doc: &[u8]) -> usize {
    let n = doc.len();
    if n < 8 || &doc[n - 4..] != TAIL_MAGIC {
        return 0;
    }
    let len = u32::from_le_bytes([doc[n - 8], doc[n - 7], doc[n - 6], doc[n - 5]]) as usize;
    len.saturating_add(8).min(n)
}

impl Session {
    pub fn auto_mode(&self, track: usize) -> u8 {
        self.amodes.mode.get(track).copied().unwrap_or(AM_READ)
    }

    /// Sets a track's automation mode (`AM_*`).
    pub fn set_auto_mode(&mut self, track: usize, mode: u8) -> bool {
        if track >= MODE_IDS || mode > AM_TRIM {
            return false;
        }
        self.amodes.mode[track] = mode;
        let ids: Vec<u32> = self.auto.lanes.iter().filter(|l| l.target.track as usize == track).map(|l| l.id).collect();
        self.amodes.latched.retain(|x| !ids.contains(x));
        self.amodes.trim.retain(|x| !ids.contains(&x.0));
        for l in self.auto.lanes.iter_mut().filter(|l| l.target.track as usize == track) {
            l.last = f32::NAN;
            if mode >= AM_TOUCH {
                l.overridden = false;
            }
        }
        self.auto.bump();
        true
    }

    fn amode_of(&self, t: Target) -> u8 {
        self.auto_mode(t.track as usize)
    }

    fn amode_any_write(&self) -> bool {
        self.amodes.any_write()
    }

    /// A control of `t` moved on a track in a writing mode. False leaves it to the read model.
    fn amode_touched(&mut self, t: Target, real: Option<f32>) -> bool {
        let m = self.amode_of(t);
        if m < AM_TOUCH {
            return false;
        }
        if !self.playing {
            return true;
        }
        let Some(id) = self.auto_lane(t, true) else { return true };
        let Some(i) = self.auto.by_id(id) else { return true };
        let now = real.filter(|v| v.is_finite()).or_else(|| self.auto_read(t, None));
        let beat = self.current_tick() / PPQN;
        let hold = (TOUCH_HOLD_S * self.sample_rate()) as u32;
        let writing = self.amodes.writing.contains(&id);
        let l = &mut self.auto.lanes[i];
        if l.touch == 0 && !writing {
            l.rec_beat = f64::NAN;
            l.rec_n = 0;
        }
        l.touch = hold.max(1);
        l.overridden = false;
        if let Some(v) = real.filter(|v| v.is_finite()) {
            l.touch_val = v;
        }
        if (m == AM_LATCH || m == AM_TOUCH_LATCH) && !self.amodes.latched.contains(&id) {
            self.amodes.latched.push(id);
        }
        if m == AM_TRIM {
            let k = match self.amodes.trim.iter().position(|x| x.0 == id) {
                Some(k) => k,
                None => {
                    self.amodes.trim.push((id, 0.0, l.points.clone()));
                    self.amodes.trim.len() - 1
                }
            };
            if let Some(r) = now {
                let v = l.to_norm(r);
                let base = value_at(&self.amodes.trim[k].2, beat).unwrap_or(v);
                self.amodes.trim[k].1 = v - base;
            }
        }
        true
    }

    /// Lanes the mode pass handles this sample (the read loop leaves them alone).
    #[inline]
    fn amode_skips(&self, i: usize) -> bool {
        let l = &self.auto.lanes[i];
        self.amode_of(l.target) == AM_OFF || self.amodes.writing.contains(&l.id)
    }

    /// One sample of the writing modes.
    fn amodes_tick(&mut self, beat: f64) {
        if !self.playing {
            if self.amodes.was_playing {
                self.amodes.latched.clear();
                self.amodes.trim.clear();
                self.amodes.writing.clear();
                self.amodes.pass_open = false;
                for l in &mut self.auto.lanes {
                    l.rec_beat = f64::NAN;
                }
            }
            self.amodes.was_playing = false;
            return;
        }
        self.amodes.was_playing = true;
        self.amodes.writing.clear();
        if !self.amodes.any_write() {
            return;
        }
        let mut changed = false;
        for i in 0..self.auto.lanes.len() {
            let (t, touch, id) = (self.auto.lanes[i].target, self.auto.lanes[i].touch, self.auto.lanes[i].id);
            let m = self.amode_of(t);
            if m < AM_TOUCH {
                continue;
            }
            if touch > 0 {
                self.auto.lanes[i].touch = touch - 1;
            }
            let latched = self.amodes.latched.contains(&id);
            let vol = t.dev == DEV_MIXER && t.param == 0;
            let active = match m {
                AM_WRITE => true,
                AM_TOUCH | AM_TRIM => touch > 0,
                AM_LATCH => touch > 0 || latched,
                AM_TOUCH_LATCH => touch > 0 || (latched && vol),
                _ => false,
            };
            if !active {
                continue;
            }
            if !self.amodes.pass_open {
                self.amodes.pass_open = true;
                self.checkpoint(0, 0);
            }
            let real = if m == AM_TRIM {
                let Some(k) = self.amodes.trim.iter().position(|x| x.0 == id) else { continue };
                let l = &self.auto.lanes[i];
                let d = self.amodes.trim[k].1;
                let Some(base) = value_at(&self.amodes.trim[k].2, beat) else { continue };
                let real = l.to_real(l.snap((base + d).clamp(0.0, 1.0)));
                self.auto_write(t, real);
                real
            } else {
                let fb = Some(self.auto.lanes[i].touch_val).filter(|v| v.is_finite());
                match self.auto_read(t, fb) {
                    Some(r) => r,
                    None => continue,
                }
            };
            self.auto_rec_point(i, beat, real);
            if touch == 1 && (m == AM_TOUCH || m == AM_TRIM || (m == AM_TOUCH_LATCH && !vol)) {
                self.auto.lanes[i].rec_beat = f64::NAN;
                self.amodes.trim.retain(|x| x.0 != id);
            }
            self.auto.lanes[i].last = f32::NAN;
            self.amodes.writing.push(id);
            changed = true;
        }
        if changed {
            self.auto.bump();
        }
    }
}

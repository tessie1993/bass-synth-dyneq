//! Groove pool, song key and scale, the per-clip groove applied at playback, and the document
//! section holding them (with clip keys, clip grooves and note velocity deviations).

use super::audio2midi::A2m;
use super::clips::{MidiClip, Note};
use super::miditools::{Key, MtState};
use super::midifx::SCALES;
use super::{Session, PPQN};

pub const MAX_GROOVES: usize = 32;
pub const MAX_SLOTS: usize = 256;
/// Base grids in quarter notes: 1/4, 1/8, 1/8T, 1/16, 1/16T, 1/32.
pub const BASES: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

pub const SCALE_NAMES: [&str; 16] = [
    "MAJOR",
    "MINOR",
    "DORIAN",
    "PHRYGIAN",
    "LYDIAN",
    "MIXOLYDIAN",
    "LOCRIAN",
    "HARMONIC MINOR",
    "MELODIC MINOR",
    "MAJOR PENTATONIC",
    "MINOR PENTATONIC",
    "BLUES",
    "WHOLE TONE",
    "CHROMATIC",
    "DIMINISHED",
    "PHRYGIAN DOMINANT",
];

pub fn base_ticks(base: u8) -> f64 {
    BASES[(base as usize).min(BASES.len() - 1)] * PPQN
}

#[derive(Clone, Debug, PartialEq)]
pub struct Groove {
    pub name: String,
    pub base: u8,
    pub quantize: f32,
    pub timing: f32,
    pub random: f32,
    pub velocity: f32,
    /// Per base-grid slot: timing offset in ticks and velocity accent -1..1.
    pub offs: Vec<f32>,
    pub accents: Vec<f32>,
}

impl Groove {
    pub fn new(name: &str, base: u8, offs: &[f32], accents: &[f32]) -> Self {
        let n = offs.len().clamp(1, MAX_SLOTS);
        let mut o: Vec<f32> = offs.iter().take(n).copied().collect();
        o.resize(n, 0.0);
        let mut a: Vec<f32> = accents.iter().take(n).map(|v| v.clamp(-1.0, 1.0)).collect();
        a.resize(n, 0.0);
        Self { name: super::clips::clip_name(name), base: base.min(5), quantize: 0.0, timing: 1.0, random: 0.0, velocity: 0.0, offs: o, accents: a }
    }

    pub fn slots(&self) -> usize {
        self.offs.len()
    }

    pub fn pattern_len(&self) -> f64 {
        base_ticks(self.base) * self.slots() as f64
    }

    /// Largest start shift the groove can make (scan window of the scheduler).
    pub fn reach(&self, amount: f32) -> f64 {
        let b = base_ticks(self.base);
        let off = self.offs.iter().fold(0.0f32, |m, v| m.max(v.abs())) as f64;
        b * 0.5 * self.quantize as f64 + off * (self.timing * amount) as f64 + b * 0.25 * (self.random * amount) as f64 + 1.0
    }

    /// Start shift in ticks and velocity factor for a note starting at `t`; `r` is -1..1.
    #[inline]
    pub fn apply(&self, t: f64, amount: f32, r: f32) -> (f64, f32) {
        let b = base_ticks(self.base);
        let k = (t / b).round();
        let tq = t + (k * b - t) * self.quantize as f64;
        let n = self.offs.len().max(1);
        let slot = (k as i64).rem_euclid(n as i64) as usize;
        let off = self.offs.get(slot).copied().unwrap_or(0.0) as f64 * (self.timing * amount) as f64;
        let rnd = r as f64 * (self.random * amount) as f64 * b * 0.25;
        let acc = self.accents.get(slot).copied().unwrap_or(0.0);
        let vf = (1.0 + self.velocity * amount * acc).max(0.0);
        (tq + off + rnd - t, vf)
    }

    /// Field by id: 0 base, 1 quantize, 2 timing, 3 random, 4 velocity, 5 slots, 7 pattern length.
    pub fn field(&self, f: u32) -> f32 {
        match f {
            0 => self.base as f32,
            1 => self.quantize,
            2 => self.timing,
            3 => self.random,
            4 => self.velocity,
            5 => self.slots() as f32,
            7 => self.pattern_len() as f32,
            _ => f32::NAN,
        }
    }

    pub fn set_field(&mut self, f: u32, v: f32) -> bool {
        if !v.is_finite() {
            return false;
        }
        match f {
            0 => self.base = v.round().clamp(0.0, 5.0) as u8,
            1 => self.quantize = v.clamp(0.0, 1.0),
            2 => self.timing = v.clamp(0.0, 1.0),
            3 => self.random = v.clamp(0.0, 1.0),
            4 => self.velocity = v.clamp(-1.0, 1.0),
            _ => return false,
        }
        true
    }
}

/// Fixed random value -1..1 of a note on one pass (`pass` = the pass's time offset).
#[inline]
pub fn note_rand(id: u32, pass: f64) -> f32 {
    let mut h = id.wrapping_mul(0x9E37_79B1) ^ (pass.to_bits() as u32) ^ ((pass.to_bits() >> 32) as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / 8_388_608.0 - 1.0
}

/// Grooves made in code: swings, shuffles, MPC-style swings with accents, triplet feels, push / lazy.
pub fn factory() -> Vec<Groove> {
    let mut v = Vec::new();
    const AMTS: [f32; 5] = [54.0, 58.0, 62.0, 66.0, 71.0];
    for &p in &AMTS {
        v.push(Groove::new(&format!("SWING 8 {}", p as i32), 1, &[0.0, (PPQN as f32) * (p - 50.0) / 100.0], &[0.0, 0.0]));
    }
    for &p in &AMTS {
        v.push(Groove::new(&format!("SWING 16 {}", p as i32), 3, &[0.0, (PPQN as f32 * 0.5) * (p - 50.0) / 100.0], &[0.0, 0.0]));
    }
    let tri = 200.0 / 3.0;
    v.push(Groove::new("SHUFFLE 8", 1, &[0.0, PPQN as f32 * (tri - 50.0) / 100.0], &[0.1, -0.1]));
    v.push(Groove::new("SHUFFLE 16", 3, &[0.0, PPQN as f32 * 0.5 * (tri - 50.0) / 100.0], &[0.1, -0.1]));
    const MPC: [f32; 7] = [50.0, 54.0, 58.0, 62.0, 66.0, 71.0, 75.0];
    for &p in &MPC {
        let mut g = Groove::new(&format!("MPC 8 {}", p as i32), 1, &[0.0, PPQN as f32 * (p - 50.0) / 100.0], &[0.15, -0.2]);
        g.velocity = 0.5;
        v.push(g);
    }
    for &p in &MPC {
        let mut g = Groove::new(&format!("MPC 16 {}", p as i32), 3, &[0.0, PPQN as f32 * 0.5 * (p - 50.0) / 100.0], &[0.15, -0.2]);
        g.velocity = 0.5;
        v.push(g);
    }
    let mut t8 = Groove::new("TRIPLET 8", 2, &[0.0, 0.0, 0.0], &[0.15, -0.1, -0.05]);
    t8.quantize = 1.0;
    v.push(t8);
    let mut t16 = Groove::new("TRIPLET 16", 4, &[0.0, 0.0, 0.0], &[0.15, -0.1, -0.05]);
    t16.quantize = 1.0;
    v.push(t16);
    let mut push = Groove::new("PUSH 16", 3, &[0.0, -20.0, -5.0, -30.0], &[0.15, -0.1, 0.05, -0.1]);
    push.velocity = 0.4;
    v.push(push);
    let mut lazy = Groove::new("LAZY 16", 3, &[0.0, 25.0, 10.0, 35.0], &[0.1, -0.1, 0.0, -0.15]);
    lazy.velocity = 0.4;
    v.push(lazy);
    v
}

/// Groove from note starts and velocities: per base slot over up to 4 bars, the mean offset from
/// the grid and the velocity relative to the mean.
pub fn extract(notes: &[Note], base: u8, bar: f64, name: &str) -> Groove {
    let b = base_ticks(base);
    let end = notes.iter().fold(0.0f64, |m, n| m.max(n.start + 1.0));
    let bars = (end / bar).ceil().clamp(1.0, 4.0);
    let slots = ((bars * bar / b).round() as usize).clamp(1, MAX_SLOTS);
    let mut off = vec![0.0f64; slots];
    let mut vel = vec![0.0f64; slots];
    let mut cnt = vec![0usize; slots];
    let (mut vsum, mut vn) = (0.0f64, 0usize);
    for n in notes {
        let k = (n.start / b).round();
        if k < 0.0 || k as usize >= slots {
            continue;
        }
        let s = k as usize;
        off[s] += n.start - k * b;
        vel[s] += n.vel as f64;
        cnt[s] += 1;
        vsum += n.vel as f64;
        vn += 1;
    }
    let mean = if vn > 0 { vsum / vn as f64 } else { 0.8 };
    let offs: Vec<f32> = (0..slots).map(|s| if cnt[s] > 0 { (off[s] / cnt[s] as f64) as f32 } else { 0.0 }).collect();
    let accents: Vec<f32> = (0..slots).map(|s| if cnt[s] > 0 { ((vel[s] / cnt[s] as f64 - mean) / mean.max(0.1)).clamp(-1.0, 1.0) as f32 } else { 0.0 }).collect();
    let mut g = Groove::new(name, base, &offs, &accents);
    g.velocity = if vn > 0 { 1.0 } else { 0.0 };
    g
}

/// Song-level state of the MIDI tools, grooves, key and audio to MIDI.
pub struct E4 {
    pub grooves: Vec<Groove>,
    pub amount: f32,
    pub scale_on: bool,
    pub root: u8,
    pub scale: u8,
    pub tools: MtState,
    pub a2m: A2m,
}

impl Default for E4 {
    fn default() -> Self {
        Self::new()
    }
}

impl E4 {
    pub fn new() -> Self {
        Self { grooves: Vec::new(), amount: 1.0, scale_on: false, root: 0, scale: 0, tools: MtState::new(), a2m: A2m::default() }
    }

    pub fn song_key(&self) -> Key {
        Key::new(self.root as i32, self.scale as usize)
    }

    fn load(&mut self, d: Option<E4Doc>) {
        let d = d.unwrap_or_default();
        self.grooves = d.grooves;
        self.amount = d.amount;
        self.scale_on = d.scale_on;
        self.root = d.root;
        self.scale = d.scale;
        match d.tools {
            Some(t) => {
                self.tools.reset();
                for (ti, vals) in t.vals.iter().enumerate() {
                    for (pi, &v) in vals.iter().enumerate() {
                        self.tools.set(ti, pi, v);
                    }
                }
                for (ti, c) in t.curves.iter().enumerate() {
                    self.tools.set_curve(ti, c);
                }
                self.tools.steps = t.steps;
            }
            None => self.tools.reset(),
        }
    }
}

/// MIDI tool settings of a document.
#[derive(Clone, Debug, Default)]
pub struct ToolsDoc {
    pub vals: Vec<Vec<f32>>,
    pub curves: Vec<Vec<f32>>,
    pub steps: Vec<(i32, i32)>,
}

/// Song part of the document section.
#[derive(Clone, Debug)]
pub struct E4Doc {
    pub grooves: Vec<Groove>,
    pub amount: f32,
    pub scale_on: bool,
    pub root: u8,
    pub scale: u8,
    pub tools: Option<ToolsDoc>,
}

impl Default for E4Doc {
    fn default() -> Self {
        Self { grooves: Vec::new(), amount: 1.0, scale_on: false, root: 0, scale: 0, tools: None }
    }
}

const TAG: &[u8; 4] = b"E4G1";

struct Wr(Vec<u8>);

impl Wr {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn count(&mut self, max: usize) -> Option<usize> {
        let n = self.u32()? as usize;
        (n <= max).then_some(n)
    }
    fn str(&mut self) -> Option<String> {
        let n = self.count(4096)?;
        Some(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
}

fn fin(v: f32, lo: f32, hi: f32, d: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        d
    }
}

/// Appends the section: song key, grooves, then per clip its groove, own key and note deviations.
pub fn write_section(out: &mut Vec<u8>, s: &Session) {
    let e = &s.e4;
    let mut w = Wr(Vec::with_capacity(256));
    w.f32(e.amount);
    w.u8(e.scale_on as u8);
    w.u8(e.root);
    w.u8(e.scale);
    w.u32(e.grooves.len() as u32);
    for g in &e.grooves {
        w.str(&g.name);
        w.u8(g.base);
        w.f32(g.quantize);
        w.f32(g.timing);
        w.f32(g.random);
        w.f32(g.velocity);
        w.u32(g.slots() as u32);
        for (o, a) in g.offs.iter().zip(&g.accents) {
            w.f32(*o);
            w.f32(*a);
        }
    }
    let clips: Vec<(usize, &MidiClip)> = s
        .midi_clips
        .iter()
        .enumerate()
        .filter_map(|(i, c)| c.as_ref().map(|c| (i, c)))
        .filter(|(_, c)| c.groove >= 0 || c.key_root >= 0 || c.notes.iter().any(|n| n.dev != 0.0))
        .collect();
    w.u32(clips.len() as u32);
    for (i, c) in clips {
        w.u32(i as u32);
        w.i32(c.groove);
        w.i32(c.key_root as i32);
        w.u8(c.key_scale);
        let any = c.notes.iter().any(|n| n.dev != 0.0);
        w.u32(if any { c.notes.len() as u32 } else { 0 });
        if any {
            for n in &c.notes {
                w.f32(n.dev);
            }
        }
    }
    let t = &e.tools;
    w.u32(t.vals.len() as u32);
    for (vals, curve) in t.vals.iter().zip(&t.curves) {
        w.u32(vals.len() as u32);
        for &v in vals {
            w.f32(v);
        }
        w.u32(curve.len() as u32);
        for &v in curve {
            w.f32(v);
        }
    }
    w.u32(t.steps.len() as u32);
    for &(d, k) in &t.steps {
        w.i32(d);
        w.i32(k);
    }
    out.extend_from_slice(TAG);
    out.extend_from_slice(&(w.0.len() as u32).to_le_bytes());
    out.extend_from_slice(&w.0);
}

/// Finds the section from `from` on; clip parts go straight into `midi`.
pub fn read_section(b: &[u8], from: usize, midi: &mut [Option<MidiClip>]) -> Option<E4Doc> {
    let at = b.get(from..)?.windows(4).position(|x| x == TAG)? + from;
    let mut r = Rd { b, i: at + 4 };
    let len = r.u32()? as usize;
    let end = r.i.checked_add(len)?;
    if end > b.len() {
        return None;
    }
    let mut r = Rd { b: &b[..end], i: r.i };
    let amount = fin(r.f32()?, 0.0, 1.3, 1.0);
    let scale_on = r.u8()? != 0;
    let root = r.u8()?.min(11);
    let scale = r.u8()?.min(SCALES.len() as u8 - 1);
    let ng = r.count(MAX_GROOVES)?;
    let mut grooves = Vec::with_capacity(ng);
    for _ in 0..ng {
        let name = r.str()?;
        let base = r.u8()?.min(5);
        let (q, t, rn, v) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?);
        let ns = r.count(MAX_SLOTS)?;
        let mut offs = Vec::with_capacity(ns);
        let mut acc = Vec::with_capacity(ns);
        for _ in 0..ns {
            offs.push(fin(r.f32()?, -(PPQN as f32) * 4.0, PPQN as f32 * 4.0, 0.0));
            acc.push(fin(r.f32()?, -1.0, 1.0, 0.0));
        }
        let mut g = Groove::new(&name, base, &offs, &acc);
        g.quantize = fin(q, 0.0, 1.0, 0.0);
        g.timing = fin(t, 0.0, 1.0, 1.0);
        g.random = fin(rn, 0.0, 1.0, 0.0);
        g.velocity = fin(v, -1.0, 1.0, 0.0);
        grooves.push(g);
    }
    let nc = r.count(1 << 20)?;
    for _ in 0..nc {
        let i = r.u32()? as usize;
        let groove = r.i32()?;
        let kr = r.i32()?;
        let ks = r.u8()?;
        let nn = r.count(1 << 20)?;
        let mut devs = Vec::with_capacity(nn);
        for _ in 0..nn {
            devs.push(fin(r.f32()?, -1.0, 1.0, 0.0));
        }
        if let Some(Some(c)) = midi.get_mut(i) {
            c.groove = if groove >= 0 && (groove as usize) < ng { groove } else { -1 };
            c.key_root = if (0..12).contains(&kr) { kr as i8 } else { -1 };
            c.key_scale = ks.min(SCALES.len() as u8 - 1);
            if devs.len() == c.notes.len() {
                for (n, d) in c.notes.iter_mut().zip(devs) {
                    n.dev = d;
                }
            }
        }
    }
    let tools = read_tools(&mut r);
    Some(E4Doc { grooves, amount, scale_on, root, scale, tools })
}

fn read_tools(r: &mut Rd) -> Option<ToolsDoc> {
    use super::miditools::{MAX_CURVE, MAX_PARAMS, MAX_STEPS, NUM_TOOLS};
    let nt = r.count(64)?;
    let mut t = ToolsDoc::default();
    for _ in 0..nt {
        let np = r.count(MAX_PARAMS * 4)?;
        let mut vals = Vec::with_capacity(np);
        for _ in 0..np {
            vals.push(r.f32()?);
        }
        let nc = r.count(MAX_CURVE * 4)?;
        let mut curve = Vec::with_capacity(nc);
        for _ in 0..nc {
            curve.push(r.f32()?);
        }
        t.vals.push(vals);
        t.curves.push(curve);
    }
    t.vals.truncate(NUM_TOOLS);
    t.curves.truncate(NUM_TOOLS);
    let ns = r.count(MAX_STEPS * 4)?;
    for _ in 0..ns {
        t.steps.push((r.i32()?.clamp(0, 7), r.i32()?.clamp(-1, 16)));
    }
    t.steps.truncate(MAX_STEPS);
    Some(t)
}

impl Session {
    /// Takes over the song part of a loaded or restored document.
    pub fn e4_loaded(&mut self, d: Option<E4Doc>) {
        self.e4.load(d);
        self.e4.tools.preview = None;
        self.push_song_scale();
    }

    /// Hands the song scale to the MIDI effects.
    pub fn push_song_scale(&mut self) {
        let (on, root, mask) = (self.e4.scale_on, self.e4.root as i32, self.e4.song_key().mask);
        self.midifx_set_song_scale(on, root, mask);
    }

    /// Key of a clip: its own, else the song's when the song scale is on, else chromatic.
    pub fn clip_key(&self, clip: usize) -> Key {
        match self.midi_clips.get(clip) {
            Some(Some(c)) if c.key_root >= 0 => Key::new(c.key_root as i32, c.key_scale as usize),
            _ if self.e4.scale_on => self.e4.song_key(),
            _ => Key::CHROMATIC,
        }
    }

    /// Song scale: 0 on, 1 root, 2 type.
    pub fn scale_set(&mut self, field: u32, v: f32) -> bool {
        if !v.is_finite() {
            return false;
        }
        match field {
            0 => self.e4.scale_on = v >= 0.5,
            1 => self.e4.root = (v.round() as i32).rem_euclid(12) as u8,
            2 => self.e4.scale = v.round().clamp(0.0, SCALES.len() as f32 - 1.0) as u8,
            _ => return false,
        }
        self.push_song_scale();
        true
    }

    /// 0 on, 1 root, 2 type, 3 mask.
    pub fn scale_get(&self, field: u32) -> f32 {
        match field {
            0 => self.e4.scale_on as u8 as f32,
            1 => self.e4.root as f32,
            2 => self.e4.scale as f32,
            3 => self.e4.song_key().mask as f32,
            _ => f32::NAN,
        }
    }

    /// Own key of a clip; root < 0 = follow the song.
    pub fn clip_scale_set(&mut self, clip: usize, root: i32, scale: i32) -> bool {
        let Some(Some(c)) = self.midi_clips.get_mut(clip) else { return false };
        if root < 0 {
            c.key_root = -1;
        } else {
            c.key_root = root.rem_euclid(12) as i8;
            c.key_scale = scale.clamp(0, SCALES.len() as i32 - 1) as u8;
        }
        c.rev = c.rev.wrapping_add(1);
        true
    }

    /// 0 effective root, 1 effective type, 2 effective mask, 3 follows the song, 4 scale on.
    pub fn clip_scale_get(&self, clip: usize, field: u32) -> f32 {
        let Some(Some(c)) = self.midi_clips.get(clip) else { return -1.0 };
        let own = c.key_root >= 0;
        let (root, scale) = if own { (c.key_root as i32, c.key_scale as usize) } else { (self.e4.root as i32, self.e4.scale as usize) };
        match field {
            0 => root as f32,
            1 => scale as f32,
            2 => Key::new(root, scale).mask as f32,
            3 => (!own) as u8 as f32,
            4 => (own || self.e4.scale_on) as u8 as f32,
            _ => -1.0,
        }
    }

    pub fn groove_add(&mut self, g: Groove) -> i32 {
        if self.e4.grooves.len() >= MAX_GROOVES {
            return -1;
        }
        self.e4.grooves.push(g);
        self.e4.grooves.len() as i32 - 1
    }

    pub fn groove_add_factory(&mut self, i: usize) -> i32 {
        match factory().into_iter().nth(i) {
            Some(g) => self.groove_add(g),
            None => -1,
        }
    }

    /// Removes a groove; clips using it lose their groove, later indices move down.
    pub fn groove_remove(&mut self, g: usize) -> bool {
        if g >= self.e4.grooves.len() {
            return false;
        }
        self.e4.grooves.remove(g);
        let gi = g as i32;
        for c in self.midi_clips.iter_mut().flatten() {
            if c.groove == gi {
                c.groove = -1;
            } else if c.groove > gi {
                c.groove -= 1;
            }
        }
        true
    }

    pub fn groove_set(&mut self, g: usize, field: u32, v: f32) -> bool {
        self.e4.grooves.get_mut(g).is_some_and(|x| x.set_field(field, v))
    }

    pub fn groove_get(&self, g: usize, field: u32) -> f32 {
        let Some(x) = self.e4.grooves.get(g) else { return f32::NAN };
        if field == 6 {
            return self.midi_clips.iter().flatten().filter(|c| c.groove == g as i32).count() as f32;
        }
        x.field(field)
    }

    pub fn clip_groove_set(&mut self, clip: usize, g: i32) -> bool {
        if g >= self.e4.grooves.len() as i32 {
            return false;
        }
        let Some(Some(c)) = self.midi_clips.get_mut(clip) else { return false };
        c.groove = g.max(-1);
        true
    }

    pub fn clip_groove_get(&self, clip: usize) -> i32 {
        match self.midi_clips.get(clip) {
            Some(Some(c)) => c.groove,
            _ => -1,
        }
    }

    /// New groove from the notes of a MIDI clip.
    pub fn groove_extract_midi(&mut self, clip: usize, base: u8) -> i32 {
        let Some(Some(c)) = self.midi_clips.get(clip) else { return -1 };
        if c.notes.is_empty() {
            return -1;
        }
        let bar = PPQN * 4.0 * c.sig_num.max(1) as f64 / c.sig_den.max(1) as f64;
        let name = if c.name.is_empty() { "EXTRACTED".to_string() } else { c.name.clone() };
        let notes: Vec<Note> = c.notes.iter().filter(|n| !n.mute).copied().collect();
        let g = extract(&notes, base, bar, &name);
        self.groove_add(g)
    }

    /// New groove from the onsets of an audio clip's region, timed by its warp markers when
    /// warped, else at the session tempo.
    pub fn groove_extract_audio(&mut self, clip: usize, base: u8) -> i32 {
        let Some(Some(c)) = self.audio_clips.get(clip) else { return -1 };
        let Some(s) = self.pool.get(c.sample) else { return -1 };
        let f0 = (c.start.max(0.0) as usize).min(s.frames());
        let f1 = if c.length > 0.0 { f0 + c.length as usize } else { s.frames() };
        let bpm = if self.bpm > 0.0 { self.bpm } else { 120.0 };
        let markers = if c.warp && c.markers.len() >= 2 { c.markers.clone() } else { Vec::new() };
        let map = super::audio2midi::TimeMap { f0, rate: s.rate.max(1.0), bpm, markers };
        let on = super::audio2midi::onsets(s, f0, f1.min(s.frames()));
        if on.is_empty() {
            return -1;
        }
        let top = on.iter().fold(1e-9f32, |m, o| m.max(o.1));
        let notes: Vec<Note> = on.iter().map(|&(fr, lvl)| Note::new(map.ticks(fr).max(0.0), 1.0, 60, (lvl / top).clamp(0.01, 1.0))).collect();
        let name = self.pool.name(c.sample).to_string();
        let g = extract(&notes, base, PPQN * 4.0, if name.is_empty() { "AUDIO GROOVE" } else { &name });
        self.groove_add(g)
    }

    /// Writes the clip's groove into its notes and removes it; returns the notes changed.
    pub fn groove_commit(&mut self, clip: usize) -> i32 {
        let amount = self.e4.amount;
        let Some(Some(c)) = self.midi_clips.get(clip) else { return -1 };
        let Some(g) = (c.groove >= 0).then(|| self.e4.grooves.get(c.groove as usize)).flatten().cloned() else { return 0 };
        let Some(c) = self.mclip(clip) else { return -1 };
        let mut k = 0;
        for n in c.notes.iter_mut() {
            let (sh, vf) = g.apply(n.start, amount, note_rand(n.id, 0.0));
            let s = (n.start + sh).max(0.0);
            let v = (n.vel * vf).clamp(0.01, 1.0);
            if s != n.start || v != n.vel {
                k += 1;
            }
            n.start = s;
            n.vel = v;
        }
        c.groove = -1;
        c.sort_notes();
        c.rev = c.rev.wrapping_add(1);
        k
    }

    pub fn groove_amount_set(&mut self, v: f32) {
        if v.is_finite() {
            self.e4.amount = v.clamp(0.0, 1.3);
        }
    }

    /// Velocity deviation of notes by id (all when empty); returns the count set.
    pub fn midi_dev_set(&mut self, clip: usize, ids: &[u32], v: f32) -> usize {
        if !v.is_finite() {
            return 0;
        }
        let Some(c) = self.mclip(clip) else { return 0 };
        let mut k = 0;
        for n in c.notes.iter_mut().filter(|n| ids.is_empty() || ids.contains(&n.id)) {
            n.dev = v.clamp(-1.0, 1.0);
            k += 1;
        }
        c.rev = c.rev.wrapping_add(1);
        k
    }
}

//! Note-list generators, randomisers and transforms for the clip editor.
//! Pure functions: same input, parameters and seed always give the same notes.
//! Time is in clip ticks (1/32 notes); velocity is 0..=15 as in `ClipNote`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MtNote {
    pub start: i32,
    pub len: i32,
    pub pitch: i32,
    pub vel: i32,
    pub sel: bool,
}

impl MtNote {
    pub fn new(start: i32, len: i32, pitch: i32, vel: i32) -> Self {
        Self {
            start,
            len,
            pitch,
            vel,
            sel: false,
        }
    }
    fn end(&self) -> i32 {
        self.start + self.len
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MtCtx {
    /// Clip length in ticks.
    pub clip_len: i32,
    /// Key root pitch class 0..=11.
    pub root: i32,
    pub scale: usize,
    pub seed: u32,
    pub max_notes: usize,
}

pub const MAX_START: i32 = 511;
pub const MAX_LEN: i32 = 64;

pub const SCALE_NAMES: [&str; 13] = [
    "Major",
    "Minor",
    "Dorian",
    "Phrygian",
    "Lydian",
    "Mixolydian",
    "Locrian",
    "Harmonic Minor",
    "Melodic Minor",
    "Major Pent",
    "Minor Pent",
    "Blues",
    "Chromatic",
];
const SCALES: [&[i32]; 13] = [
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 3, 5, 7, 9, 10],
    &[0, 1, 3, 5, 7, 8, 10],
    &[0, 2, 4, 6, 7, 9, 11],
    &[0, 2, 4, 5, 7, 9, 10],
    &[0, 1, 3, 5, 6, 8, 10],
    &[0, 2, 3, 5, 7, 8, 11],
    &[0, 2, 3, 5, 7, 9, 11],
    &[0, 2, 4, 7, 9],
    &[0, 3, 5, 7, 10],
    &[0, 3, 5, 6, 7, 10],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
];

pub const TOOL_FOLD: u32 = 0;
pub const TOOL_CHORDS: u32 = 1;
pub const TOOL_PROGRESSION: u32 = 2;
pub const TOOL_EUCLID: u32 = 3;
pub const TOOL_PROB_BASS: u32 = 4;
pub const TOOL_ROLLING: u32 = 5;
pub const TOOL_WALKER: u32 = 6;
pub const TOOL_ARPEGGIATE: u32 = 7;
pub const TOOL_RAND_PITCH: u32 = 8;
pub const TOOL_RAND_VEL: u32 = 9;
pub const TOOL_HUMANISE: u32 = 10;
pub const TOOL_RAND_LEN: u32 = 11;
pub const TOOL_DENSITY: u32 = 12;
pub const TOOL_TRANSPOSE: u32 = 13;
pub const TOOL_INVERT: u32 = 14;
pub const TOOL_REVERSE: u32 = 15;
pub const TOOL_TIME: u32 = 16;
pub const TOOL_QUANTISE: u32 = 17;
pub const TOOL_LEGATO: u32 = 18;
pub const NUM_TOOLS: u32 = 19;

pub struct MtRng(u64);

impl MtRng {
    pub fn new(seed: u32, salt: u32) -> Self {
        Self((seed as u64) << 32 | salt as u64)
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    /// Uniform integer in lo..=hi.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        if hi <= lo {
            return lo;
        }
        lo + (self.next_u32() % (hi - lo + 1) as u32) as i32
    }
}

fn scale_of(ctx: &MtCtx) -> &'static [i32] {
    SCALES[ctx.scale.min(SCALES.len() - 1)]
}

pub fn in_scale(ctx: &MtCtx, pitch: i32) -> bool {
    let pc = (pitch - ctx.root).rem_euclid(12);
    scale_of(ctx).contains(&pc)
}

/// Nearest in-scale pitch; ties resolve downward.
pub fn fold_pitch(ctx: &MtCtx, pitch: i32) -> i32 {
    for d in 0..12 {
        if pitch - d >= 0 && in_scale(ctx, pitch - d) {
            return pitch - d;
        }
        if pitch + d <= 127 && in_scale(ctx, pitch + d) {
            return pitch + d;
        }
    }
    pitch.clamp(0, 127)
}

/// Number of scales in `SCALE_NAMES`; the last one is chromatic.
pub const SCALE_COUNT: usize = SCALES.len();

/// Pitch classes of `scale` as bits 0..=11 above the root.
pub fn scale_mask(scale: usize) -> u16 {
    SCALES[scale.min(SCALE_COUNT - 1)].iter().fold(0, |m, &s| m | 1 << s)
}

/// Nearest pitch of `scale` in key `root` (0..=11); ties resolve downward.
pub fn conform(pitch: i32, root: i32, scale: usize) -> i32 {
    let ctx = MtCtx {
        clip_len: 1,
        root: root.rem_euclid(12),
        scale,
        seed: 0,
        max_notes: 0,
    };
    fold_pitch(&ctx, pitch)
}

/// Scale degree index (may be negative) of an in-scale pitch, counted from the key root at MIDI 0.
fn degree_of(ctx: &MtCtx, pitch: i32) -> i32 {
    let s = scale_of(ctx);
    let p = fold_pitch(ctx, pitch);
    let rel = p - ctx.root;
    let oct = rel.div_euclid(12);
    let pc = rel.rem_euclid(12);
    let idx = s.iter().position(|&x| x == pc).unwrap_or(0) as i32;
    oct * s.len() as i32 + idx
}

fn pitch_of_degree(ctx: &MtCtx, deg: i32) -> i32 {
    let s = scale_of(ctx);
    let n = s.len() as i32;
    ctx.root + deg.div_euclid(n) * 12 + s[deg.rem_euclid(n) as usize]
}

/// Octave-wraps into 0..=127, which keeps scale membership.
fn wrap_pitch(mut p: i32) -> i32 {
    while p > 127 {
        p -= 12;
    }
    while p < 0 {
        p += 12;
    }
    p
}

fn sanitize(ctx: &MtCtx, notes: &mut Vec<MtNote>) {
    let limit = ctx.clip_len.clamp(1, MAX_START + 1);
    notes.retain(|n| n.start >= 0 && n.start < limit && n.len > 0);
    for n in notes.iter_mut() {
        n.pitch = n.pitch.clamp(0, 127);
        n.vel = n.vel.clamp(0, 15);
        n.len = n.len.clamp(1, MAX_LEN).min(MAX_START + 1 - n.start);
    }
    notes.sort_by(|a, b| a.start.cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    notes.dedup_by(|a, b| a.start == b.start && a.pitch == b.pitch);
    if notes.len() > ctx.max_notes {
        notes.truncate(ctx.max_notes);
    }
}

/// Notes the tool reads: the selected ones, or all when nothing is selected.
fn has_sel(notes: &[MtNote]) -> bool {
    notes.iter().any(|n| n.sel)
}

/// Time span a generator fills: the selection's span, or the whole clip.
fn target_span(ctx: &MtCtx, notes: &[MtNote]) -> (i32, i32) {
    if has_sel(notes) {
        let s = notes.iter().filter(|n| n.sel).map(|n| n.start).min().unwrap_or(0);
        let e = notes
            .iter()
            .filter(|n| n.sel)
            .map(|n| n.end())
            .max()
            .unwrap_or(ctx.clip_len);
        (s.max(0), e.min(ctx.clip_len).max(s + 1))
    } else {
        (0, ctx.clip_len.max(1))
    }
}

/// Splits into (kept untouched, targets).
fn split(notes: &[MtNote]) -> (Vec<MtNote>, Vec<MtNote>) {
    if has_sel(notes) {
        (
            notes.iter().copied().filter(|n| !n.sel).collect(),
            notes.iter().copied().filter(|n| n.sel).collect(),
        )
    } else {
        (Vec::new(), notes.to_vec())
    }
}

fn merge(ctx: &MtCtx, mut keep: Vec<MtNote>, mut out: Vec<MtNote>) -> Vec<MtNote> {
    for n in keep.iter_mut() {
        n.sel = false;
    }
    for n in out.iter_mut() {
        n.sel = true;
    }
    let room = ctx.max_notes.saturating_sub(keep.len());
    sanitize(ctx, &mut out);
    out.truncate(room);
    keep.extend(out);
    sanitize(ctx, &mut keep);
    keep
}

fn p(params: &[f32], i: usize, def: f32) -> f32 {
    params.get(i).copied().filter(|v| v.is_finite()).unwrap_or(def)
}
fn pi(params: &[f32], i: usize, def: i32) -> i32 {
    p(params, i, def as f32).round() as i32
}

/// Chord tones (as pitches) on the in-scale root `root_pitch`.
/// kind 0 triad, 1 seventh, 2 ninth; inversion 0..=3; spread 0 close, 1 open.
pub fn chord_pitches(ctx: &MtCtx, root_pitch: i32, kind: i32, inversion: i32, spread: i32) -> Vec<i32> {
    let count = match kind {
        0 => 3,
        1 => 4,
        _ => 5,
    };
    let mut tones: Vec<i32> = if ctx.scale == SCALES.len() - 1 {
        [0, 4, 7, 11, 14][..count].iter().map(|i| root_pitch + i).collect()
    } else {
        let d = degree_of(ctx, root_pitch);
        (0..count as i32).map(|k| pitch_of_degree(ctx, d + 2 * k)).collect()
    };
    for _ in 0..inversion.clamp(0, count as i32 - 1) {
        let lo = tones.remove(0);
        tones.push(lo + 12);
    }
    if spread > 0 && tones.len() >= 3 {
        tones[1] += 12;
        tones.sort();
    }
    for t in tones.iter_mut() {
        *t = wrap_pitch(*t);
    }
    tones.sort();
    tones.dedup();
    tones
}

fn emit_chord(out: &mut Vec<MtNote>, tones: &[i32], start: i32, len: i32, vel: i32, strum: i32, span_end: i32) {
    for (i, &t) in tones.iter().enumerate() {
        let s = start + strum * i as i32;
        if s >= span_end {
            break;
        }
        let l = (len - strum * i as i32).max(1).min(span_end - s);
        out.push(MtNote::new(s, l, t, vel));
    }
}

const PROGRESSIONS: [[i32; 4]; 8] = [
    [0, 5, 3, 4],
    [0, 4, 5, 3],
    [5, 3, 0, 4],
    [0, 3, 4, 3],
    [1, 4, 0, 0],
    [0, 6, 5, 4],
    [0, 3, 0, 4],
    [5, 4, 3, 4],
];

fn steps_in(span: (i32, i32), step: i32) -> impl Iterator<Item = i32> {
    let step = step.max(1);
    let first = (span.0 + step - 1) / step * step;
    (0..).map(move |k| first + k * step).take_while(move |&t| t < span.1)
}

fn base_pitch(ctx: &MtCtx, octave: i32) -> i32 {
    (ctx.root + 12 * (octave + 1)).clamp(0, 127)
}

/// Lowest pitch sounding at tick `t` among `guide`, if any.
fn guide_at(guide: &[MtNote], t: i32) -> Option<i32> {
    guide
        .iter()
        .filter(|n| n.start <= t && t < n.end())
        .map(|n| n.pitch)
        .min()
}

/// Runs tool `tool` over `notes`. `params` meaning per tool is listed on each arm.
pub fn run(tool: u32, ctx: &MtCtx, params: &[f32], notes: &[MtNote]) -> Vec<MtNote> {
    let mut rng = MtRng::new(ctx.seed, tool);
    let span = target_span(ctx, notes);
    let (keep, mut tgt) = split(notes);
    match tool {
        // no params
        TOOL_FOLD => {
            for n in tgt.iter_mut() {
                n.pitch = fold_pitch(ctx, n.pitch);
            }
            merge(ctx, keep, tgt)
        }
        // 0 kind, 1 inversion, 2 spread, 3 strum ticks, 4 keep root note (1)
        TOOL_CHORDS => {
            let (kind, inv, spread, strum) = (
                pi(params, 0, 0),
                pi(params, 1, 0),
                pi(params, 2, 0),
                pi(params, 3, 0).clamp(0, 8),
            );
            let mut out = Vec::new();
            for n in &tgt {
                let root = fold_pitch(ctx, n.pitch);
                let mut tones = chord_pitches(ctx, root, kind, inv, spread);
                if pi(params, 4, 1) > 0 && !tones.contains(&n.pitch) {
                    tones.insert(0, n.pitch);
                }
                emit_chord(&mut out, &tones, n.start, n.len, n.vel, strum, MAX_START + 1);
            }
            merge(ctx, keep, out)
        }
        // 0 kind, 1 inversion, 2 spread, 3 strum, 4 chord length ticks, 5 octave, 6 progression (-1 random)
        TOOL_PROGRESSION => {
            let (kind, inv, spread, strum) = (
                pi(params, 0, 0),
                pi(params, 1, 0),
                pi(params, 2, 0),
                pi(params, 3, 0).clamp(0, 8),
            );
            let clen = pi(params, 4, 32).clamp(4, 64);
            let oct = pi(params, 5, 3).clamp(0, 8);
            let which = pi(params, 6, -1);
            let prog = if which >= 0 {
                PROGRESSIONS[which as usize % PROGRESSIONS.len()]
            } else {
                PROGRESSIONS[rng.range(0, 7) as usize]
            };
            let d0 = degree_of(ctx, base_pitch(ctx, oct));
            let mut out = Vec::new();
            for (k, t) in steps_in(span, clen).enumerate() {
                let mut deg = prog[k % 4];
                if which < 0 && rng.chance(0.2) {
                    deg = rng.range(0, 6);
                }
                let root = pitch_of_degree(ctx, d0 + deg);
                let tones = chord_pitches(ctx, root, kind, inv, spread);
                emit_chord(
                    &mut out,
                    &tones,
                    t,
                    clen.min(span.1 - t),
                    rng.range(10, 13),
                    strum,
                    span.1,
                );
            }
            merge(ctx, keep, out)
        }
        // 0 pulses, 1 steps, 2 rotation, 3 step ticks, 4 octave, 5 scale degree, 6 accent
        TOOL_EUCLID => {
            let steps = pi(params, 1, 16).clamp(1, 64);
            let pulses = pi(params, 0, 5).clamp(0, steps);
            let rot = pi(params, 2, 0);
            let st = pi(params, 3, 2).clamp(1, 16);
            let pitch = pitch_of_degree(
                ctx,
                degree_of(ctx, base_pitch(ctx, pi(params, 4, 2))) + pi(params, 5, 0),
            );
            let accent = p(params, 6, 0.5).clamp(0.0, 1.0);
            let mut out = Vec::new();
            for (k, t) in steps_in(span, st).enumerate() {
                let i = (k as i32 + rot).rem_euclid(steps);
                if pulses > 0 && (i * pulses) % steps < pulses {
                    let first = i * pulses < pulses;
                    let v = if first {
                        15
                    } else {
                        (15.0 - accent * 6.0).round() as i32 - rng.range(0, 1)
                    };
                    out.push(MtNote::new(t, st.min(span.1 - t), pitch, v));
                }
            }
            merge(ctx, keep, out)
        }
        // 0 density, 1 step ticks, 2 octave, 3 range (scale degrees), 4 root bias, 5 octave jump chance, 6 long-note chance
        TOOL_PROB_BASS => {
            let density = p(params, 0, 0.6).clamp(0.0, 1.0);
            let st = pi(params, 1, 2).clamp(1, 16);
            let d0 = degree_of(ctx, base_pitch(ctx, pi(params, 2, 1)));
            let range = pi(params, 3, 4).clamp(0, 14);
            let bias = p(params, 4, 0.5).clamp(0.0, 1.0);
            let jump = p(params, 5, 0.15).clamp(0.0, 1.0);
            let long = p(params, 6, 0.2).clamp(0.0, 1.0);
            let mut out = Vec::new();
            let mut t = span.0;
            while t < span.1 {
                let on_beat = t % 8 == 0;
                let mut len = st;
                if rng.chance(if on_beat { density.max(0.3) } else { density }) {
                    let deg = if rng.chance(bias) {
                        d0
                    } else {
                        d0 + rng.range(-range, range)
                    };
                    let mut pitch = pitch_of_degree(ctx, deg);
                    if rng.chance(jump) {
                        pitch += 12;
                    }
                    if rng.chance(long) {
                        len = st * 2;
                    }
                    out.push(MtNote::new(
                        t,
                        len.min(span.1 - t),
                        wrap_pitch(pitch),
                        if on_beat { rng.range(12, 15) } else { rng.range(8, 13) },
                    ));
                }
                t += len;
            }
            merge(ctx, keep, out)
        }
        // 0 pattern 0..=4, 1 octave, 2 variation, 3 follow existing notes (1)
        TOOL_ROLLING => {
            const PATS: [[bool; 4]; 5] = [
                [false, true, true, true],
                [false, true, false, true],
                [false, false, true, true],
                [true, false, true, true],
                [false, true, true, false],
            ];
            let pat = PATS[pi(params, 0, 0).clamp(0, 4) as usize];
            let root = base_pitch(ctx, pi(params, 1, 1));
            let var = p(params, 2, 0.15).clamp(0.0, 1.0);
            let follow = pi(params, 3, 1) > 0;
            let mut out = Vec::new();
            for t in steps_in(span, 2) {
                let k = ((t / 2) % 4) as usize;
                if !pat[k] {
                    continue;
                }
                let beat = t - t % 8;
                let mut pitch = if follow {
                    guide_at(&tgt, beat).or_else(|| guide_at(&tgt, t)).unwrap_or(root)
                } else {
                    root
                };
                if rng.chance(var) {
                    pitch += if rng.chance(0.5) {
                        12
                    } else {
                        pitch_of_degree(ctx, degree_of(ctx, pitch) + 4) - pitch
                    };
                }
                let v = if k == 1 { 14 } else { 11 } - rng.range(0, 1);
                out.push(MtNote::new(t, 2.min(span.1 - t), wrap_pitch(pitch), v));
            }
            merge(ctx, keep, out)
        }
        // 0 step ticks, 1 max leap (degrees), 2 range (octaves), 3 rest chance, 4 long-note chance, 5 octave
        TOOL_WALKER => {
            let st = pi(params, 0, 2).clamp(1, 16);
            let leap = pi(params, 1, 2).clamp(1, 7);
            let range = pi(params, 2, 1).clamp(1, 3);
            let rest = p(params, 3, 0.2).clamp(0.0, 0.95);
            let long = p(params, 4, 0.25).clamp(0.0, 1.0);
            let d0 = degree_of(ctx, base_pitch(ctx, pi(params, 5, 3)));
            let n = scale_of(ctx).len() as i32;
            let (lo, hi) = (d0 - n * range / 2 - 1, d0 + n * range - n * range / 2 + 1);
            let mut d = d0;
            let mut out = Vec::new();
            let mut t = span.0;
            while t < span.1 {
                let len = if rng.chance(long) { st * 2 } else { st };
                if !rng.chance(rest) || t == span.0 {
                    let mut step = rng.range(1, leap);
                    if rng.chance(0.5) {
                        step = -step;
                    }
                    if rng.chance(0.25) {
                        step = 0;
                    }
                    d += step;
                    if d < lo || d > hi {
                        d -= 2 * step;
                    }
                    d = d.clamp(lo, hi);
                    out.push(MtNote::new(
                        t,
                        len.min(span.1 - t),
                        wrap_pitch(pitch_of_degree(ctx, d)),
                        rng.range(9, 14),
                    ));
                }
                t += len;
            }
            merge(ctx, keep, out)
        }
        // 0 direction (0 up, 1 down, 2 up-down, 3 random), 1 rate ticks, 2 octaves, 3 gate 0..1
        TOOL_ARPEGGIATE => {
            let dir = pi(params, 0, 0);
            let rate = pi(params, 1, 2).clamp(1, 16);
            let octs = pi(params, 2, 1).clamp(1, 3);
            let gate = p(params, 3, 0.9).clamp(0.1, 1.0);
            let mut chords: Vec<(i32, i32, Vec<i32>, i32)> = Vec::new();
            let mut src = tgt.clone();
            src.sort_by_key(|n| n.start);
            for n in &src {
                if let Some(c) = chords.last_mut() {
                    if n.start < c.1 {
                        c.1 = c.1.max(n.end());
                        c.2.push(n.pitch);
                        continue;
                    }
                }
                chords.push((n.start, n.end(), vec![n.pitch], n.vel));
            }
            let mut out = Vec::new();
            for (s, e, mut ps, vel) in chords {
                ps.sort();
                ps.dedup();
                let mut seq: Vec<i32> = (0..octs)
                    .flat_map(|o| ps.iter().map(move |q| q + 12 * o))
                    .filter(|q| *q <= 127)
                    .collect();
                match dir {
                    1 => seq.reverse(),
                    2 if seq.len() > 2 => {
                        let back: Vec<i32> = seq[1..seq.len() - 1].iter().rev().copied().collect();
                        seq.extend(back);
                    }
                    _ => {}
                }
                if seq.is_empty() {
                    continue;
                }
                let mut k = 0usize;
                let mut t = s;
                while t < e {
                    let q = if dir == 3 {
                        seq[rng.range(0, seq.len() as i32 - 1) as usize]
                    } else {
                        seq[k % seq.len()]
                    };
                    let l = ((rate as f32 * gate).round() as i32).max(1).min(e - t);
                    out.push(MtNote::new(t, l, q, vel));
                    k += 1;
                    t += rate;
                }
            }
            merge(ctx, keep, out)
        }
        // 0 amount (chance per note), 1 range (scale degrees)
        TOOL_RAND_PITCH => {
            let amt = p(params, 0, 0.5).clamp(0.0, 1.0);
            let range = pi(params, 1, 3).clamp(1, 14);
            for n in tgt.iter_mut() {
                if rng.chance(amt) {
                    let d = degree_of(ctx, n.pitch) + rng.range(-range, range);
                    n.pitch = wrap_pitch(pitch_of_degree(ctx, d));
                }
            }
            merge(ctx, keep, tgt)
        }
        // 0 amount 0..1, 1 centre 0..15
        TOOL_RAND_VEL => {
            let amt = p(params, 0, 0.5).clamp(0.0, 1.0);
            let centre = p(params, 1, -1.0);
            for n in tgt.iter_mut() {
                let c = if centre >= 0.0 { centre } else { n.vel as f32 };
                let dev = (rng.unit() * 2.0 - 1.0) * amt * 8.0;
                n.vel = (c + dev).round().clamp(0.0, 15.0) as i32;
            }
            merge(ctx, keep, tgt)
        }
        // 0 amount (chance of a 1-tick shift), 1 velocity amount
        TOOL_HUMANISE => {
            let amt = p(params, 0, 0.3).clamp(0.0, 1.0);
            let vamt = p(params, 1, 0.2).clamp(0.0, 1.0);
            for n in tgt.iter_mut() {
                if rng.chance(amt) {
                    let d = if rng.chance(0.5) { 1 } else { -1 };
                    n.start = (n.start + d).clamp(0, ctx.clip_len - 1);
                }
                n.vel = (n.vel as f32 + (rng.unit() * 2.0 - 1.0) * vamt * 4.0)
                    .round()
                    .clamp(0.0, 15.0) as i32;
            }
            merge(ctx, keep, tgt)
        }
        // 0 min ticks, 1 max ticks, 2 step ticks
        TOOL_RAND_LEN => {
            let st = pi(params, 2, 1).clamp(1, 16);
            let lo = pi(params, 0, 1).clamp(1, MAX_LEN);
            let hi = pi(params, 1, 8).clamp(lo, MAX_LEN);
            for n in tgt.iter_mut() {
                let a = (lo + st - 1) / st;
                let b = (hi / st).max(a);
                n.len = (rng.range(a, b) * st).clamp(1, MAX_LEN);
            }
            merge(ctx, keep, tgt)
        }
        // 0 amount -1..1 (below 0 thins out, above 0 fills empty steps), 1 step ticks
        TOOL_DENSITY => {
            let amt = p(params, 0, -0.3).clamp(-1.0, 1.0);
            let st = pi(params, 1, 2).clamp(1, 16);
            if amt < 0.0 {
                tgt.retain(|_| !rng.chance(-amt));
            } else if !tgt.is_empty() {
                let src = tgt.clone();
                for t in steps_in(span, st) {
                    if src.iter().any(|n| n.start <= t && t < n.end()) || !rng.chance(amt) {
                        continue;
                    }
                    let near = src
                        .iter()
                        .min_by_key(|n| (n.start - t).abs())
                        .copied()
                        .unwrap_or(src[0]);
                    let d = degree_of(ctx, near.pitch) + rng.range(-1, 1);
                    tgt.push(MtNote::new(
                        t,
                        st,
                        wrap_pitch(pitch_of_degree(ctx, d)),
                        (near.vel - 2).max(0),
                    ));
                }
            }
            merge(ctx, keep, tgt)
        }
        // 0 amount, 1 mode (0 semitones, 1 scale steps)
        TOOL_TRANSPOSE => {
            let amt = pi(params, 0, 12);
            let by_scale = pi(params, 1, 0) > 0;
            for n in tgt.iter_mut() {
                n.pitch = if by_scale {
                    pitch_of_degree(ctx, degree_of(ctx, n.pitch) + amt)
                } else {
                    n.pitch + amt
                };
                n.pitch = wrap_pitch(n.pitch);
            }
            merge(ctx, keep, tgt)
        }
        // 0 fold result to scale (1)
        TOOL_INVERT => {
            if let (Some(lo), Some(hi)) = (tgt.iter().map(|n| n.pitch).min(), tgt.iter().map(|n| n.pitch).max()) {
                let fold = pi(params, 0, 1) > 0;
                for n in tgt.iter_mut() {
                    n.pitch = hi + lo - n.pitch;
                    if fold {
                        n.pitch = fold_pitch(ctx, n.pitch);
                    }
                }
            }
            merge(ctx, keep, tgt)
        }
        TOOL_REVERSE => {
            if let (Some(s), Some(e)) = (tgt.iter().map(|n| n.start).min(), tgt.iter().map(|n| n.end()).max()) {
                let (s, e) = if has_sel(notes) {
                    (s, e)
                } else {
                    (0, ctx.clip_len.max(e))
                };
                for n in tgt.iter_mut() {
                    n.start = s + e - n.end();
                }
            }
            merge(ctx, keep, tgt)
        }
        // 0 mode (0 double time: twice as fast, 1 half time: twice as slow)
        TOOL_TIME => {
            let s0 = tgt.iter().map(|n| n.start).min().unwrap_or(0);
            let fast = pi(params, 0, 0) == 0;
            for n in tgt.iter_mut() {
                let rel = n.start - s0;
                if fast {
                    n.start = s0 + rel / 2;
                    n.len = (n.len / 2).max(1);
                } else {
                    n.start = s0 + rel * 2;
                    n.len *= 2;
                }
            }
            merge(ctx, keep, tgt)
        }
        // 0 grid ticks (may be fractional for triplets), 1 strength 0..1, 2 quantise lengths (1)
        TOOL_QUANTISE => {
            let g = p(params, 0, 2.0).clamp(1.0, 32.0);
            let strength = p(params, 1, 1.0).clamp(0.0, 1.0);
            let qlen = pi(params, 2, 0) > 0;
            for n in tgt.iter_mut() {
                let q = ((n.start as f32 / g).round() * g).round();
                n.start = (n.start as f32 + (q - n.start as f32) * strength).round() as i32;
                if qlen {
                    let ql = ((n.len as f32 / g).round().max(1.0) * g).round();
                    n.len = (n.len as f32 + (ql - n.len as f32) * strength).round().max(1.0) as i32;
                }
            }
            merge(ctx, keep, tgt)
        }
        // 0 gap ticks
        TOOL_LEGATO => {
            let gap = pi(params, 0, 0).clamp(0, 8);
            let mut starts: Vec<i32> = tgt.iter().map(|n| n.start).collect();
            starts.sort();
            starts.dedup();
            let e = if has_sel(notes) { span.1 } else { ctx.clip_len };
            for n in tgt.iter_mut() {
                let next = starts.iter().copied().find(|&s| s > n.start).unwrap_or(e);
                n.len = (next - n.start - gap).max(1);
            }
            merge(ctx, keep, tgt)
        }
        _ => {
            let mut all = notes.to_vec();
            sanitize(ctx, &mut all);
            all
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(seed: u32) -> MtCtx {
        MtCtx {
            clip_len: 64,
            root: 9,
            scale: 1,
            seed,
            max_notes: 60,
        }
    }
    fn line() -> Vec<MtNote> {
        vec![
            MtNote::new(0, 8, 45, 12),
            MtNote::new(8, 8, 50, 10),
            MtNote::new(16, 8, 52, 11),
            MtNote::new(24, 8, 44, 9),
        ]
    }
    fn params_for(tool: u32) -> Vec<f32> {
        match tool {
            TOOL_CHORDS => vec![1.0, 1.0, 1.0, 1.0, 1.0],
            TOOL_PROGRESSION => vec![2.0, 0.0, 1.0, 1.0, 16.0, 3.0, -1.0],
            TOOL_EUCLID => vec![5.0, 16.0, 1.0, 2.0, 2.0, 0.0, 0.5],
            TOOL_DENSITY => vec![0.6, 2.0],
            TOOL_TRANSPOSE => vec![2.0, 1.0],
            _ => vec![],
        }
    }
    fn check_bounds(c: &MtCtx, out: &[MtNote]) {
        assert!(out.len() <= c.max_notes);
        for n in out {
            assert!(n.start >= 0 && n.start < c.clip_len, "{n:?}");
            assert!(n.len >= 1 && n.len <= MAX_LEN && n.start + n.len <= 128, "{n:?}");
            assert!((0..=127).contains(&n.pitch) && (0..=15).contains(&n.vel), "{n:?}");
        }
    }

    #[test]
    fn every_tool_is_deterministic_per_seed_and_in_bounds() {
        for tool in 0..NUM_TOOLS {
            let pr = params_for(tool);
            let a = run(tool, &ctx(7), &pr, &line());
            let b = run(tool, &ctx(7), &pr, &line());
            assert_eq!(a, b, "tool {tool}");
            check_bounds(&ctx(7), &a);
            for seed in 0..40 {
                check_bounds(&ctx(seed), &run(tool, &ctx(seed), &pr, &line()));
                check_bounds(&ctx(seed), &run(tool, &ctx(seed), &pr, &[]));
            }
        }
    }

    #[test]
    fn random_tools_change_with_seed() {
        for tool in [
            TOOL_PROGRESSION,
            TOOL_PROB_BASS,
            TOOL_WALKER,
            TOOL_RAND_PITCH,
            TOOL_RAND_VEL,
            TOOL_DENSITY,
        ] {
            let pr = params_for(tool);
            let outs: Vec<_> = (1..6).map(|s| run(tool, &ctx(s), &pr, &line())).collect();
            assert!(outs.iter().any(|o| *o != outs[0]), "tool {tool}");
        }
    }

    #[test]
    fn scale_tools_stay_in_scale() {
        for tool in [
            TOOL_FOLD,
            TOOL_PROGRESSION,
            TOOL_EUCLID,
            TOOL_PROB_BASS,
            TOOL_WALKER,
            TOOL_RAND_PITCH,
            TOOL_DENSITY,
            TOOL_TRANSPOSE,
        ] {
            for seed in 0..30 {
                for scale in 0..SCALE_NAMES.len() {
                    let c = MtCtx { scale, ..ctx(seed) };
                    let mut src = line();
                    if tool != TOOL_FOLD {
                        for n in src.iter_mut() {
                            n.pitch = fold_pitch(&c, n.pitch);
                        }
                    }
                    let out = run(tool, &c, &params_for(tool), &src);
                    assert!(!out.is_empty() || tool == TOOL_DENSITY, "tool {tool}");
                    for n in &out {
                        assert!(in_scale(&c, n.pitch), "tool {tool} scale {scale} seed {seed} {n:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn scale_masks_and_conform_follow_the_table() {
        assert_eq!(scale_mask(0), 0b1010_1011_0101);
        assert_eq!(scale_mask(SCALE_COUNT - 1), 0xFFF);
        assert_eq!(conform(61, 0, 0), 60);
        assert_eq!(conform(63, 2, 1), 62);
        assert_eq!(conform(66, 9, 10), 67);
    }

    #[test]
    fn fold_picks_nearest_scale_tone() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            ..ctx(1)
        };
        assert_eq!(fold_pitch(&c, 61), 60);
        assert_eq!(fold_pitch(&c, 66), 65);
        assert_eq!(fold_pitch(&c, 64), 64);
        for p in 0..128 {
            assert!(in_scale(&c, fold_pitch(&c, p)));
            assert!((fold_pitch(&c, p) - p).abs() <= 1);
        }
    }

    #[test]
    fn chords_are_diatonic_stacks() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            ..ctx(1)
        };
        assert_eq!(chord_pitches(&c, 60, 0, 0, 0), vec![60, 64, 67]);
        assert_eq!(chord_pitches(&c, 62, 1, 0, 0), vec![62, 65, 69, 72]);
        assert_eq!(chord_pitches(&c, 60, 0, 1, 0), vec![64, 67, 72]);
        assert_eq!(chord_pitches(&c, 60, 0, 0, 1), vec![60, 67, 76]);
        assert_eq!(chord_pitches(&c, 60, 2, 0, 0).len(), 5);
        let out = run(
            TOOL_CHORDS,
            &c,
            &[0.0, 0.0, 0.0, 2.0, 1.0],
            &[MtNote::new(0, 8, 60, 12)],
        );
        assert_eq!(
            out.iter().map(|n| (n.start, n.pitch)).collect::<Vec<_>>(),
            vec![(0, 60), (2, 64), (4, 67)]
        );
    }

    #[test]
    fn euclid_spreads_pulses_evenly() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            clip_len: 32,
            ..ctx(1)
        };
        let out = run(TOOL_EUCLID, &c, &[4.0, 16.0, 0.0, 2.0, 2.0, 0.0, 0.5], &[]);
        assert_eq!(out.iter().map(|n| n.start).collect::<Vec<_>>(), vec![0, 8, 16, 24]);
        let out = run(TOOL_EUCLID, &c, &[3.0, 8.0, 0.0, 2.0, 2.0, 0.0, 0.0], &[]);
        assert_eq!(out.len(), 6);
    }

    #[test]
    fn rolling_bass_follows_guide_on_offbeats() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            clip_len: 16,
            ..ctx(1)
        };
        let guide = [MtNote::new(0, 8, 36, 12), MtNote::new(8, 8, 41, 12)];
        let out = run(TOOL_ROLLING, &c, &[0.0, 1.0, 0.0, 1.0], &guide);
        assert_eq!(
            out.iter().map(|n| (n.start, n.pitch)).collect::<Vec<_>>(),
            vec![(2, 36), (4, 36), (6, 36), (10, 41), (12, 41), (14, 41)]
        );
    }

    #[test]
    fn transforms() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            clip_len: 32,
            ..ctx(1)
        };
        let src = vec![
            MtNote::new(0, 4, 60, 12),
            MtNote::new(4, 2, 64, 10),
            MtNote::new(10, 2, 67, 8),
        ];
        let t = run(TOOL_TRANSPOSE, &c, &[-12.0, 0.0], &src);
        assert_eq!(t.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![48, 52, 55]);
        let inv = run(TOOL_INVERT, &c, &[1.0], &src);
        assert_eq!(inv.iter().map(|n| n.pitch).collect::<Vec<_>>(), vec![67, 62, 60]);
        let rev = run(TOOL_REVERSE, &c, &[], &src);
        assert_eq!(
            rev.iter().map(|n| (n.start, n.pitch)).collect::<Vec<_>>(),
            vec![(20, 67), (26, 64), (28, 60)]
        );
        let fast = run(TOOL_TIME, &c, &[0.0], &src);
        assert_eq!(
            fast.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>(),
            vec![(0, 2), (2, 1), (5, 1)]
        );
        let slow = run(TOOL_TIME, &c, &[1.0], &src);
        assert_eq!(
            slow.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>(),
            vec![(0, 8), (8, 4), (20, 4)]
        );
        let leg = run(TOOL_LEGATO, &c, &[0.0], &src);
        assert_eq!(leg.iter().map(|n| n.len).collect::<Vec<_>>(), vec![4, 6, 22]);
        let q = run(
            TOOL_QUANTISE,
            &c,
            &[8.0, 1.0, 0.0],
            &[MtNote::new(3, 2, 60, 9), MtNote::new(13, 2, 62, 9)],
        );
        assert_eq!(q.iter().map(|n| n.start).collect::<Vec<_>>(), vec![0, 16]);
        let half = run(TOOL_QUANTISE, &c, &[8.0, 0.5, 0.0], &[MtNote::new(6, 2, 60, 9)]);
        assert_eq!(half[0].start, 7);
    }

    #[test]
    fn selection_limits_the_edit() {
        let c = MtCtx {
            root: 0,
            scale: 0,
            clip_len: 32,
            ..ctx(1)
        };
        let mut src = vec![MtNote::new(0, 4, 60, 12), MtNote::new(8, 4, 62, 12)];
        src[1].sel = true;
        let out = run(TOOL_TRANSPOSE, &c, &[12.0, 0.0], &src);
        assert_eq!(
            out.iter().map(|n| (n.pitch, n.sel)).collect::<Vec<_>>(),
            vec![(60, false), (74, true)]
        );
        let gen = run(TOOL_EUCLID, &c, &[2.0, 2.0, 0.0, 2.0, 2.0, 0.0, 0.0], &src);
        assert!(gen.iter().any(|n| n.start == 0 && n.pitch == 60));
        assert!(gen.iter().filter(|n| n.sel).all(|n| n.start >= 8 && n.start < 12));
    }

    #[test]
    fn tools_work_on_notes_past_eight_bars() {
        let c = MtCtx {
            clip_len: MAX_START + 1,
            ..ctx(3)
        };
        let out = run(
            TOOL_CHORDS,
            &c,
            &params_for(TOOL_CHORDS),
            &[MtNote::new(300, 8, 45, 12)],
        );
        assert!(
            out.len() > 1 && out.iter().all(|n| n.start >= 300 && n.start + n.len <= 308),
            "{out:?}"
        );
        let out = run(
            TOOL_TRANSPOSE,
            &c,
            &params_for(TOOL_TRANSPOSE),
            &[MtNote::new(508, 8, 45, 12)],
        );
        assert_eq!(out.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>(), [(508, 4)]);
    }

    #[test]
    fn note_cap_is_respected() {
        let c = MtCtx {
            clip_len: 128,
            max_notes: 60,
            ..ctx(3)
        };
        let out = run(TOOL_EUCLID, &c, &[64.0, 64.0, 0.0, 1.0, 2.0, 0.0, 0.0], &[]);
        assert_eq!(out.len(), 60);
        let out = run(TOOL_PROGRESSION, &c, &[2.0, 0.0, 0.0, 0.0, 4.0, 3.0, 0.0], &[]);
        assert!(out.len() <= 60);
    }
}

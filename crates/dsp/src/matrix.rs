//! Modulation matrix: slot shaping (CRV, editable curves with RISE/FALL slew), the editing ops behind the
//! matrix page, knob drag-and-drop and context menus, and the views the UI draws (knob rings, OUT and CRV graphs).

use crate::dynamic_eq::{eq_mod_spec, EqModSpec};
use crate::fx::{fx_mod_spec, fx_switch_spec};
use crate::modulation::{
    bend_segment, is_mod_dest, ModSlot, ModSource, SourceKind, NUM_ENVS, NUM_LFOS, NUM_MOD_SLOTS, NUM_MOD_SOURCES,
};
use crate::param_meta;
use crate::{BassSynthEngine, SourceCtx};

pub const MOD_CURVE_POINTS: usize = 16;
/// Curve transport: [on, rise ms, fall ms, link, delay, delay sync, point count, then x, y, tension per point].
pub const MOD_CURVE_HEAD: usize = 7;
pub const MOD_CURVE_BLOB_LEN: usize = MOD_CURVE_HEAD + 3 * MOD_CURVE_POINTS;
pub const MOD_SLEW_MAX_MS: f32 = 10_000.0;
/// Slot DELAY limits: milliseconds, or beats with BPM sync.
pub const MOD_DELAY_MAX_MS: f32 = 10_000.0;
pub const MOD_DELAY_MAX_BEATS: f32 = 16.0;
/// Knob ring entry: [param id, low, high, current (fractions of the knob from its value), source (-1 mixed), active].
pub const MOD_VIEW_STRIDE: usize = 6;
pub const MOD_VIEW_LEN: usize = 1 + NUM_MOD_SLOTS * MOD_VIEW_STRIDE;
/// Rows listed per source or destination: [slot, other end, bypassed, amount].
pub const MOD_ROW_STRIDE: usize = 4;
/// Knob halo per routed row: [dest, slot, source, depth, bipolar, low, high, flags, other sources on the dest];
/// flags: 1 bypassed, 2 negative depth, 4 the selected source, 8 has an aux source.
pub const KNOB_ROUTE_STRIDE: usize = 9;
pub const OSC_FIELDS: u32 = 20;
pub const DEFAULT_DEPTH: f32 = 0.5;
const VIBRATO_DEPTH: f32 = 0.04;

pub type SlotCurves = [ModCurve; 2];

/// Fields of a custom curve the editor sets beside its points.
pub const CURVE_FIELD_ON: usize = 0;
pub const CURVE_FIELD_RISE: usize = 1;
pub const CURVE_FIELD_FALL: usize = 2;
pub const CURVE_FIELD_LINK: usize = 3;
pub const CURVE_FIELD_DELAY: usize = 4;
pub const CURVE_FIELD_SYNC: usize = 5;
pub const CURVE_FIELDS: usize = 6;

/// Editable transfer curve of a slot's source or aux, with a slew limiter on the shaped value (FALL follows
/// RISE while `link` is on). The source curve also holds the slot's DELAY: no output until `delay` (ms, or
/// beats with `delay_sync`) after note-on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModCurve {
    pub on: bool,
    pub rise_ms: f32,
    pub fall_ms: f32,
    pub link: bool,
    pub delay: f32,
    pub delay_sync: bool,
    pub n: u8,
    pub x: [f32; MOD_CURVE_POINTS],
    pub y: [f32; MOD_CURVE_POINTS],
    pub c: [f32; MOD_CURVE_POINTS],
}

impl Default for ModCurve {
    fn default() -> Self {
        Self::from_points(&[(0.0, 0.0, 0.0), (1.0, 1.0, 0.0)])
    }
}

impl ModCurve {
    /// Valid curve (off, no slew) from (x, y, tension): clamped, x non-decreasing, ends pinned to 0 and 1.
    pub fn from_points(pts: &[(f32, f32, f32)]) -> Self {
        let mut g = Self {
            on: false,
            rise_ms: 0.0,
            fall_ms: 0.0,
            link: false,
            delay: 0.0,
            delay_sync: false,
            n: 2,
            x: [0.0; MOD_CURVE_POINTS],
            y: [0.0; MOD_CURVE_POINTS],
            c: [0.0; MOD_CURVE_POINTS],
        };
        let fin = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo.max(0.0) };
        let n = pts.len().min(MOD_CURVE_POINTS);
        if n < 2 {
            g.x[1] = 1.0;
            g.y[1] = 1.0;
            return g;
        }
        let mut last = 0.0_f32;
        for (i, &(x, y, c)) in pts[..n].iter().enumerate() {
            last = fin(x, 0.0, 1.0).max(last);
            g.x[i] = last;
            g.y[i] = fin(y, 0.0, 1.0);
            g.c[i] = fin(c, -1.0, 1.0);
        }
        g.x[0] = 0.0;
        g.x[n - 1] = 1.0;
        g.n = n as u8;
        g
    }

    fn len(&self) -> usize {
        (self.n as usize).clamp(2, MOD_CURVE_POINTS)
    }

    #[inline]
    pub fn eval(&self, x: f32) -> f32 {
        let p = x.clamp(0.0, 1.0);
        let n = self.len();
        let mut i = 0;
        while i + 2 < n && self.x[i + 1] <= p {
            i += 1;
        }
        let w = self.x[i + 1] - self.x[i];
        let t = if w > 1e-9 {
            ((p - self.x[i]) / w).clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.y[i] + (self.y[i + 1] - self.y[i]) * bend_segment(t, self.c[i])
    }

    #[inline(always)]
    pub fn slews(&self) -> bool {
        self.on && (self.rise_ms > 0.0 || self.fall() > 0.0)
    }

    #[inline(always)]
    pub fn fall(&self) -> f32 {
        if self.link {
            self.rise_ms
        } else {
            self.fall_ms
        }
    }

    /// Seconds from note-on before the slot outputs anything.
    #[inline(always)]
    pub fn delay_secs(&self, beat_s: f32) -> f32 {
        if self.delay_sync {
            self.delay * beat_s
        } else {
            self.delay * 0.001
        }
    }

    fn set_slew(&mut self, rise: f32, fall: f32) {
        let ms = |v: f32| {
            if v.is_finite() {
                v.clamp(0.0, MOD_SLEW_MAX_MS)
            } else {
                0.0
            }
        };
        self.rise_ms = ms(rise);
        self.fall_ms = ms(fall);
    }

    fn set_timing(&mut self, link: f32, delay: f32, sync: f32) {
        self.link = link >= 0.5;
        self.delay_sync = sync >= 0.5;
        let max = if self.delay_sync {
            MOD_DELAY_MAX_BEATS
        } else {
            MOD_DELAY_MAX_MS
        };
        self.delay = if delay.is_finite() { delay.clamp(0.0, max) } else { 0.0 };
    }

    /// Field `f` of the custom curve editor (`CURVE_FIELD_*`).
    pub fn field(&self, f: usize) -> f32 {
        let b = |v: bool| v as u8 as f32;
        match f {
            CURVE_FIELD_ON => b(self.on),
            CURVE_FIELD_RISE => self.rise_ms,
            CURVE_FIELD_FALL => self.fall_ms,
            CURVE_FIELD_LINK => b(self.link),
            CURVE_FIELD_DELAY => self.delay,
            CURVE_FIELD_SYNC => b(self.delay_sync),
            _ => 0.0,
        }
    }

    /// Sets field `f`; a DELAY sync switch keeps the delay within its new range.
    pub fn set_field(&mut self, f: usize, v: f32) {
        match f {
            CURVE_FIELD_ON => self.on = v >= 0.5,
            CURVE_FIELD_RISE => self.set_slew(v, self.fall_ms),
            CURVE_FIELD_FALL => self.set_slew(self.rise_ms, v),
            CURVE_FIELD_LINK => self.set_timing(v, self.delay, self.delay_sync as u8 as f32),
            CURVE_FIELD_DELAY => self.set_timing(self.link as u8 as f32, v, self.delay_sync as u8 as f32),
            CURVE_FIELD_SYNC => self.set_timing(self.link as u8 as f32, self.delay, v),
            _ => {}
        }
    }

    pub fn write_blob(&self, dst: &mut [f32]) -> usize {
        let n = self.len();
        let len = MOD_CURVE_HEAD + 3 * n;
        if dst.len() < len {
            return 0;
        }
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        dst[..MOD_CURVE_HEAD].copy_from_slice(&[
            b(self.on),
            self.rise_ms,
            self.fall_ms,
            b(self.link),
            self.delay,
            b(self.delay_sync),
            n as f32,
        ]);
        for i in 0..n {
            let o = MOD_CURVE_HEAD + 3 * i;
            dst[o..o + 3].copy_from_slice(&[self.x[i], self.y[i], self.c[i]]);
        }
        len
    }

    pub fn from_blob(src: &[f32]) -> Option<Self> {
        const H: usize = MOD_CURVE_HEAD;
        if src.len() < H || !src[H - 1].is_finite() {
            return None;
        }
        let n = src[H - 1] as usize;
        if !(2..=MOD_CURVE_POINTS).contains(&n) || src.len() < H + 3 * n {
            return None;
        }
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); MOD_CURVE_POINTS];
        for (i, p) in pts[..n].iter_mut().enumerate() {
            *p = (src[H + 3 * i], src[H + 1 + 3 * i], src[H + 2 + 3 * i]);
        }
        let mut g = Self::from_points(&pts[..n]);
        g.on = src[0] >= 0.5;
        g.set_slew(src[1], src[2]);
        g.set_timing(src[3], src[4], src[5]);
        Some(g)
    }

    /// Patch text: `on,rise,fall,link,delay,sync;x,y,c;x,y,c;...` (the last three header fields are optional).
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(16 + self.len() * 20);
        let _ = write!(
            out,
            "{},{},{},{},{},{}",
            self.on as u8, self.rise_ms, self.fall_ms, self.link as u8, self.delay, self.delay_sync as u8
        );
        for i in 0..self.len() {
            let _ = write!(out, ";{},{},{}", self.x[i], self.y[i], self.c[i]);
        }
        out
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let mut parts = text.trim().split(';');
        let mut head = parts.next()?.split(',').map(|v| v.trim().parse::<f32>());
        let (on, rise, fall) = (head.next()?.ok()?, head.next()?.ok()?, head.next()?.ok()?);
        let mut opt = || head.next().and_then(Result::ok).unwrap_or(0.0);
        let (link, delay, sync) = (opt(), opt(), opt());
        let mut pts = [(0.0_f32, 0.0_f32, 0.0_f32); MOD_CURVE_POINTS];
        let mut n = 0;
        for part in parts.take(MOD_CURVE_POINTS) {
            let mut v = part.split(',').map(|v| v.trim().parse::<f32>());
            pts[n] = (
                v.next()?.ok()?,
                v.next()?.ok()?,
                v.next().and_then(Result::ok).unwrap_or(0.0),
            );
            n += 1;
        }
        if n < 2 {
            return None;
        }
        let mut g = Self::from_points(&pts[..n]);
        g.on = on >= 0.5;
        g.set_slew(rise, fall);
        g.set_timing(link, delay, sync);
        Some(g)
    }
}

/// Exponent of the CRV power law: 0 is linear, +/-1 bend towards the top / bottom.
#[inline(always)]
pub fn crv_exponent(crv: f32) -> f32 {
    4.0_f32.powf(-crv)
}

/// CRV with the exponent `p` from `crv_exponent`. A bipolar or signed row bends both halves away from the centre,
/// so the knob position stays the middle of the swing.
#[inline(always)]
pub fn power_shape(x: f32, p: f32, bipolar: bool) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if p == 1.0 {
        x
    } else if bipolar {
        let b = 2.0 * x - 1.0;
        0.5 + 0.5 * b.signum() * b.abs().powf(p)
    } else {
        x.powf(p)
    }
}

/// Source value after CRV or the editable curve, then RISE/FALL (full scale per `ms`). `slew` holds the last
/// output; NaN starts it at the input.
#[inline(always)]
fn shape_input(x: f32, p: f32, bipolar: bool, curve: &ModCurve, slew: &mut f32, dt: f32) -> f32 {
    if !curve.on {
        return power_shape(x, p, bipolar);
    }
    let s = curve.eval(x);
    if !curve.slews() {
        return s;
    }
    let out = if slew.is_nan() {
        s
    } else {
        let ms = if s > *slew { curve.rise_ms } else { curve.fall() };
        if ms > 0.0 {
            let step = dt * 1000.0 / ms;
            *slew + (s - *slew).clamp(-step, step)
        } else {
            s
        }
    };
    *slew = out;
    out
}

/// Smallest |AMOUNT x OUTPUT| a row is evaluated at (a row at zero stays in the matrix, it just adds nothing).
pub const ROW_LIVE_MIN: f32 = 1e-4;

/// What the audio path keeps per row between samples: the gain it glides to AMOUNT x OUTPUT, the CRV exponents
/// (source, aux) worked out once per block, whether the source / aux are signed (rest at 0), and the row's key
/// (moves with the row, seeds Note-On Rand Discrete).
#[derive(Clone, Copy, Debug)]
pub struct RowRt {
    pub gain: f32,
    pub exp: [f32; 2],
    pub signed: [bool; 2],
    pub key: u8,
    pub on: bool,
}

impl RowRt {
    pub(crate) fn new(key: usize) -> Self {
        Self {
            gain: 0.0,
            exp: [1.0; 2],
            signed: [false; 2],
            key: key as u8,
            on: false,
        }
    }

    /// The row as set, without gliding (idle readout, graphs).
    pub(crate) fn of(slot: &ModSlot, key: u8, signed: [bool; 2]) -> Self {
        Self {
            gain: slot.amount * slot.output,
            exp: [crv_exponent(slot.curve), crv_exponent(slot.aux_curve)],
            signed,
            key,
            on: true,
        }
    }
}

/// A row's reach around the knob (fractions of the knob): uni [0, d]; bi [-|d|/2, |d|/2]; a signed source
/// (pitch bend, MPE X, oscillator / filter output) swings -|d|..|d| uni and -|d|/2..|d|/2 bi. d = AMOUNT x OUTPUT.
pub fn row_span(slot: &ModSlot, signed: bool) -> (f32, f32) {
    let d = slot.amount * slot.output;
    if slot.bipolar {
        (-0.5 * d.abs(), 0.5 * d.abs())
    } else if signed {
        (-d.abs(), d.abs())
    } else {
        (d.min(0.0), d.max(0.0))
    }
}

/// A slot's modulation as a fraction of the destination knob: shaped source, polarity, gain (AMOUNT x OUTPUT),
/// aux. Uni: s x A; bi: (s - 0.5) x A; a signed source x = 2s - 1: x x A uni, x x A / 2 bi.
#[inline(always)]
pub(crate) fn slot_output(
    slot: &ModSlot,
    rt: &RowRt,
    src: f32,
    aux: Option<f32>,
    curves: &SlotCurves,
    slew: &mut [f32; 2],
    dt: f32,
) -> f32 {
    let signed = rt.signed[0];
    let s = shape_input(src, rt.exp[0], slot.bipolar || signed, &curves[0], &mut slew[0], dt);
    let mut val = if slot.bipolar {
        s - 0.5
    } else if signed {
        2.0 * s - 1.0
    } else {
        s
    } * rt.gain;
    if let Some(a) = aux {
        let asg = rt.signed[1];
        let a = shape_input(a, rt.exp[1], asg, &curves[1], &mut slew[1], dt);
        let a = if asg { a * 2.0 - 1.0 } else { a };
        val *= if slot.aux_invert { 1.0 - a } else { a };
    }
    val
}

/// 0 not a destination, 1 continuous, 2 button or selector.
pub fn dest_kind(id: u32) -> u32 {
    if !is_mod_dest(id) {
        0
    } else if fx_switch_spec(id).is_some()
        || eq_mod_spec(id) == Some(EqModSpec::Toggle)
        || matches!(id, 1360..=1399 if (id - 1360) % 4 == 3)
    {
        2
    } else {
        1
    }
}

/// Parameter id of a slot's field: 0..8 the slot params, 8 OUTPUT, 9 aux curve; `u32::MAX` out of range.
pub fn slot_field_id(slot: u32, field: u32) -> u32 {
    use crate::modulation as m;
    if slot as usize >= NUM_MOD_SLOTS {
        return u32::MAX;
    }
    let lo = slot < 32;
    match field {
        0..=7 => m::mod_slot_param_id(slot as usize, field),
        8 if lo => m::MOD_SLOT_OUTPUT_BASE + slot,
        8 => m::MOD_SLOT_OUTPUT_BASE_HI + slot - 32,
        9 if lo => m::MOD_SLOT_AUX_CURVE_BASE + slot,
        9 => m::MOD_SLOT_AUX_CURVE_BASE_HI + slot - 32,
        _ => u32::MAX,
    }
}

/// Destinations whose knob is centred (pan, fine, gain...): a new routing to them starts bipolar.
pub fn dest_centred(id: u32) -> bool {
    match id {
        4 | 164 | 177 | 402 | 3700..=3702 | crate::modulation::LFO_BUS_PARAM_BASE..=3479 => true,
        100..=159 => matches!((id - 100) % 20, 3..=5 | 8 | 17),
        200..=229 | 290..=297 => id % 10 == 6,
        500..=709 if matches!((id - 500) % 30, 3 | 8) => true,
        _ if crate::mod_dest::scope(id).is_some() => crate::mod_dest::centred(id),
        _ => {
            if let Some(s) = fx_mod_spec(id) {
                s.min < 0.0 && s.max > 0.0
            } else if let Some((lo, hi, _)) = crate::sidechain::mod_range(id) {
                lo < 0.0 && hi > 0.0
            } else if let Some(EqModSpec::Lin(lo, hi)) = eq_mod_spec(id) {
                lo < 0.0 && hi > 0.0
            } else {
                false
            }
        }
    }
}

/// Display order of sources: envelopes, LFOs, macros, then the rest by id.
pub fn source_rank(src: ModSource) -> u32 {
    const ORDER: [u8; 34] = [
        1, 2, 3, 14, 4, 5, 6, 7, 15, 16, 17, 18, 19, 20, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 8, 9, 10, 11, 21, 22,
        23, 24, 12, 13,
    ];
    let v = src as u8;
    ORDER.iter().position(|&o| o == v).map_or(100 + v as u32, |p| p as u32)
}

pub fn macro_source(m: usize) -> ModSource {
    ModSource::from_u8(if m < 4 { 8 + m as u8 } else { 17 + m as u8 })
}

pub fn lfo_source(l: usize) -> ModSource {
    ModSource::from_u8(if l < 4 { 4 + l as u8 } else { 11 + l as u8 })
}

/// Source ids stored in imported presets (0..=59) -> ours. 0 where there is no counterpart yet: Voice Mod 1/2 (56, 57,
/// set by a Voice panel this synth does not have). Expr Z is the note's pressure, the same value as poly aftertouch.
const LY: u8 = crate::modulation::LFO_Y_SOURCE_BASE;
const IMPORT_SOURCES: [u8; 60] = [
    0,
    25,
    1,
    2,
    3,
    14,
    4,
    5,
    6,
    7, // none, mod wheel, env 1-4, lfo 1-4
    15,
    16,
    17,
    18,
    19,
    20,
    12,
    13,
    26,
    51, // lfo 5-10, velocity, note, aftertouch, poly aftertouch
    59,
    28,
    29,
    31,
    32,
    8,
    9,
    10,
    11,
    21, // noise, rand 1-2, alt 1-2, macro 1-5
    22,
    23,
    24,
    27,
    52,
    53,
    51,
    33,
    34,
    LY, // macro 6-8, pitch bend, expr x/y/z, release velocity, fixed, lfo 1 y
    LY + 1,
    LY + 2,
    LY + 3,
    LY + 4,
    LY + 5,
    LY + 6,
    LY + 7,
    LY + 8,
    LY + 9,
    55, // lfo 2-10 y, osc a
    56,
    57,
    58,
    60,
    61,
    35,
    0,
    0,
    54,
    30, // osc b-c, sub, filter 1-2, active voices, voice mod 1-2, voice index, rand discrete
];

pub fn import_source(id: u32) -> ModSource {
    ModSource::from_u8(IMPORT_SOURCES.get(id as usize).copied().unwrap_or(0))
}

/// Every parameter of oscillator `o`, from the parameter table: the ids named after it (OSC A ...), except its
/// mixer channel, which the mixer owns. The same order for each oscillator, so a position maps across them.
pub fn osc_param_ids(o: usize) -> Vec<u32> {
    if o >= 3 {
        return Vec::new();
    }
    let prefix = format!("OSC {} ", (b'A' + o as u8) as char);
    let mixer = crate::mixer::MIX_PARAM_BASE..=crate::mixer::MIX_PARAM_END;
    crate::param_meta::param_table()
        .into_iter()
        .filter(|m| m.name.starts_with(&prefix) && !mixer.contains(&m.id))
        .map(|m| m.id)
        .collect()
}

/// OSC module "Copy" / "Copy (w/mods)": its parameters and the rows that modulate it, destinations as positions in
/// `osc_param_ids`.
#[derive(Clone, Default)]
pub struct OscClipboard {
    full: bool,
    vals: Vec<f32>,
    mods: Vec<(ModSlot, SlotCurves)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixError {
    Full,
    BadSource,
    BadDest,
    NoUnusedLfo,
    Empty,
    Locked,
}

impl MatrixError {
    pub fn code(self) -> i32 {
        match self {
            Self::Full => -1,
            Self::BadSource => -3,
            Self::BadDest => -4,
            Self::NoUnusedLfo => -5,
            Self::Empty => -6,
            Self::Locked => -7,
        }
    }
}

impl BassSynthEngine {
    /// A row is in use once it has a source or a destination.
    pub fn mod_slot_used(&self, s: usize) -> bool {
        self.params
            .mod_slots
            .get(s)
            .is_some_and(|m| m.source != ModSource::None || m.dest != 0)
    }

    pub fn mod_find(&self, src: ModSource, dest: u32) -> Option<usize> {
        if src == ModSource::None || dest == 0 {
            return None;
        }
        self.params
            .mod_slots
            .iter()
            .position(|m| m.source == src && m.dest == dest)
    }

    pub fn mod_free_slot(&self) -> Option<usize> {
        (0..NUM_MOD_SLOTS).find(|&s| !self.mod_slot_used(s))
    }

    /// Lock Matrix: the rows stay as they are through edits, preset changes and patch loads.
    pub fn set_mod_locked(&mut self, on: bool) {
        self.mod_locked = on;
    }

    pub fn mod_locked(&self) -> bool {
        self.mod_locked
    }

    fn unlocked(&self) -> Result<(), MatrixError> {
        if self.mod_locked {
            Err(MatrixError::Locked)
        } else {
            Ok(())
        }
    }

    /// Whether `src` reads -1..1 and rests at 0: pitch bend, MPE X, the oscillator and filter outputs, and MPE Y
    /// with the "MPE Expr Y acts bi-directional" preference.
    pub fn source_signed(&self, src: ModSource) -> bool {
        src.is_bipolar() || (self.expr_y_bipolar && src == ModSource::NoteExprY)
    }

    /// The row as the idle readout and the views evaluate it (no gliding).
    pub(crate) fn row_rt(&self, s: usize) -> RowRt {
        let m = &self.params.mod_slots[s];
        RowRt::of(
            m,
            self.mod_rt[s].key,
            [self.source_signed(m.source), self.source_signed(m.aux)],
        )
    }

    /// Per block: CRV exponents and signed flags; a row that has just been routed starts at its gain, an edit
    /// to AMOUNT or OUTPUT on a routed row glides there.
    pub(crate) fn mod_rows_begin(&mut self) {
        for s in 0..NUM_MOD_SLOTS {
            let m = self.params.mod_slots[s];
            let on = Self::routed(&m) && !m.bypass;
            let signed = [self.source_signed(m.source), self.source_signed(m.aux)];
            let rt = &mut self.mod_rt[s];
            rt.exp = [crv_exponent(m.curve), crv_exponent(m.aux_curve)];
            rt.signed = signed;
            if !(on && rt.on) {
                rt.gain = m.amount * m.output;
            }
            rt.on = on;
        }
    }

    /// Whether row `s` is evaluated this block: routed, not bypassed, and its gain (set or gliding) not zero.
    pub(crate) fn row_live(&self, s: usize) -> bool {
        let m = &self.params.mod_slots[s];
        let rt = &self.mod_rt[s];
        rt.on && ((m.amount * m.output).abs() >= ROW_LIVE_MIN || rt.gain.abs() >= ROW_LIVE_MIN)
    }

    /// Remove (X): the row returns to its defaults.
    pub fn mod_clear(&mut self, s: usize) {
        if s < NUM_MOD_SLOTS && !self.mod_locked {
            self.mod_write(s, ModSlot::default(), [ModCurve::default(); 2]);
        }
    }

    fn mod_write(&mut self, s: usize, slot: ModSlot, curves: SlotCurves) {
        crate::mod_dest::warm(slot.dest);
        self.params.mod_slots[s] = slot;
        self.mod_curves[s] = curves;
        self.mod_live[s] = 0.0;
    }

    /// Rows reordered: new row `i` is old row `from[i]`, with everything the audio path keeps for it (slew,
    /// FX smoothing, held EQ value, gliding gain, Discrete random key).
    fn mod_permute(&mut self, from: &[u8; NUM_MOD_SLOTS]) {
        fn take<T: Copy>(v: &mut [T; NUM_MOD_SLOTS], from: &[u8; NUM_MOD_SLOTS]) {
            let old = *v;
            for (d, &f) in v.iter_mut().zip(from) {
                *d = old[f as usize];
            }
        }
        take(&mut self.params.mod_slots, from);
        take(&mut self.mod_curves, from);
        take(&mut self.mod_live, from);
        take(&mut self.mod_rt, from);
        take(&mut self.fx_mod_raw, from);
        take(&mut self.fx_mod_smooth, from);
        take(&mut self.fx_mod_hand, from);
        take(&mut self.eq_mod_hold, from);
        take(&mut self.glob_slew, from);
        for v in &mut self.voices {
            take(&mut v.mod_slew, from);
        }
    }

    fn mod_new_row(&mut self, src: ModSource, dest: u32, amount: f32) -> Result<usize, MatrixError> {
        let s = self.mod_free_slot().ok_or(MatrixError::Full)?;
        let slot = ModSlot {
            amount: amount.clamp(-1.0, 1.0),
            ..ModSlot::to(src, dest, 0.0, false)
        };
        self.mod_write(s, slot, [ModCurve::default(); 2]);
        Ok(s)
    }

    fn check_route(src: ModSource, dest: u32) -> Result<(), MatrixError> {
        if src == ModSource::None {
            Err(MatrixError::BadSource)
        } else if !is_mod_dest(dest) {
            Err(MatrixError::BadDest)
        } else {
            Ok(())
        }
    }

    /// Knob drag: the depth of `src` on `dest`, creating the row in the first free slot (polarity as on a drop).
    /// Zero is a valid depth: the row and all its settings stay.
    pub fn mod_set_depth(&mut self, src: ModSource, dest: u32, depth: f32) -> Result<Option<usize>, MatrixError> {
        Self::check_route(src, dest)?;
        self.unlocked()?;
        let depth = if depth.is_finite() { depth.clamp(-1.0, 1.0) } else { 0.0 };
        match self.mod_find(src, dest) {
            Some(s) => {
                self.params.mod_slots[s].amount = depth;
                Ok(Some(s))
            }
            None => {
                let s = self.mod_new_row(src, dest, depth)?;
                self.params.mod_slots[s].bipolar = dest_centred(dest);
                Ok(Some(s))
            }
        }
    }

    /// Dropping a source on a control: a new row starts at 50 %, bipolar on centred controls; an existing row is
    /// kept. With "Limit Mod depth on drop" the depth stops where a full source reaches the end of the knob.
    pub fn mod_assign(&mut self, src: ModSource, dest: u32) -> Result<usize, MatrixError> {
        Self::check_route(src, dest)?;
        self.unlocked()?;
        if let Some(s) = self.mod_find(src, dest) {
            return Ok(s);
        }
        let bipolar = dest_centred(dest);
        let depth = if self.limit_drop_depth {
            self.drop_depth(dest, bipolar)
        } else {
            DEFAULT_DEPTH
        };
        let s = self.mod_new_row(src, dest, depth)?;
        self.params.mod_slots[s].bipolar = bipolar;
        Ok(s)
    }

    /// Depth a drop gets with "Limit Mod depth on drop": uni stops at the top of the knob (LEVEL at 75 % gets 25 %),
    /// bi at the nearer end; never above the default.
    fn drop_depth(&self, dest: u32, bipolar: bool) -> f32 {
        let Some(m) = crate::param_meta::param_table().into_iter().find(|m| m.id == dest) else {
            return DEFAULT_DEPTH;
        };
        let v = self.get_param(dest);
        let env_time = matches!(dest, 200..=229 | 290..=297) && crate::envelope::STAGE_FIELDS.contains(&(dest % 10));
        let k = if env_time {
            crate::envelope::ms_to_knob(v)
        } else if m.log && m.min > 0.0 && v > 0.0 {
            (v / m.min).ln() / (m.max / m.min).ln()
        } else {
            (v - m.min) / (m.max - m.min)
        };
        let k = if k.is_finite() { k.clamp(0.0, 1.0) } else { 0.0 };
        let room = if bipolar { 2.0 * k.min(1.0 - k) } else { 1.0 - k };
        room.min(DEFAULT_DEPTH)
    }

    /// Drag handle: the row at `from` moves to `to`, the rows between shift by one.
    pub fn mod_move(&mut self, from: usize, to: usize) -> bool {
        if from >= NUM_MOD_SLOTS || to >= NUM_MOD_SLOTS || self.mod_locked {
            return false;
        }
        let mut order: [u8; NUM_MOD_SLOTS] = core::array::from_fn(|i| i as u8);
        let (a, b) = (from.min(to), from.max(to));
        if from < to {
            order[a..=b].rotate_left(1);
        } else {
            order[a..=b].rotate_right(1);
        }
        self.mod_permute(&order);
        true
    }

    /// Matrix menu "Sort by Source / Destination": used rows packed to the top in that order.
    pub fn mod_sort(&mut self, by_dest: bool) {
        if self.mod_locked {
            return;
        }
        let mut order = [0u8; NUM_MOD_SLOTS];
        let mut n = 0;
        for s in (0..NUM_MOD_SLOTS).filter(|&s| self.mod_slot_used(s)) {
            order[n] = s as u8;
            n += 1;
        }
        let key = |s: &u8| {
            let m = &self.params.mod_slots[*s as usize];
            let (a, b) = (source_rank(m.source), m.dest);
            if by_dest {
                (b, a)
            } else {
                (a, b)
            }
        };
        order[..n].sort_by_key(key);
        let mut k = n;
        for s in (0..NUM_MOD_SLOTS).filter(|&s| !self.mod_slot_used(s)) {
            order[k] = s as u8;
            k += 1;
        }
        self.mod_permute(&order);
        for s in n..NUM_MOD_SLOTS {
            self.mod_write(s, ModSlot::default(), [ModCurve::default(); 2]);
        }
    }

    /// Matrix menu "Create Vibrato": the first LFO no row uses as its source -> Pitch, scaled by the Mod Wheel.
    /// Returns (slot, lfo index).
    pub fn mod_vibrato(&mut self) -> Result<(usize, usize), MatrixError> {
        self.unlocked()?;
        let s = self.mod_free_slot().ok_or(MatrixError::Full)?;
        let l = (0..NUM_LFOS)
            .find(|&l| !self.params.mod_slots.iter().any(|m| m.source == lfo_source(l)))
            .ok_or(MatrixError::NoUnusedLfo)?;
        let slot = ModSlot {
            aux: ModSource::ModWheel,
            ..ModSlot::to(lfo_source(l), 4, VIBRATO_DEPTH, true)
        };
        self.mod_write(s, slot, [ModCurve::default(); 2]);
        Ok((s, l))
    }

    /// Matrix menu "Apply and Delete Macros": each control a macro row drives takes that row's present offset
    /// into its knob, along the knob's law; then every row whose source is a macro is removed. Returns how many.
    pub fn mod_apply_macros(&mut self) -> Result<usize, MatrixError> {
        self.unlocked()?;
        let mut cur = [0.0; NUM_MOD_SLOTS];
        self.mod_idle_values(&mut cur);
        let is_macro = |m: &ModSlot| matches!(m.source.kind(), SourceKind::Macro(_));
        let mut off: Vec<(u32, f32)> = Vec::new();
        for (m, v) in self.params.mod_slots.iter().zip(cur) {
            if !Self::routed(m) || !is_macro(m) || m.bypass {
                continue;
            }
            match off.iter_mut().find(|(d, _)| *d == m.dest) {
                Some((_, o)) => *o += v,
                None => off.push((m.dest, v)),
            }
        }
        for (dest, o) in off {
            let Some(meta) = param_meta::meta(dest) else { continue };
            let mut v = crate::mod_dest::offset(meta, self.get_param(dest), o);
            if meta.kind != param_meta::Kind::Float && meta.step > 0.0 {
                v = meta.min + ((v - meta.min) / meta.step).round() * meta.step;
            }
            self.set_param(dest, v);
        }
        let mut n = 0;
        for s in 0..NUM_MOD_SLOTS {
            if Self::routed(&self.params.mod_slots[s]) && is_macro(&self.params.mod_slots[s]) {
                self.mod_write(s, ModSlot::default(), [ModCurve::default(); 2]);
                n += 1;
            }
        }
        Ok(n)
    }

    /// Whether a row uses the mod wheel as its source or aux, bypassed or not. Without one the wheel plays its
    /// default route, Filter 1 cutoff up, which is no row: it never shows in the matrix or a saved patch.
    pub fn wheel_routed(&self) -> bool {
        self.params
            .mod_slots
            .iter()
            .any(|m| Self::routed(m) && (m.source == ModSource::ModWheel || m.aux == ModSource::ModWheel))
    }

    fn routed(m: &ModSlot) -> bool {
        m.source != ModSource::None && m.dest != 0
    }

    /// Destination count per source id (the badges on the source tiles).
    pub fn mod_source_counts(&self, dst: &mut [f32]) -> usize {
        let n = dst.len().min(NUM_MOD_SOURCES);
        dst[..n].fill(0.0);
        for m in self.params.mod_slots.iter().filter(|m| Self::routed(m)) {
            if let Some(c) = dst.get_mut(m.source as usize) {
                *c += 1.0;
            }
        }
        n
    }

    fn mod_rows(&self, dst: &mut [f32], pick: impl Fn(&ModSlot) -> Option<f32>) -> usize {
        let mut n = 0;
        for (s, m) in self.params.mod_slots.iter().enumerate() {
            let Some(other) = pick(m) else { continue };
            if dst.len() < (n + 1) * MOD_ROW_STRIDE {
                break;
            }
            dst[n * MOD_ROW_STRIDE..(n + 1) * MOD_ROW_STRIDE].copy_from_slice(&[
                s as f32,
                other,
                if m.bypass { 1.0 } else { 0.0 },
                m.amount,
            ]);
            n += 1;
        }
        n
    }

    /// Rows a source drives: [slot, destination, bypassed, amount] (tooltip, "Bypass: <dest>" menu).
    pub fn mod_source_rows(&self, src: ModSource, dst: &mut [f32]) -> usize {
        self.mod_rows(dst, |m| (Self::routed(m) && m.source == src).then_some(m.dest as f32))
    }

    /// Rows that modulate a destination: [slot, source, bypassed, amount] (the control context menu).
    pub fn mod_dest_rows(&self, dest: u32, dst: &mut [f32]) -> usize {
        self.mod_rows(dst, |m| {
            (Self::routed(m) && m.dest == dest).then_some(m.source as u8 as f32)
        })
    }

    fn mod_each(&mut self, pick: impl Fn(&ModSlot) -> bool, mut f: impl FnMut(&mut Self, usize)) -> usize {
        if self.mod_locked {
            return 0;
        }
        let mut n = 0;
        for s in 0..NUM_MOD_SLOTS {
            if Self::routed(&self.params.mod_slots[s]) && pick(&self.params.mod_slots[s]) {
                f(self, s);
                n += 1;
            }
        }
        n
    }

    /// "Bypass All Destinations" of a source tile.
    pub fn mod_source_bypass(&mut self, src: ModSource, on: bool) -> usize {
        self.mod_each(|m| m.source == src, |e, s| e.params.mod_slots[s].bypass = on)
    }

    /// "Bypass: <destination>" in a source tile's menu: the row from `src` into `dest`.
    pub fn mod_route_bypass(&mut self, src: ModSource, dest: u32, on: bool) -> usize {
        self.mod_each(
            |m| m.source == src && m.dest == dest,
            |e, s| e.params.mod_slots[s].bypass = on,
        )
    }

    /// "Remove All Destinations" of a source tile.
    pub fn mod_source_remove(&mut self, src: ModSource) -> usize {
        self.mod_each(|m| m.source == src, |e, s| e.mod_clear(s))
    }

    /// "Bypass Modulator" on a control: every row into it.
    pub fn mod_dest_bypass(&mut self, dest: u32, on: bool) -> usize {
        self.mod_each(|m| m.dest == dest, |e, s| e.params.mod_slots[s].bypass = on)
    }

    /// "Remove All Modulators" on a control.
    pub fn mod_dest_remove(&mut self, dest: u32) -> usize {
        self.mod_each(|m| m.dest == dest, |e, s| e.mod_clear(s))
    }

    /// Dragging one macro onto another swaps their knobs and every row that reads or drives them.
    pub fn macro_swap(&mut self, a: usize, b: usize) -> bool {
        if a >= crate::modulation::NUM_MACROS || b >= crate::modulation::NUM_MACROS || a == b || self.mod_locked {
            return false;
        }
        let (sa, sb) = (macro_source(a), macro_source(b));
        let (da, db) = (10 + a as u32, 10 + b as u32);
        let swap_src = |s: ModSource| {
            if s == sa {
                sb
            } else if s == sb {
                sa
            } else {
                s
            }
        };
        for m in &mut self.params.mod_slots {
            m.source = swap_src(m.source);
            m.aux = swap_src(m.aux);
            m.dest = if m.dest == da {
                db
            } else if m.dest == db {
                da
            } else {
                m.dest
            };
        }
        self.params.macros.swap(a, b);
        true
    }

    /// OSC "Init Module" drops the rows that modulate it.
    pub fn osc_mods_clear(&mut self, o: usize) -> usize {
        let ids = osc_param_ids(o);
        self.mod_each(|m| ids.contains(&m.dest), |e, s| e.mod_clear(s))
    }

    /// OSC "Copy" / "Copy (w/mods)".
    pub fn osc_copy(&mut self, o: usize, with_mods: bool) {
        let ids = osc_param_ids(o);
        if ids.is_empty() {
            return;
        }
        let mut clip = OscClipboard {
            full: true,
            vals: ids.iter().map(|&id| self.get_param(id)).collect(),
            mods: Vec::new(),
        };
        if with_mods {
            for (s, m) in self.params.mod_slots.iter().enumerate() {
                if let Some(k) = ids.iter().position(|&id| id == m.dest).filter(|_| Self::routed(m)) {
                    clip.mods.push((ModSlot { dest: k as u32, ..*m }, self.mod_curves[s]));
                }
            }
        }
        self.osc_clip = clip;
    }

    pub fn osc_clip_full(&self) -> bool {
        self.osc_clip.full
    }

    /// OSC "Paste": every parameter but the enable, then the copied rows into free slots. Returns the rows placed.
    pub fn osc_paste(&mut self, o: usize) -> Result<usize, MatrixError> {
        let ids = osc_param_ids(o);
        if !self.osc_clip.full || ids.len() != self.osc_clip.vals.len() {
            return Err(MatrixError::Empty);
        }
        let clip = core::mem::take(&mut self.osc_clip);
        let enable = 100 + o as u32 * OSC_FIELDS;
        for (&id, &v) in ids.iter().zip(&clip.vals) {
            if id != enable {
                self.set_param(id, v);
            }
        }
        let mut placed = 0;
        if !self.mod_locked {
            for &(row, curves) in &clip.mods {
                let Some(s) = self.mod_free_slot() else { break };
                self.mod_write(
                    s,
                    ModSlot {
                        dest: ids[row.dest as usize],
                        ..row
                    },
                    curves,
                );
                placed += 1;
            }
        }
        self.osc_clip = clip;
        Ok(placed)
    }

    pub fn mod_curve_blob(&self, slot: usize, aux: bool, dst: &mut [f32]) -> usize {
        self.mod_curves.get(slot).map_or(0, |c| c[aux as usize].write_blob(dst))
    }

    pub fn set_mod_curve_blob(&mut self, slot: usize, aux: bool, src: &[f32]) -> bool {
        if self.mod_locked {
            return false;
        }
        match (self.mod_curves.get_mut(slot), ModCurve::from_blob(src)) {
            (Some(c), Some(g)) => {
                c[aux as usize] = g;
                true
            }
            _ => false,
        }
    }

    /// Patch line `MC<slot>=...` (source curve) or `MA<slot>=...` (aux curve).
    pub(crate) fn import_mod_curve_line(&mut self, key: &str, text: &str) {
        if self.mod_locked {
            return;
        }
        let key = key.trim();
        let aux = match key.as_bytes().first() {
            Some(b'C') => false,
            Some(b'A') => true,
            _ => return,
        };
        if let (Ok(s), Some(c)) = (key[1..].parse::<usize>(), ModCurve::from_text(text)) {
            if let Some(pair) = self.mod_curves.get_mut(s) {
                pair[aux as usize] = c;
            }
        }
    }

    /// OUT column: the slot's output over its source range 0..1 (aux taken as full), in knob fractions.
    pub fn mod_out_graph(&self, slot: usize, dst: &mut [f32]) -> usize {
        let Some(m) = self.params.mod_slots.get(slot) else {
            return 0;
        };
        let n = dst.len();
        for (i, y) in dst.iter_mut().enumerate() {
            let x = i as f32 / (n.max(2) - 1) as f32;
            *y = slot_output(
                m,
                &self.row_rt(slot),
                x,
                None,
                &self.mod_curves[slot],
                &mut [f32::NAN; 2],
                0.0,
            );
        }
        n
    }

    /// CRV column: the source (or aux) transfer curve over 0..1.
    pub fn mod_curve_graph(&self, slot: usize, aux: bool, dst: &mut [f32]) -> usize {
        let Some(m) = self.params.mod_slots.get(slot) else {
            return 0;
        };
        let (crv, bip) = if aux {
            (m.aux_curve, self.source_signed(m.aux))
        } else {
            (m.curve, m.bipolar || self.source_signed(m.source))
        };
        let curve = &self.mod_curves[slot][aux as usize];
        let n = dst.len();
        for (i, y) in dst.iter_mut().enumerate() {
            let x = i as f32 / (n.max(2) - 1) as f32;
            let mut fresh = f32::NAN;
            *y = shape_input(x, crv_exponent(crv), bip, curve, &mut fresh, 0.0);
        }
        n
    }

    /// Value of each slot with no voice playing: only the global sources move.
    fn mod_idle_values(&self, dst: &mut [f32; NUM_MOD_SLOTS]) {
        let envs = [0.0; NUM_ENVS];
        let lfos: [f32; NUM_LFOS] = core::array::from_fn(|i| self.mono_lfos[i].value);
        let lfos_y: [f32; NUM_LFOS] = core::array::from_fn(|i| self.mono_lfos[i].y_out);
        let c = SourceCtx {
            envs: &envs,
            lfos: &lfos,
            lfos_y: &lfos_y,
            macros: &self.params.macros,
            velocity: 0.0,
            note_norm: 0.0,
            mod_wheel: self.params.mod_wheel(),
            aftertouch: self.params.aftertouch(),
            pitch_bend: 0.5 + 0.5 * self.pitch_wheel.clamp(-1.0, 1.0),
            note_rand: [0.0; 2],
            rand_seed: 0,
            note_alt: 0.0,
            release_velocity: 0.0,
            active_voices: 0.0,
            eq: &self.eq.mod_src,
            poly_at: 0.0,
            note_expr: [0.5, 0.0],
            voice_index: 0.0,
            follow: [0.5; crate::modulation::NUM_FOLLOW_SOURCES],
            since_on: f32::INFINITY,
            beat_s: 60.0 / self.params.bpm.clamp(20.0, 999.0),
        };
        for (s, (m, v)) in self.params.mod_slots.iter().zip(dst.iter_mut()).enumerate() {
            let rt = self.row_rt(s);
            let aux = (m.aux != ModSource::None).then(|| crate::source_value(m.aux, &c, rt.key));
            *v = slot_output(
                m,
                &rt,
                crate::source_value(m.source, &c, rt.key),
                aux,
                &self.mod_curves[s],
                &mut [f32::NAN; 2],
                0.0,
            );
        }
    }

    /// Each slot's value now: on the newest voice, or with no note playing what the global sources give.
    fn mod_current(&self) -> [f32; NUM_MOD_SLOTS] {
        let mut cur = self.mod_live;
        if !self.voices.iter().any(|v| v.active) {
            self.mod_idle_values(&mut cur);
        }
        cur
    }

    /// Sum of the live rows into `dest`, in knob fractions (with no note: from the global sources).
    pub fn mod_dest_value(&self, dest: u32) -> f32 {
        let cur = self.mod_current();
        self.params
            .mod_slots
            .iter()
            .zip(cur)
            .filter(|(m, _)| Self::routed(m) && !m.bypass && m.dest == dest)
            .map(|(_, v)| v)
            .sum()
    }

    /// Knob rings: one entry per modulated control (see `MOD_VIEW_STRIDE`). Low / high is the summed reach of
    /// its rows (`row_span`); current their value on the newest voice. While no note plays, current sums the rows
    /// on engine-wide sources only, NaN when the control has none. Rows at zero keep their entry, inactive.
    pub fn mod_view(&self, dst: &mut [f32]) -> usize {
        if dst.len() < MOD_VIEW_LEN {
            return 0;
        }
        let playing = self.voices.iter().any(|v| v.active);
        let cur = self.mod_current();
        let global = if playing {
            [true; NUM_MOD_SLOTS]
        } else {
            self.global_slots()
        };
        let mut n = 0;
        for (s, m) in self.params.mod_slots.iter().enumerate() {
            if !Self::routed(m) {
                continue;
            }
            let e = (0..n)
                .find(|&k| dst[1 + k * MOD_VIEW_STRIDE] == m.dest as f32)
                .unwrap_or_else(|| {
                    dst[1 + n * MOD_VIEW_STRIDE..1 + (n + 1) * MOD_VIEW_STRIDE].copy_from_slice(&[
                        m.dest as f32,
                        0.0,
                        0.0,
                        if playing { 0.0 } else { f32::NAN },
                        m.source as u8 as f32,
                        0.0,
                    ]);
                    n += 1;
                    n - 1
                });
            let o = 1 + e * MOD_VIEW_STRIDE;
            if dst[o + 4] != m.source as u8 as f32 {
                dst[o + 4] = -1.0;
            }
            if m.bypass || (m.amount * m.output).abs() < ROW_LIVE_MIN {
                continue;
            }
            let (lo, hi) = row_span(m, self.source_signed(m.source));
            dst[o + 1] += lo;
            dst[o + 2] += hi;
            if global[s] {
                let c = &mut dst[o + 3];
                *c = if c.is_nan() { cur[s] } else { *c + cur[s] };
            }
            dst[o + 5] = 1.0;
        }
        dst[0] = n as f32;
        1 + n * MOD_VIEW_STRIDE
    }

    /// One entry per routed row (see `KNOB_ROUTE_STRIDE`), for the halo of the selected source tab `sel`.
    /// Low / high are the row's reach from the knob position before clamping (`row_span`); depth is AMOUNT x OUTPUT.
    pub fn mod_knob_view(&self, sel: ModSource, dst: &mut [f32]) -> usize {
        let mut n = 0;
        for (s, m) in self.params.mod_slots.iter().enumerate() {
            if !Self::routed(m) || dst.len() < (n + 1) * KNOB_ROUTE_STRIDE {
                continue;
            }
            let d = m.amount * m.output;
            let (lo, hi) = row_span(m, self.source_signed(m.source));
            let flags = m.bypass as u32
                | ((d < 0.0) as u32) << 1
                | ((m.source == sel) as u32) << 2
                | ((m.aux != ModSource::None) as u32) << 3;
            let others = self
                .params
                .mod_slots
                .iter()
                .enumerate()
                .filter(|&(k, o)| k != s && Self::routed(o) && o.dest == m.dest && o.source != m.source)
                .count();
            let o = n * KNOB_ROUTE_STRIDE;
            dst[o..o + KNOB_ROUTE_STRIDE].copy_from_slice(&[
                m.dest as f32,
                s as f32,
                m.source as u8 as f32,
                d,
                (lo < 0.0 && hi > 0.0) as u8 as f32,
                lo,
                hi,
                flags as f32,
                others as f32,
            ]);
            n += 1;
        }
        n
    }

    /// Per-note expression from MIDI / MPE: 0 pressure (poly aftertouch, 0..1), 1 X (per-note bend, -1..1),
    /// 2 Y (slide, 0..1). Applies to every sounding voice of `note`.
    pub fn set_note_expression(&mut self, note: u8, kind: u32, v: f32) {
        let v = if v.is_finite() { v } else { 0.0 };
        for voice in self.voices.iter_mut().filter(|x| x.active && x.note == note) {
            match kind {
                0 => voice.poly_at = v.clamp(0.0, 1.0),
                1 => voice.note_expr[0] = 0.5 + 0.5 * v.clamp(-1.0, 1.0),
                2 => voice.note_expr[1] = v.clamp(0.0, 1.0),
                _ => {}
            }
        }
    }
}

impl BassSynthEngine {
    /// Depth a source dropped on `dest` starts at; the depth handle resets to it.
    pub fn mod_drop_depth(&self, dest: u32) -> f32 {
        if self.limit_drop_depth {
            self.drop_depth(dest, dest_centred(dest))
        } else {
            DEFAULT_DEPTH
        }
    }
}

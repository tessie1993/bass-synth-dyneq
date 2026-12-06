//! Modulation matrix: slot shaping (CRV, editable curves with RISE/FALL slew), the editing ops behind the
//! matrix page, knob drag-and-drop and context menus, and the views the UI draws (knob rings, OUT and CRV graphs).

use crate::dynamic_eq::{eq_mod_spec, EqModSpec};
use crate::fx::{fx_mod_spec, fx_switch_spec};
use crate::modulation::{bend_segment, is_mod_dest, ModSlot, ModSource, NUM_ENVS, NUM_LFOS, NUM_MOD_SLOTS, NUM_MOD_SOURCES};
use crate::{BassSynthEngine, SourceCtx};

pub const MOD_CURVE_POINTS: usize = 16;
/// Curve transport: [on, rise ms, fall ms, link, delay, delay sync, point count, then x, y, tension per point].
pub const MOD_CURVE_HEAD: usize = 7;
pub const MOD_CURVE_BLOB_LEN: usize = MOD_CURVE_HEAD + 3 * MOD_CURVE_POINTS;
pub const MOD_SLEW_MAX_MS: f32 = 10_000.0;
/// Slot DELAY limits: milliseconds, or beats with BPM sync.
pub const MOD_DELAY_MAX_MS: f32 = 10_000.0;
pub const MOD_DELAY_MAX_BEATS: f32 = 16.0;
/// Mean absolute level of a full-scale sine maps to 1.
pub const FOLLOW_GAIN: f32 = core::f32::consts::FRAC_PI_2;
/// Knob ring entry: [param id, low, high, current (fractions of the knob from its value), source (-1 mixed), active].
pub const MOD_VIEW_STRIDE: usize = 6;
pub const MOD_VIEW_LEN: usize = 1 + NUM_MOD_SLOTS * MOD_VIEW_STRIDE;
/// Rows listed per source or destination: [slot, other end, bypassed, amount].
pub const MOD_ROW_STRIDE: usize = 4;
/// Knob halo per routed row: [dest, slot, source, depth, bipolar, low, high, flags, other sources on the dest];
/// flags: 1 bypassed, 2 negative depth, 4 the selected source, 8 has an aux source.
pub const KNOB_ROUTE_STRIDE: usize = 9;
pub const OSC_FIELDS: u32 = 20;
/// Smallest amount that counts as a routing (the knob drag clears below it).
pub const MIN_DEPTH: f32 = 0.01;
pub const DEFAULT_DEPTH: f32 = 0.5;
const VIBRATO_DEPTH: f32 = 0.04;

pub type SlotCurves = [ModCurve; 2];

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
        let mut g = Self { on: false, rise_ms: 0.0, fall_ms: 0.0, link: false, delay: 0.0, delay_sync: false, n: 2, x: [0.0; MOD_CURVE_POINTS], y: [0.0; MOD_CURVE_POINTS], c: [0.0; MOD_CURVE_POINTS] };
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
        let t = if w > 1e-9 { ((p - self.x[i]) / w).clamp(0.0, 1.0) } else { 1.0 };
        self.y[i] + (self.y[i + 1] - self.y[i]) * bend_segment(t, self.c[i])
    }

    #[inline(always)]
    pub fn slews(&self) -> bool {
        self.on && (self.rise_ms > 0.0 || self.fall() > 0.0)
    }

    #[inline(always)]
    pub fn fall(&self) -> f32 {
        if self.link { self.rise_ms } else { self.fall_ms }
    }

    /// Seconds from note-on before the slot outputs anything.
    #[inline(always)]
    pub fn delay_secs(&self, beat_s: f32) -> f32 {
        if self.delay_sync { self.delay * beat_s } else { self.delay * 0.001 }
    }

    fn set_slew(&mut self, rise: f32, fall: f32) {
        let ms = |v: f32| if v.is_finite() { v.clamp(0.0, MOD_SLEW_MAX_MS) } else { 0.0 };
        self.rise_ms = ms(rise);
        self.fall_ms = ms(fall);
    }

    fn set_timing(&mut self, link: f32, delay: f32, sync: f32) {
        self.link = link >= 0.5;
        self.delay_sync = sync >= 0.5;
        let max = if self.delay_sync { MOD_DELAY_MAX_BEATS } else { MOD_DELAY_MAX_MS };
        self.delay = if delay.is_finite() { delay.clamp(0.0, max) } else { 0.0 };
    }

    pub fn write_blob(&self, dst: &mut [f32]) -> usize {
        let n = self.len();
        let len = MOD_CURVE_HEAD + 3 * n;
        if dst.len() < len {
            return 0;
        }
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        dst[..MOD_CURVE_HEAD].copy_from_slice(&[b(self.on), self.rise_ms, self.fall_ms, b(self.link), self.delay, b(self.delay_sync), n as f32]);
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
        let _ = write!(out, "{},{},{},{},{},{}", self.on as u8, self.rise_ms, self.fall_ms, self.link as u8, self.delay, self.delay_sync as u8);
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
            pts[n] = (v.next()?.ok()?, v.next()?.ok()?, v.next().and_then(Result::ok).unwrap_or(0.0));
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

/// CRV knob: 0 is linear, +/-1 bend towards the top / bottom. A bipolar slot bends both halves away from the
/// centre, so the knob position stays the middle of the swing.
#[inline(always)]
pub fn power_shape(x: f32, crv: f32, bipolar: bool) -> f32 {
    if crv == 0.0 {
        return x;
    }
    let x = x.clamp(0.0, 1.0);
    let p = 4.0_f32.powf(-crv);
    if bipolar {
        let b = 2.0 * x - 1.0;
        0.5 + 0.5 * b.signum() * b.abs().powf(p)
    } else {
        x.powf(p)
    }
}

/// Source value after CRV or the editable curve, then RISE/FALL (full scale per `ms`). `slew` holds the last
/// output; NaN starts it at the input.
#[inline(always)]
fn shape_input(x: f32, crv: f32, bipolar: bool, curve: &ModCurve, slew: &mut f32, dt: f32) -> f32 {
    if !curve.on {
        return power_shape(x, crv, bipolar);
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

/// Whether a row swings both ways: its uni/bi switch, or a source that is -1..1 whatever the switch (pitch bend).
#[inline(always)]
pub fn row_bipolar(slot: &ModSlot) -> bool {
    slot.bipolar || slot.source.is_bipolar()
}

/// A slot's modulation as a fraction of the destination knob: shaped source, polarity, amount, aux, output.
#[inline(always)]
pub(crate) fn slot_output(slot: &ModSlot, src: f32, aux: Option<f32>, curves: &SlotCurves, slew: &mut [f32; 2], dt: f32) -> f32 {
    let bi = row_bipolar(slot);
    let s = shape_input(src, slot.curve, bi, &curves[0], &mut slew[0], dt);
    let mut val = if bi { (s * 2.0 - 1.0) * slot.amount } else { s * slot.amount };
    if let Some(a) = aux {
        let abi = slot.aux.is_bipolar();
        let a = shape_input(a, slot.aux_curve, abi, &curves[1], &mut slew[1], dt);
        let a = if abi { a * 2.0 - 1.0 } else { a };
        val *= if slot.aux_invert { 1.0 - a } else { a };
    }
    val * slot.output
}

/// 0 not a destination, 1 continuous, 2 button or selector.
pub fn dest_kind(id: u32) -> u32 {
    if !is_mod_dest(id) {
        0
    } else if fx_switch_spec(id).is_some() || eq_mod_spec(id) == Some(EqModSpec::Toggle) {
        2
    } else {
        1
    }
}

/// Destinations whose knob is centred (pan, fine, gain...): a new routing to them starts bipolar.
pub fn dest_centred(id: u32) -> bool {
    match id {
        4 | 164 | 402 | 3700..=3702 | crate::modulation::LFO_BUS_PARAM_BASE..=3479 => true,
        100..=159 => matches!((id - 100) % 20, 5 | 17),
        200..=229 | 290..=297 => id % 10 == 6,
        500..=709 if matches!((id - 500) % 30, 3 | 8) => true,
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
        1, 2, 3, 14, 4, 5, 6, 7, 15, 16, 17, 18, 19, 20, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 8, 9, 10, 11, 21, 22, 23, 24, 12,
        13,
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

/// Source ids stored in Serum 2 presets (0..=59) -> ours. 0 where there is no counterpart yet: Voice Mod 1/2 (56, 57,
/// set by a Voice panel this synth does not have). Expr Z is the note's pressure, the same value as poly aftertouch.
const LY: u8 = crate::modulation::LFO_Y_SOURCE_BASE;
const SERUM_SOURCES: [u8; 60] = [
    0, 25, 1, 2, 3, 14, 4, 5, 6, 7, // none, mod wheel, env 1-4, lfo 1-4
    15, 16, 17, 18, 19, 20, 12, 13, 26, 51, // lfo 5-10, velocity, note, aftertouch, poly aftertouch
    59, 28, 29, 31, 32, 8, 9, 10, 11, 21, // noise, rand 1-2, alt 1-2, macro 1-5
    22, 23, 24, 27, 52, 53, 51, 33, 34, LY, // macro 6-8, pitch bend, expr x/y/z, release velocity, fixed, lfo 1 y
    LY + 1, LY + 2, LY + 3, LY + 4, LY + 5, LY + 6, LY + 7, LY + 8, LY + 9, 55, // lfo 2-10 y, osc a
    56, 57, 58, 60, 61, 35, 0, 0, 54, 30, // osc b-c, sub, filter 1-2, active voices, voice mod 1-2, voice index, rand discrete
];

pub fn serum_source(id: u32) -> ModSource {
    ModSource::from_u8(SERUM_SOURCES.get(id as usize).copied().unwrap_or(0))
}

fn osc_dest_range(o: usize) -> core::ops::RangeInclusive<u32> {
    let base = 100 + o as u32 * OSC_FIELDS;
    base..=base + OSC_FIELDS - 1
}

/// OSC module "Copy" / "Copy (w/mods)": its parameters and the rows that modulate it (destinations as offsets).
#[derive(Clone, Copy)]
pub struct OscClipboard {
    full: bool,
    vals: [f32; OSC_FIELDS as usize],
    mods: [(ModSlot, SlotCurves); NUM_MOD_SLOTS],
    n_mods: usize,
}

impl Default for OscClipboard {
    fn default() -> Self {
        Self { full: false, vals: [0.0; OSC_FIELDS as usize], mods: [(ModSlot::default(), [ModCurve::default(); 2]); NUM_MOD_SLOTS], n_mods: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixError {
    Full,
    BadSource,
    BadDest,
    NoUnusedLfo,
    Empty,
}

impl MatrixError {
    pub fn code(self) -> i32 {
        match self {
            Self::Full => -1,
            Self::BadSource => -3,
            Self::BadDest => -4,
            Self::NoUnusedLfo => -5,
            Self::Empty => -6,
        }
    }
}

impl BassSynthEngine {
    /// A row is in use once it has a source or a destination.
    pub fn mod_slot_used(&self, s: usize) -> bool {
        self.mod_slots.get(s).is_some_and(|m| m.source != ModSource::None || m.dest != 0)
    }

    pub fn mod_find(&self, src: ModSource, dest: u32) -> Option<usize> {
        if src == ModSource::None || dest == 0 {
            return None;
        }
        self.mod_slots.iter().position(|m| m.source == src && m.dest == dest)
    }

    pub fn mod_free_slot(&self) -> Option<usize> {
        (0..NUM_MOD_SLOTS).find(|&s| !self.mod_slot_used(s))
    }

    /// Remove (X): the row returns to its defaults.
    pub fn mod_clear(&mut self, s: usize) {
        if s < NUM_MOD_SLOTS {
            self.mod_write(s, ModSlot::default(), [ModCurve::default(); 2]);
        }
    }

    fn mod_write(&mut self, s: usize, slot: ModSlot, curves: SlotCurves) {
        self.mod_slots[s] = slot;
        self.mod_curves[s] = curves;
        self.mod_live[s] = 0.0;
    }

    fn mod_new_row(&mut self, src: ModSource, dest: u32, amount: f32) -> Result<usize, MatrixError> {
        let s = self.mod_free_slot().ok_or(MatrixError::Full)?;
        let slot = ModSlot { amount: amount.clamp(-1.0, 1.0), ..ModSlot::to(src, dest, 0.0, false) };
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

    /// Knob drag: the depth of `src` on `dest`, creating the row in the first free slot; a depth under 1% removes it.
    /// Ok(None) when the row was removed or never existed.
    pub fn mod_set_depth(&mut self, src: ModSource, dest: u32, depth: f32) -> Result<Option<usize>, MatrixError> {
        Self::check_route(src, dest)?;
        let found = self.mod_find(src, dest);
        if depth.abs() < MIN_DEPTH || !depth.is_finite() {
            if let Some(s) = found {
                self.mod_clear(s);
            }
            return Ok(None);
        }
        match found {
            Some(s) => {
                self.mod_slots[s].amount = depth.clamp(-1.0, 1.0);
                Ok(Some(s))
            }
            None => self.mod_new_row(src, dest, depth).map(Some),
        }
    }

    /// Dropping a source on a control: a new row starts at 50 %, bipolar on centred controls; an existing row is kept.
    pub fn mod_assign(&mut self, src: ModSource, dest: u32) -> Result<usize, MatrixError> {
        Self::check_route(src, dest)?;
        if let Some(s) = self.mod_find(src, dest) {
            if self.mod_slots[s].amount.abs() < MIN_DEPTH {
                self.mod_slots[s].amount = DEFAULT_DEPTH;
            }
            return Ok(s);
        }
        let s = self.mod_new_row(src, dest, DEFAULT_DEPTH)?;
        self.mod_slots[s].bipolar = dest_centred(dest);
        Ok(s)
    }

    /// Drag handle: the row at `from` moves to `to`, the rows between shift by one.
    pub fn mod_move(&mut self, from: usize, to: usize) -> bool {
        if from >= NUM_MOD_SLOTS || to >= NUM_MOD_SLOTS {
            return false;
        }
        if from == to {
            return true;
        }
        let (a, b, left) = if from < to { (from, to, true) } else { (to, from, false) };
        fn turn<T>(v: &mut [T], left: bool) {
            if left {
                v.rotate_left(1)
            } else {
                v.rotate_right(1)
            }
        }
        turn(&mut self.mod_slots[a..=b], left);
        turn(&mut self.mod_curves[a..=b], left);
        turn(&mut self.mod_live[a..=b], left);
        turn(&mut self.fx_mod_raw[a..=b], left);
        turn(&mut self.fx_mod_smooth[a..=b], left);
        turn(&mut self.fx_mod_hand[a..=b], left);
        for v in &mut self.voices {
            turn(&mut v.mod_slew[a..=b], left);
        }
        true
    }

    /// Matrix menu "Sort by Source / Destination": used rows packed to the top in that order.
    pub fn mod_sort(&mut self, by_dest: bool) {
        let mut idx = [0u8; NUM_MOD_SLOTS];
        let mut n = 0;
        for s in 0..NUM_MOD_SLOTS {
            if self.mod_slot_used(s) {
                idx[n] = s as u8;
                n += 1;
            }
        }
        let key = |s: &u8| {
            let m = &self.mod_slots[*s as usize];
            let (a, b) = (source_rank(m.source), m.dest);
            if by_dest { (b, a) } else { (a, b) }
        };
        idx[..n].sort_by_key(key);
        let rows: [(ModSlot, SlotCurves); NUM_MOD_SLOTS] = core::array::from_fn(|i| {
            let s = idx[i] as usize;
            if i < n { (self.mod_slots[s], self.mod_curves[s]) } else { (ModSlot::default(), [ModCurve::default(); 2]) }
        });
        for (s, (slot, curves)) in rows.into_iter().enumerate() {
            self.mod_write(s, slot, curves);
        }
    }

    /// Matrix menu "Create Vibrato": the first LFO no row uses as its source -> Pitch, scaled by the Mod Wheel.
    /// Returns (slot, lfo index).
    pub fn mod_vibrato(&mut self) -> Result<(usize, usize), MatrixError> {
        let s = self.mod_free_slot().ok_or(MatrixError::Full)?;
        let l = (0..NUM_LFOS)
            .find(|&l| !self.mod_slots.iter().any(|m| m.source == lfo_source(l)))
            .ok_or(MatrixError::NoUnusedLfo)?;
        let slot = ModSlot { aux: ModSource::ModWheel, ..ModSlot::to(lfo_source(l), 4, VIBRATO_DEPTH, true) };
        self.mod_write(s, slot, [ModCurve::default(); 2]);
        Ok((s, l))
    }

    fn routed(m: &ModSlot) -> bool {
        m.source != ModSource::None && m.dest != 0
    }

    /// Destination count per source id (the badges on the source tiles).
    pub fn mod_source_counts(&self, dst: &mut [f32]) -> usize {
        let n = dst.len().min(NUM_MOD_SOURCES);
        dst[..n].fill(0.0);
        for m in self.mod_slots.iter().filter(|m| Self::routed(m)) {
            if let Some(c) = dst.get_mut(m.source as usize) {
                *c += 1.0;
            }
        }
        n
    }

    fn mod_rows(&self, dst: &mut [f32], pick: impl Fn(&ModSlot) -> Option<f32>) -> usize {
        let mut n = 0;
        for (s, m) in self.mod_slots.iter().enumerate() {
            let Some(other) = pick(m) else { continue };
            if dst.len() < (n + 1) * MOD_ROW_STRIDE {
                break;
            }
            dst[n * MOD_ROW_STRIDE..(n + 1) * MOD_ROW_STRIDE].copy_from_slice(&[s as f32, other, if m.bypass { 1.0 } else { 0.0 }, m.amount]);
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
        self.mod_rows(dst, |m| (Self::routed(m) && m.dest == dest).then_some(m.source as u8 as f32))
    }

    fn mod_each(&mut self, pick: impl Fn(&ModSlot) -> bool, mut f: impl FnMut(&mut Self, usize)) -> usize {
        let mut n = 0;
        for s in 0..NUM_MOD_SLOTS {
            if Self::routed(&self.mod_slots[s]) && pick(&self.mod_slots[s]) {
                f(self, s);
                n += 1;
            }
        }
        n
    }

    /// "Bypass All Destinations" of a source tile.
    pub fn mod_source_bypass(&mut self, src: ModSource, on: bool) -> usize {
        self.mod_each(|m| m.source == src, |e, s| e.mod_slots[s].bypass = on)
    }

    /// "Bypass: <destination>" in a source tile's menu: the row from `src` into `dest`.
    pub fn mod_route_bypass(&mut self, src: ModSource, dest: u32, on: bool) -> usize {
        self.mod_each(|m| m.source == src && m.dest == dest, |e, s| e.mod_slots[s].bypass = on)
    }

    /// "Remove All Destinations" of a source tile.
    pub fn mod_source_remove(&mut self, src: ModSource) -> usize {
        self.mod_each(|m| m.source == src, |e, s| e.mod_clear(s))
    }

    /// "Bypass Modulator" on a control: every row into it.
    pub fn mod_dest_bypass(&mut self, dest: u32, on: bool) -> usize {
        self.mod_each(|m| m.dest == dest, |e, s| e.mod_slots[s].bypass = on)
    }

    /// "Remove All Modulators" on a control.
    pub fn mod_dest_remove(&mut self, dest: u32) -> usize {
        self.mod_each(|m| m.dest == dest, |e, s| e.mod_clear(s))
    }

    /// Dragging one macro onto another swaps their knobs and every row that reads or drives them.
    pub fn macro_swap(&mut self, a: usize, b: usize) -> bool {
        if a >= crate::modulation::NUM_MACROS || b >= crate::modulation::NUM_MACROS || a == b {
            return false;
        }
        let (sa, sb) = (macro_source(a), macro_source(b));
        let (da, db) = (10 + a as u32, 10 + b as u32);
        let swap_src = |s: ModSource| if s == sa { sb } else if s == sb { sa } else { s };
        for m in &mut self.mod_slots {
            m.source = swap_src(m.source);
            m.aux = swap_src(m.aux);
            m.dest = if m.dest == da { db } else if m.dest == db { da } else { m.dest };
        }
        self.macros.swap(a, b);
        true
    }

    /// OSC "Init Module" drops the rows that modulate it.
    pub fn osc_mods_clear(&mut self, o: usize) -> usize {
        let r = osc_dest_range(o);
        self.mod_each(|m| r.contains(&m.dest), |e, s| e.mod_clear(s))
    }

    /// OSC "Copy" / "Copy (w/mods)".
    pub fn osc_copy(&mut self, o: usize, with_mods: bool) {
        if o >= 3 {
            return;
        }
        let r = osc_dest_range(o);
        let mut clip = OscClipboard { full: true, ..OscClipboard::default() };
        for (k, id) in r.clone().enumerate() {
            clip.vals[k] = self.get_param(id);
        }
        if with_mods {
            for (s, m) in self.mod_slots.iter().enumerate() {
                if Self::routed(m) && r.contains(&m.dest) {
                    let mut row = *m;
                    row.dest -= r.start();
                    clip.mods[clip.n_mods] = (row, self.mod_curves[s]);
                    clip.n_mods += 1;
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
        if !self.osc_clip.full || o >= 3 {
            return Err(MatrixError::Empty);
        }
        let clip = self.osc_clip;
        let base = *osc_dest_range(o).start();
        for k in 1..OSC_FIELDS {
            self.set_param(base + k, clip.vals[k as usize]);
        }
        let mut placed = 0;
        for &(row, curves) in &clip.mods[..clip.n_mods] {
            let Some(s) = self.mod_free_slot() else { break };
            self.mod_write(s, ModSlot { dest: base + row.dest, ..row }, curves);
            placed += 1;
        }
        Ok(placed)
    }

    pub fn mod_curve_blob(&self, slot: usize, aux: bool, dst: &mut [f32]) -> usize {
        self.mod_curves.get(slot).map_or(0, |c| c[aux as usize].write_blob(dst))
    }

    pub fn set_mod_curve_blob(&mut self, slot: usize, aux: bool, src: &[f32]) -> bool {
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
        let Some(m) = self.mod_slots.get(slot) else { return 0 };
        let n = dst.len();
        for (i, y) in dst.iter_mut().enumerate() {
            let x = i as f32 / (n.max(2) - 1) as f32;
            *y = slot_output(m, x, None, &self.mod_curves[slot], &mut [f32::NAN; 2], 0.0);
        }
        n
    }

    /// CRV column: the source (or aux) transfer curve over 0..1.
    pub fn mod_curve_graph(&self, slot: usize, aux: bool, dst: &mut [f32]) -> usize {
        let Some(m) = self.mod_slots.get(slot) else { return 0 };
        let (crv, bip) = if aux { (m.aux_curve, false) } else { (m.curve, m.bipolar) };
        let curve = &self.mod_curves[slot][aux as usize];
        let n = dst.len();
        for (i, y) in dst.iter_mut().enumerate() {
            let x = i as f32 / (n.max(2) - 1) as f32;
            let mut fresh = f32::NAN;
            *y = shape_input(x, crv, bip, curve, &mut fresh, 0.0);
        }
        n
    }

    /// True when some row reads the mod wheel as its source or aux.
    pub fn wheel_routed(&self) -> bool {
        self.mod_slots.iter().any(|m| Self::routed(m) && (m.source == ModSource::ModWheel || m.aux == ModSource::ModWheel))
    }

    /// Macro values the matrix reads: once the mod wheel moves while no row uses it, it plays Macro 1
    /// (the stored knob value is kept and wins again when the knob is set).
    pub fn effective_macros(&self) -> [f32; crate::modulation::NUM_MACROS] {
        let mut m = self.macros;
        if self.wheel_macro && !self.wheel_routed() {
            m[0] = self.mod_wheel;
        }
        m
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
            macros: &self.effective_macros(),
            velocity: 0.0,
            note_norm: 0.0,
            mod_wheel: self.mod_wheel,
            aftertouch: self.aftertouch,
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
            follow: [0.0; crate::modulation::NUM_FOLLOW_SOURCES],
            since_on: f32::INFINITY,
            beat_s: 60.0 / self.bpm.clamp(20.0, 999.0),
        };
        for (s, (m, v)) in self.mod_slots.iter().zip(dst.iter_mut()).enumerate() {
            let aux = (m.aux != ModSource::None).then(|| crate::source_value(m.aux, &c, s));
            *v = slot_output(m, crate::source_value(m.source, &c, s), aux, &self.mod_curves[s], &mut [f32::NAN; 2], 0.0);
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
        self.mod_slots.iter().zip(cur).filter(|(m, _)| Self::routed(m) && !m.bypass && m.dest == dest).map(|(_, v)| v).sum()
    }

    /// Knob rings: one entry per modulated control (see `MOD_VIEW_STRIDE`). Low / high is the summed reach of
    /// its rows; current their value on the newest voice, NaN while no note plays (nothing moves without one).
    pub fn mod_view(&self, dst: &mut [f32]) -> usize {
        if dst.len() < MOD_VIEW_LEN {
            return 0;
        }
        let playing = self.voices.iter().any(|v| v.active);
        let cur = self.mod_live;
        let mut n = 0;
        for (s, m) in self.mod_slots.iter().enumerate() {
            if !Self::routed(m) || m.amount.abs() < 0.002 {
                continue;
            }
            let e = (0..n).find(|&k| dst[1 + k * MOD_VIEW_STRIDE] == m.dest as f32).unwrap_or_else(|| {
                dst[1 + n * MOD_VIEW_STRIDE..1 + (n + 1) * MOD_VIEW_STRIDE].copy_from_slice(&[m.dest as f32, 0.0, 0.0, 0.0, m.source as u8 as f32, 0.0]);
                n += 1;
                n - 1
            });
            let o = 1 + e * MOD_VIEW_STRIDE;
            if dst[o + 4] != m.source as u8 as f32 {
                dst[o + 4] = -1.0;
            }
            if m.bypass {
                continue;
            }
            let reach = m.amount * m.output;
            if row_bipolar(m) {
                dst[o + 1] -= reach.abs();
                dst[o + 2] += reach.abs();
            } else {
                dst[o + 1] += reach.min(0.0);
                dst[o + 2] += reach.max(0.0);
            }
            dst[o + 3] += if playing { cur[s] } else { f32::NAN };
            dst[o + 5] = 1.0;
        }
        dst[0] = n as f32;
        1 + n * MOD_VIEW_STRIDE
    }

    /// One entry per routed row (see `KNOB_ROUTE_STRIDE`), for the halo of the selected source tab `sel`.
    /// Low / high are the row's reach from the knob position before clamping: unidirectional from the knob to
    /// knob + depth, bidirectional knob - |depth| .. knob + |depth|; depth is AMOUNT x OUTPUT.
    pub fn mod_knob_view(&self, sel: ModSource, dst: &mut [f32]) -> usize {
        let mut n = 0;
        for (s, m) in self.mod_slots.iter().enumerate() {
            if !Self::routed(m) || dst.len() < (n + 1) * KNOB_ROUTE_STRIDE {
                continue;
            }
            let d = m.amount * m.output;
            let (lo, hi) = if row_bipolar(m) { (-d.abs(), d.abs()) } else { (d.min(0.0), d.max(0.0)) };
            let flags = m.bypass as u32 | ((d < 0.0) as u32) << 1 | ((m.source == sel) as u32) << 2 | ((m.aux != ModSource::None) as u32) << 3;
            let others = self.mod_slots.iter().enumerate().filter(|&(k, o)| k != s && Self::routed(o) && o.dest == m.dest && o.source != m.source).count();
            let o = n * KNOB_ROUTE_STRIDE;
            dst[o..o + KNOB_ROUTE_STRIDE].copy_from_slice(&[
                m.dest as f32,
                s as f32,
                m.source as u8 as f32,
                d,
                row_bipolar(m) as u8 as f32,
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

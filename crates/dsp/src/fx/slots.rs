//! Slot rack: the fourteen modules of the rack (the primary instance of each kind, on the rack params)
//! plus copies, so a bus can hold two delays. A copy keeps its own param block and DSP state and runs
//! right after an anchor in the processing order: the primary it follows, or the front of the order.
//! A patch without copies is exactly the rack it was before.

use super::*;
use crate::factory_fx::{fx_rack_default, FX_ON_IDS};
use crate::fx_rack::{fx_bus_id, fx_bypass_id, fx_level_id, fx_order_id, fx_split_id, FX_MODULE_PARAMS};

/// Copies the whole rack can hold.
pub const MAX_COPIES: usize = 8;
/// Anchor of a copy at the front of the processing order.
pub const HEAD: u8 = 255;
/// Prefix of a copy's patch line.
pub const LINE_PREFIX: &str = "FXS";

/// A slot of a bus, as the shell lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotRef {
    Primary(u8),
    /// Index into `SlotRack::copies`.
    Copy(u8),
}

pub struct CopySlot {
    pub kind: u8,
    pub bus: u8,
    pub after: u8,
    pub params: FxParams,
    pub(super) dsp: Box<FxRack>,
    /// 0 bypassed .. 1 running, as `FxRack::fade`; < 0 not yet run.
    pub(super) fade: f32,
}

#[derive(Default)]
pub struct SlotRack {
    pub copies: Vec<CopySlot>,
}

/// Kinds that can be copied: the convolver's impulse response lives in the asset store, once.
pub fn copyable(kind: u8) -> bool {
    (kind as usize) < FX_MODULES && kind != M_CONV
}

/// Params of module `kind` a copy holds: its own params, level, splitter and bypass.
pub fn kind_ids(kind: u8) -> impl Iterator<Item = u32> {
    let m = kind as usize;
    FX_MODULE_PARAMS[m]
        .iter()
        .copied()
        .chain([fx_level_id(m), fx_split_id(m), fx_bypass_id(m)])
}

pub fn in_rack(p: &FxParams, m: u8) -> bool {
    p.get_id(FX_ON_IDS[m as usize]).unwrap_or(0.0) >= 0.5
}

pub fn bus_of(p: &FxParams, m: u8) -> u8 {
    (p.x2[X2_BUS + m as usize].round().max(0.0) as u8).min(2)
}

/// Processing order: the order slots with repeats dropped, then any module no slot names.
pub fn rack_order(p: &FxParams) -> [u8; FX_MODULES] {
    let mut out = [0u8; FX_MODULES];
    let mut seen = [false; FX_MODULES];
    let mut n = 0;
    for m in p.order.iter().copied().chain(0..FX_MODULES as u8) {
        let mi = m as usize;
        if mi < FX_MODULES && !seen[mi] {
            seen[mi] = true;
            out[n] = m;
            n += 1;
        }
    }
    out
}

/// A fresh copy of `kind` holding `params`.
fn new_copy(kind: u8, bus: u8, after: u8, params: FxParams, sr: f32) -> CopySlot {
    let mut params = params;
    params.set_id(FX_ON_IDS[kind as usize], 1.0);
    params.keep_alive = 0;
    params.duck = 0;
    CopySlot {
        kind,
        bus,
        after,
        params,
        dsp: Box::new(FxRack::new(sr)),
        fade: -1.0,
    }
}

/// Params of a copy of `kind` as an empty rack would add it.
fn default_params(kind: u8) -> FxParams {
    let mut q = FxParams::default();
    for id in kind_ids(kind) {
        q.set_id(id, fx_rack_default(id));
    }
    q.set_id(fx_bypass_id(kind as usize), 0.0);
    q
}

impl SlotRack {
    pub fn new() -> Self {
        Self {
            copies: Vec::with_capacity(MAX_COPIES),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    pub fn clear(&mut self) {
        self.copies.clear();
    }

    /// Slots of `bus` in processing order: the primaries switched on in it and its copies.
    pub fn bus_list(&self, p: &FxParams, bus: u8) -> Vec<SlotRef> {
        let mut out = Vec::new();
        let copies_after = |out: &mut Vec<SlotRef>, a: u8| {
            for (i, c) in self.copies.iter().enumerate() {
                if c.bus == bus && c.after == a {
                    out.push(SlotRef::Copy(i as u8));
                }
            }
        };
        copies_after(&mut out, HEAD);
        for m in rack_order(p) {
            if in_rack(p, m) && bus_of(p, m) == bus {
                out.push(SlotRef::Primary(m));
            }
            copies_after(&mut out, m);
        }
        out
    }

    pub fn kind_of(&self, s: SlotRef) -> u8 {
        match s {
            SlotRef::Primary(m) => m,
            SlotRef::Copy(c) => self.copies[c as usize].kind,
        }
    }

    pub fn bypassed(&self, p: &FxParams, s: SlotRef) -> bool {
        match s {
            SlotRef::Primary(m) => p.x2[X2_BYPASS + m as usize] >= 0.5,
            SlotRef::Copy(c) => {
                let c = &self.copies[c as usize];
                c.params.x2[X2_BYPASS + c.kind as usize] >= 0.5
            }
        }
    }

    /// Makes `list` the processing order of `bus`: its primaries take the order slots they hold
    /// between them, each copy follows the primary before it (or the front) and the copies of the bus
    /// keep the list's order among themselves.
    fn write_list(&mut self, p: &mut FxParams, bus: u8, list: &[SlotRef]) {
        let prim: Vec<u8> = list
            .iter()
            .filter_map(|s| match s {
                SlotRef::Primary(m) => Some(*m),
                _ => None,
            })
            .collect();
        let mut order = rack_order(p);
        let mut k = 0;
        for slot in order.iter_mut() {
            if prim.contains(slot) {
                *slot = prim[k];
                k += 1;
            }
        }
        for (i, &m) in order.iter().enumerate() {
            p.set_id(fx_order_id(i), m as f32);
        }
        let mut anchor = HEAD;
        let mut mine = Vec::new();
        for s in list {
            match *s {
                SlotRef::Primary(m) => anchor = m,
                SlotRef::Copy(c) => {
                    self.copies[c as usize].after = anchor;
                    self.copies[c as usize].bus = bus;
                    mine.push(c as usize);
                }
            }
        }
        let mut pos: Vec<usize> = mine.clone();
        pos.sort_unstable();
        let mut taken: Vec<Option<CopySlot>> = self.copies.drain(..).map(Some).collect();
        let mut placed: Vec<Option<CopySlot>> = (0..taken.len()).map(|_| None).collect();
        for (dst, &src) in pos.iter().zip(&mine) {
            placed[*dst] = taken[src].take();
        }
        for (i, slot) in placed.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = taken[i].take();
            }
        }
        self.copies.extend(placed.into_iter().flatten());
    }

    /// Adds a copy of `kind` at the end of `bus` with the module's empty-rack params. False when the
    /// rack is full or the kind cannot be copied.
    pub fn add_copy(&mut self, p: &FxParams, kind: u8, bus: u8, sr: f32) -> bool {
        self.add_copy_with(p, kind, bus, default_params(kind), sr)
    }

    /// Adds a copy of `kind` at the end of `bus` holding the module's params of `from`.
    pub fn add_copy_with(&mut self, p: &FxParams, kind: u8, bus: u8, from: FxParams, sr: f32) -> bool {
        if !copyable(kind) || self.copies.len() >= MAX_COPIES {
            return false;
        }
        let mut q = FxParams::default();
        for id in kind_ids(kind) {
            q.set_id(id, from.get_id(id).unwrap_or_else(|| fx_rack_default(id)));
        }
        let last = rack_order(p)[FX_MODULES - 1];
        self.copies.push(new_copy(kind, bus.min(2), last, q, sr));
        true
    }

    /// A copy of slot `index` of `bus` right after it, with its params (no modulation, fresh state).
    pub fn duplicate(&mut self, p: &FxParams, bus: u8, index: usize, sr: f32) -> bool {
        let list = self.bus_list(p, bus);
        let Some(&s) = list.get(index) else { return false };
        let kind = self.kind_of(s);
        if !copyable(kind) || self.copies.len() >= MAX_COPIES {
            return false;
        }
        let params = match s {
            SlotRef::Primary(_) => *p,
            SlotRef::Copy(c) => self.copies[c as usize].params,
        };
        let c = new_copy(kind, bus, HEAD, params, sr);
        let mut list = list;
        self.copies.push(c);
        list.insert(index + 1, SlotRef::Copy((self.copies.len() - 1) as u8));
        let mut q = *p;
        self.write_list(&mut q, bus, &list);
        true
    }

    /// Removes copy slot `index` of `bus` (a primary is switched off by the rack instead).
    pub fn remove_copy(&mut self, p: &FxParams, bus: u8, index: usize) -> bool {
        match self.bus_list(p, bus).get(index) {
            Some(SlotRef::Copy(c)) => {
                self.copies.remove(*c as usize);
                true
            }
            _ => false,
        }
    }

    /// Moves slot `from` of `bus` to position `to`; the primaries' order lands in `p`.
    pub fn move_slot(&mut self, p: &mut FxParams, bus: u8, from: usize, to: usize) -> bool {
        let mut list = self.bus_list(p, bus);
        if from >= list.len() {
            return false;
        }
        let s = list.remove(from);
        list.insert(to.min(list.len()), s);
        self.write_list(p, bus, &list);
        true
    }

    /// Sends slot `index` of `bus` to the end of bus `to`.
    pub fn set_bus(&mut self, p: &mut FxParams, bus: u8, index: usize, to: u8) -> bool {
        let to = to.min(2);
        match self.bus_list(p, bus).get(index) {
            Some(&SlotRef::Copy(c)) => {
                let mut c = self.copies.remove(c as usize);
                c.bus = to;
                c.after = rack_order(p)[FX_MODULES - 1];
                self.copies.push(c);
                true
            }
            Some(&SlotRef::Primary(m)) => {
                p.set_id(fx_bus_id(m as usize), to as f32);
                true
            }
            None => false,
        }
    }

    pub fn toggle_copy_bypass(&mut self, p: &FxParams, bus: u8, index: usize) -> bool {
        match self.bus_list(p, bus).get(index) {
            Some(&SlotRef::Copy(c)) => {
                let c = &mut self.copies[c as usize];
                let id = fx_bypass_id(c.kind as usize);
                let off = c.params.get_id(id).unwrap_or(0.0) >= 0.5;
                c.params.set_id(id, if off { 0.0 } else { 1.0 });
                true
            }
            _ => false,
        }
    }

    /// Patch lines of the copies: `FXS<i>=kind,bus,after,id:value,...`.
    pub fn to_lines(&self) -> Vec<String> {
        use std::fmt::Write;
        self.copies
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut s = format!("{LINE_PREFIX}{i}={},{},{}", c.kind, c.bus, c.after);
                for id in kind_ids(c.kind) {
                    let _ = write!(s, ",{}:{}", id, c.params.get_id(id).unwrap_or(0.0));
                }
                s
            })
            .collect()
    }

    /// Adds the copy a patch line value holds; false when it does not parse.
    pub fn push_line(&mut self, v: &str, sr: f32) -> bool {
        let mut it = v.split(',');
        let mut num = || it.next().and_then(|x| x.trim().parse::<u32>().ok());
        let (Some(kind), Some(bus), Some(after)) = (num(), num(), num()) else {
            return false;
        };
        let kind = kind as u8;
        if !copyable(kind) || bus > 2 || self.copies.len() >= MAX_COPIES {
            return false;
        }
        let after = if (after as usize) < FX_MODULES {
            after as u8
        } else {
            HEAD
        };
        let mut q = default_params(kind);
        for pair in v.split(',').skip(3) {
            if let Some((id, x)) = pair.split_once(':') {
                if let (Ok(id), Ok(x)) = (id.trim().parse::<u32>(), x.trim().parse::<f32>()) {
                    if kind_ids(kind).any(|k| k == id) {
                        q.set_id(id, x);
                    }
                }
            }
        }
        self.copies.push(new_copy(kind, bus as u8, after, q, sr));
        true
    }

    /// The copies as numbers: their count, then per copy kind, bus, anchor and the values of `kind_ids`.
    pub fn to_floats(&self) -> Vec<f32> {
        let mut out = vec![self.copies.len() as f32];
        for c in &self.copies {
            out.extend([c.kind as f32, c.bus as f32, c.after as f32]);
            out.extend(kind_ids(c.kind).map(|id| c.params.get_id(id).unwrap_or(0.0)));
        }
        out
    }

    /// True when `data` equals `self.to_floats()`, without allocating.
    pub fn matches_floats(&self, data: &[f32]) -> bool {
        let same = |a: f32, b: f32| a == b || (a.is_nan() && b.is_nan());
        let Some(&count) = data.first() else { return false };
        if !same(count, self.copies.len() as f32) {
            return false;
        }
        let mut at = 1;
        for c in &self.copies {
            if at + 3 > data.len() {
                return false;
            }
            if !same(data[at], c.kind as f32)
                || !same(data[at + 1], c.bus as f32)
                || !same(data[at + 2], c.after as f32)
            {
                return false;
            }
            at += 3;
            for id in kind_ids(c.kind) {
                if at >= data.len() || !same(data[at], c.params.get_id(id).unwrap_or(0.0)) {
                    return false;
                }
                at += 1;
            }
        }
        at == data.len()
    }

    /// Takes one `to_floats` run off the front of `src`; None when it does not parse.
    pub fn read_floats(src: &mut &[f32]) -> Option<Vec<f32>> {
        let all = *src;
        let n = *all.first()?;
        if !(0.0..=MAX_COPIES as f32).contains(&n) || n.fract() != 0.0 {
            return None;
        }
        let mut at = 1;
        for _ in 0..n as usize {
            let kind = *all.get(at)?;
            if !(0.0..FX_MODULES as f32).contains(&kind) || !copyable(kind as u8) {
                return None;
            }
            at += 3 + kind_ids(kind as u8).count();
        }
        let out = all.get(..at)?.to_vec();
        *src = &all[at..];
        Some(out)
    }

    /// Replaces the copies with the ones a `to_floats` run holds.
    pub fn load_floats(&mut self, data: &[f32], sr: f32) {
        self.copies.clear();
        let mut src = data.get(1..).unwrap_or(&[]);
        for _ in 0..data.first().copied().unwrap_or(0.0) as usize {
            let [kind, bus, after] = match src {
                [k, b, a, ..] => [
                    *k as u8,
                    *b as u8,
                    if (*a as usize) < FX_MODULES { *a as u8 } else { HEAD },
                ],
                _ => return,
            };
            src = &src[3..];
            let mut q = default_params(kind);
            for id in kind_ids(kind) {
                let Some((&v, rest)) = src.split_first() else { return };
                q.set_id(id, v);
                src = rest;
            }
            if copyable(kind) && self.copies.len() < MAX_COPIES {
                self.copies.push(new_copy(kind, bus.min(2), after, q, sr));
            }
        }
    }

    /// Rebuilds every copy's DSP state for `sr`. Allocates.
    pub fn set_sample_rate(&mut self, sr: f32) {
        for c in &mut self.copies {
            *c.dsp = FxRack::new(sr);
            c.fade = -1.0;
        }
    }

    pub fn reset(&mut self) {
        for c in &mut self.copies {
            c.dsp.reset();
            c.fade = -1.0;
        }
    }
}

impl FxRack {
    /// Copies anchored at `after` on `bus`, in series.
    #[inline(never)]
    pub(super) fn run_copies(&mut self, bus: u8, after: u8, mut l: f32, mut r: f32, p: &FxParams) -> (f32, f32) {
        let bus_off = p.x2[X2_BUS_BYPASS + bus as usize] >= 0.5;
        let (beats, bpm) = (self.sc.beats, self.sc.bpm);
        for c in self.slots.copies.iter_mut() {
            if c.bus != bus || c.after != after {
                continue;
            }
            c.params.bpm = p.bpm;
            c.params.note = p.note;
            c.params.split_hz = p.split_hz;
            c.dsp.sc.beats = beats;
            c.dsp.sc.bpm = bpm;
            let on = !bus_off && c.params.module_active(c.kind);
            let (fade, out) = c.dsp.run_switched(c.fade, on, true, bus, c.kind, l, r, &c.params, 0.0);
            c.fade = fade;
            (l, r) = out;
        }
        (l, r)
    }

    /// Latency the copies switched on add to each bus.
    #[inline(always)]
    pub(super) fn copies_latency(&self, p: &FxParams, lat: &mut [usize; 3]) {
        for c in &self.slots.copies {
            let b = c.bus as usize;
            if b < 3 && (p.x2[X2_BUS_BYPASS + b] < 0.5 && c.params.module_active(c.kind) || c.fade > 0.0) {
                lat[b] += c.dsp.module_latency(c.kind, &c.params);
            }
        }
    }

    /// Makes copy `c` the primary of its kind and the primary that copy, each keeping the other's
    /// place, params and DSP state, so the sound does not change; the rack params then edit what was
    /// the copy. A kind with no primary in the rack takes the copy over. False for a primary or a
    /// slot that is not there.
    pub fn slot_focus(&mut self, p: &mut FxParams, bus: u8, index: usize) -> bool {
        let list = self.slots.bus_list(p, bus);
        let Some(&SlotRef::Copy(c8)) = list.get(index) else {
            return false;
        };
        let ci = c8 as usize;
        let m = self.slots.copies[ci].kind;
        let mi = m as usize;
        let had = in_rack(p, m);
        let pb = bus_of(p, m);
        let cb = self.slots.copies[ci].bus;
        let prim_list = self.slots.bus_list(p, pb);
        let mut copies = core::mem::take(&mut self.slots.copies);
        {
            let c = &mut copies[ci];
            for id in kind_ids(m) {
                let a = p.get_id(id).unwrap_or(0.0);
                let b = c.params.get_id(id).unwrap_or(0.0);
                p.set_id(id, b);
                c.params.set_id(id, a);
            }
            self.swap_module_state(&mut c.dsp, m);
            let fp = self.fade[pb as usize][mi];
            for f in &mut self.fade {
                f[mi] = 0.0;
            }
            self.fade[cb as usize][mi] = c.fade;
            c.fade = fp;
        }
        self.slots.copies = copies;
        p.set_id(FX_ON_IDS[mi], 1.0);
        p.set_id(fx_bus_id(mi), cb as f32);
        let swapped = |s: &SlotRef| match *s {
            x if x == SlotRef::Copy(c8) => SlotRef::Primary(m),
            SlotRef::Primary(k) if k == m => SlotRef::Copy(c8),
            x => x,
        };
        let cb_list: Vec<SlotRef> = list.iter().map(swapped).collect();
        if had {
            if pb != cb {
                let pb_list: Vec<SlotRef> = prim_list.iter().map(swapped).collect();
                self.slots.write_list(p, pb, &pb_list);
            }
            self.slots.write_list(p, cb, &cb_list);
        } else {
            self.slots.write_list(p, cb, &cb_list);
            self.slots.copies.remove(ci);
        }
        true
    }

    /// Exchanges the DSP state of module `m` with rack `o`.
    fn swap_module_state(&mut self, o: &mut FxRack, m: u8) {
        use core::mem::swap;
        let mi = m as usize;
        swap(&mut self.gains[mi], &mut o.gains[mi]);
        swap(&mut self.band_lp[mi], &mut o.band_lp[mi]);
        swap(&mut self.band_lat[mi], &mut o.band_lat[mi]);
        swap(&mut self.key_lat[mi], &mut o.key_lat[mi]);
        match m {
            M_DIST => {
                swap(&mut self.split_lp_l, &mut o.split_lp_l);
                swap(&mut self.split_lp_r, &mut o.split_lp_r);
                swap(&mut self.dist_svf, &mut o.dist_svf);
                swap(&mut self.dist_g, &mut o.dist_g);
                swap(&mut self.ds_hold, &mut o.ds_hold);
                swap(&mut self.dist_os, &mut o.dist_os);
                swap(&mut self.dist_lag, &mut o.dist_lag);
                swap(&mut self.dist_dc, &mut o.dist_dc);
                swap(&mut self.dist_adaa, &mut o.dist_adaa);
                swap(&mut self.ds_count, &mut o.ds_count);
            }
            M_HYPER => {
                swap(&mut self.hyp_dl, &mut o.hyp_dl);
                swap(&mut self.chorus_phase, &mut o.chorus_phase);
                swap(&mut self.hyp_rate, &mut o.hyp_rate);
            }
            M_OTT => {
                swap(&mut self.ott_lo_l, &mut o.ott_lo_l);
                swap(&mut self.ott_lo_r, &mut o.ott_lo_r);
                swap(&mut self.ott_hi_l, &mut o.ott_hi_l);
                swap(&mut self.ott_hi_r, &mut o.ott_hi_r);
                swap(&mut self.ott_env, &mut o.ott_env);
                swap(&mut self.ott_co, &mut o.ott_co);
                swap(&mut self.ott_gain, &mut o.ott_gain);
                swap(&mut self.mb_xo, &mut o.mb_xo);
                swap(&mut self.mb_dyn, &mut o.mb_dyn);
                swap(&mut self.mb_key_xo, &mut o.mb_key_xo);
                swap(&mut self.mb_key_dyn, &mut o.mb_key_dyn);
                swap(&mut self.mb_co, &mut o.mb_co);
                swap(&mut self.mb_mode, &mut o.mb_mode);
            }
            M_DELAY => {
                swap(&mut self.del_dl, &mut o.del_dl);
                swap(&mut self.del_head, &mut o.del_head);
                swap(&mut self.del_hp, &mut o.del_hp);
                swap(&mut self.del_lp, &mut o.del_lp);
                swap(&mut self.del_co, &mut o.del_co);
            }
            M_CHORUS => {
                swap(&mut self.cho_dl, &mut o.cho_dl);
                swap(&mut self.cho_phase, &mut o.cho_phase);
                swap(&mut self.cho_lp, &mut o.cho_lp);
                swap(&mut self.cho_co, &mut o.cho_co);
            }
            M_FLANGER => {
                swap(&mut self.fla_dl, &mut o.fla_dl);
                swap(&mut self.fla_phase, &mut o.fla_phase);
            }
            M_PHASER => {
                swap(&mut self.pha_z, &mut o.pha_z);
                swap(&mut self.pha_fb, &mut o.pha_fb);
                swap(&mut self.pha_phase, &mut o.pha_phase);
            }
            M_REVERB => {
                swap(&mut self.combs, &mut o.combs);
                swap(&mut self.rev_aps, &mut o.rev_aps);
                swap(&mut self.rev_pre, &mut o.rev_pre);
                swap(&mut self.rev_pre_idx, &mut o.rev_pre_idx);
                swap(&mut self.rev_pre_head, &mut o.rev_pre_head);
                swap(&mut self.rev_hp, &mut o.rev_hp);
                swap(&mut self.rev_lp, &mut o.rev_lp);
                swap(&mut self.rev_co, &mut o.rev_co);
                swap(&mut self.rev_space, &mut o.rev_space);
            }
            M_COMP => {
                swap(&mut self.comp_env_db, &mut o.comp_env_db);
                swap(&mut self.comp_gr_db, &mut o.comp_gr_db);
                swap(&mut self.comp_dyn, &mut o.comp_dyn);
                swap(&mut self.comp_lim, &mut o.comp_lim);
                swap(&mut self.comp_lin, &mut o.comp_lin);
                swap(&mut self.comp_mode, &mut o.comp_mode);
            }
            M_EQ => {
                swap(&mut self.eq, &mut o.eq);
                swap(&mut self.eq_key, &mut o.eq_key);
            }
            M_SHIFT => {
                swap(&mut self.hilbert, &mut o.hilbert);
                swap(&mut self.shift_phase, &mut o.shift_phase);
                swap(&mut self.shift_fb, &mut o.shift_fb);
            }
            M_FILTER => swap(&mut self.flt, &mut o.flt),
            M_UTIL => {
                swap(&mut self.utl_lp, &mut o.utl_lp);
                swap(&mut self.utl_hp, &mut o.utl_hp);
                swap(&mut self.utl_side, &mut o.utl_side);
                swap(&mut self.utl_co, &mut o.utl_co);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::factory_fx::FX_RACK_PRESETS;
    use crate::BassSynthEngine;

    const SR: f32 = 48_000.0;

    fn input(i: usize) -> (f32, f32) {
        let t = i as f32 / SR;
        let env = (-t * 3.0).exp();
        let l = (2.0 * (t * 110.0).fract() - 1.0) * 0.4 * env;
        let r = (2.0 * (t * 111.3).fract() - 1.0) * 0.4 * env;
        (l + if i == 0 { 0.8 } else { 0.0 }, r)
    }

    /// The bus loop as it was before the slot rack, kept to prove a rack without copies is unchanged.
    fn frozen_bus(rack: &mut FxRack, bus: u8, mut l: f32, mut r: f32, p: &FxParams) -> (f32, f32) {
        let sr = rack.sample_rate;
        let mut seen = 0u32;
        for &m in &p.order {
            let mi = m as usize;
            if mi >= FX_MODULES || seen & (1 << mi) != 0 {
                continue;
            }
            seen |= 1 << mi;
            let on = p.x2[X2_BUS + mi] as u8 == bus
                && p.duck & (1 << mi) == 0
                && p.module_active(m)
                && p.x2[X2_BUS_BYPASS + bus as usize] < 0.5;
            let fade = &mut rack.fade[bus as usize][mi];
            if *fade < 0.0 {
                *fade = if on { 1.0 } else { 0.0 };
            }
            if !on && *fade <= 0.0 {
                continue;
            }
            let step = 1.0 / (FX_SWITCH_FADE_S * sr);
            *fade = if on {
                (*fade + step).min(1.0)
            } else {
                (*fade - step).max(0.0)
            };
            let f = *fade;
            let (wl, wr) = rack.run_slot(m, l, r, p, 0.0);
            if f >= 1.0 {
                (l, r) = (wl, wr);
            } else {
                l += (wl - l) * f;
                r += (wr - r) * f;
            }
        }
        (l, r)
    }

    /// Empty rack, no matrix routes.
    fn eng() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(SR);
        e.fx_rack_init();
        for s in e.params.mod_slots.iter_mut() {
            *s = crate::modulation::ModSlot::default();
        }
        e
    }

    fn base() -> FxParams {
        eng().params.fx_params
    }

    fn render_rack(rack: &mut FxRack, p: &FxParams, n: usize) -> Vec<(f32, f32)> {
        (0..n)
            .map(|i| rack.process_sample(input(i).0, input(i).1, p, 0.0))
            .collect()
    }

    #[test]
    fn legacy_rack_runs_bit_exact_through_the_slot_rack() {
        let mut e = BassSynthEngine::new(SR);
        for (i, preset) in FX_RACK_PRESETS.iter().enumerate() {
            e.apply_fx_rack_preset(i);
            let p = e.params.fx_params;
            assert!(e.fx.slots.is_empty());
            for bus in 0..3u8 {
                let (mut a, mut b) = (FxRack::new(SR), FxRack::new(SR));
                for k in 0..3000 {
                    let (l, r) = input(k);
                    let x = a.run_bus(bus, l, r, &p, 0.0);
                    let y = frozen_bus(&mut b, bus, l, r, &p);
                    assert_eq!(x.0.to_bits(), y.0.to_bits(), "{} bus {bus} at {k}", preset.name);
                    assert_eq!(x.1.to_bits(), y.1.to_bits(), "{} bus {bus} at {k}", preset.name);
                }
            }
        }
    }

    #[test]
    fn legacy_patch_maps_to_slots_bit_exact() {
        let mut src = BassSynthEngine::new(SR);
        let i = FX_RACK_PRESETS.iter().position(|p| p.name == "Dub Delay").unwrap();
        src.apply_fx_rack_preset(i);
        let bus = (0..3u8).find(|&b| !src.fx_slots(b).is_empty()).unwrap();
        let text = src.export_patch();
        assert!(!text.contains(LINE_PREFIX));
        let (mut a, mut b) = (BassSynthEngine::new(SR), BassSynthEngine::new(SR));
        assert!(a.import_patch(&text) && b.import_patch(&text));
        for bus in 0..3u8 {
            let prim: Vec<SlotRef> = a.fx_rack_visible(bus).into_iter().map(SlotRef::Primary).collect();
            assert_eq!(a.fx_slots(bus), prim);
        }
        assert!(b.fx_slot_duplicate(bus, 0));
        assert!(!b.fx.slots.is_empty());
        assert!(b.fx_slot_remove(bus, 1));
        assert!(b.fx.slots.is_empty());
        let (mut ra, mut rb) = (FxRack::new(SR), FxRack::new(SR));
        assert_eq!(
            render_rack(&mut ra, &a.params.fx_params, 6000),
            render_rack(&mut rb, &b.params.fx_params, 6000)
        );
    }

    fn delay_params() -> FxParams {
        let mut p = base();
        p.delay_enabled = true;
        p.delay_mix = 0.5;
        p.delay_feedback = 0.0;
        p.set_x2(X2_DLY, 0.0);
        p.set_x2(X2_DLY + 5, 0.0);
        p.delay_time_ms = 100.0;
        p.set_x2(X2_DLY + 9, 1.0);
        p.set_x2(X2_DLY + 8, 2000.0);
        p.set_x2(X2_BYPASS + M_DELAY as usize, 0.0);
        p
    }

    #[test]
    fn two_delays_run_in_series() {
        let p = delay_params();
        let mut one = FxRack::new(SR);
        let mut two = FxRack::new(SR);
        assert!(two.slots.duplicate(&p, 0, 0, SR));
        assert_eq!(
            two.slots.bus_list(&p, 0),
            vec![SlotRef::Primary(M_DELAY), SlotRef::Copy(0)]
        );
        let n = 15_000;
        let imp = |rack: &mut FxRack| -> Vec<f32> {
            (0..n)
                .map(|i| rack.process_sample(if i == 0 { 0.5 } else { 0.0 }, 0.0, &p, 0.0).0)
                .collect()
        };
        let (a, b) = (imp(&mut one), imp(&mut two));
        let echo = (0.1 * SR) as usize;
        let energy = |x: &[f32], at: usize| x[at.saturating_sub(200)..at + 200].iter().map(|v| v * v).sum::<f32>();
        assert!(energy(&a, echo) > 1e-4);
        assert!(energy(&a, 2 * echo) < 1e-9, "one delay without feedback echoes once");
        assert!(energy(&b, 2 * echo) > 1e-5, "the copy echoes the first echo again");
        assert!(energy(&b, 3 * echo) < 1e-9);
    }

    #[test]
    fn duplicate_copies_params_not_modulation_and_runs_after_its_source() {
        let mut e = eng();
        e.fx_slot_add(M_EQ as usize, 0);
        e.fx_slot_add(M_DELAY as usize, 0);
        e.set_param(1471, 6.0);
        assert!(e.fx_slot_duplicate(0, 0));
        assert_eq!(
            e.fx_slots(0),
            vec![SlotRef::Primary(M_EQ), SlotRef::Copy(0), SlotRef::Primary(M_DELAY)]
        );
        let c = &e.fx.slots.copies[0];
        assert_eq!((c.kind, c.params.get_id(1471)), (M_EQ, Some(6.0)));
        assert!(e.fx_slot_duplicate(0, 1));
        assert_eq!(e.fx_slots(0)[2], SlotRef::Copy(1));
        assert!(e.fx_slot_add(M_DELAY as usize, 0), "a second delay is a copy");
        assert_eq!(e.fx_slots(0).len(), 5);
        assert_eq!(e.fx_slot_code(0, 4), (M_DELAY as i32) + crate::fx_rack::SLOT_COPY);
        assert!(!e.fx_slot_can_add(M_CONV as usize) || !e.fx_in_rack(M_CONV as usize));
        e.fx_slot_add(M_CONV as usize, 0);
        assert!(!e.fx_slot_can_add(M_CONV as usize));
        assert!(!e.fx_slot_add(M_CONV as usize, 0));
    }

    #[test]
    fn move_bus_bypass_and_remove_edit_the_slot_list() {
        let mut e = eng();
        e.fx_slot_add(M_EQ as usize, 0);
        e.fx_slot_add(M_COMP as usize, 0);
        e.fx_slot_duplicate(0, 0);
        assert!(e.fx_slot_move(0, 1, 2));
        assert_eq!(
            e.fx_slots(0),
            vec![SlotRef::Primary(M_EQ), SlotRef::Primary(M_COMP), SlotRef::Copy(0)]
        );
        assert!(e.fx_slot_move(0, 2, 0));
        assert_eq!(
            e.fx_slots(0),
            vec![SlotRef::Copy(0), SlotRef::Primary(M_EQ), SlotRef::Primary(M_COMP)]
        );
        assert!(e.fx_slot_move(0, 2, 0));
        assert_eq!(e.fx_rack_visible(0), vec![M_COMP, M_EQ]);
        assert_eq!(e.fx_slots(0)[1], SlotRef::Copy(0));
        assert!(e.fx_slot_bypass(0, 1));
        assert!(e.fx_slot_code(0, 1) & crate::fx_rack::SLOT_BYPASSED != 0);
        assert!(e.fx_slot_set_bus(0, 1, 2));
        assert_eq!(e.fx_slots(2), vec![SlotRef::Copy(0)]);
        assert!(e.fx_slot_remove(2, 0));
        assert!(e.fx.slots.is_empty());
        assert_eq!(e.fx.slots.copies.capacity(), MAX_COPIES);
    }

    /// Params with module `m` switched on and moving, alone on MAIN.
    fn kind_params(m: u8) -> FxParams {
        let mut e = eng();
        e.fx_slot_add(m as usize, 0);
        let mut p = e.params.fx_params;
        p.dist_mix = 0.7;
        p.dist_drive = 0.6;
        p.hyper_mix = 0.5;
        p.ott_depth = 0.6;
        p.delay_mix = 0.4;
        p.set_ext(X_CHO + 3, 0.5);
        p.set_ext(X_REV + 4, 0.4);
        p.set_ext(X_EQ + 1, 6.0);
        p.set_ext(X_SHF + 1, 30.0);
        p.set_x2(X2_UTL + 6, 1.6);
        p
    }

    #[test]
    fn focus_swaps_a_copy_in_without_changing_the_sound() {
        for m in 0..FX_MODULES as u8 {
            if !copyable(m) {
                continue;
            }
            let p0 = kind_params(m);
            let mut a = FxRack::new(SR);
            let mut b = FxRack::new(SR);
            let pa = p0;
            let mut pb = p0;
            for r in [&mut a, &mut b] {
                assert!(r.slots.duplicate(&p0, 0, 0, SR));
                r.slots.copies[0].params.set_id(fx_level_id(m as usize), -3.0);
            }
            for i in 0..6000 {
                if i == 2500 {
                    assert!(b.slot_focus(&mut pb, 0, 1), "{m}");
                    assert_eq!(pb.x2[X2_LEVEL + m as usize], -3.0, "{m}");
                    assert_eq!(
                        b.slots.bus_list(&pb, 0),
                        vec![SlotRef::Copy(0), SlotRef::Primary(m)],
                        "{m}"
                    );
                }
                let (l, r) = input(i);
                let x = a.process_sample(l, r, &pa, 0.0);
                let y = b.process_sample(l, r, &pb, 0.0);
                assert_eq!(
                    (x.0.to_bits(), x.1.to_bits()),
                    (y.0.to_bits(), y.1.to_bits()),
                    "kind {m} at {i}"
                );
            }
        }
    }

    #[test]
    fn focus_takes_a_copy_over_when_its_primary_is_out_of_the_rack() {
        let mut e = eng();
        e.fx_slot_add(M_DELAY as usize, 1);
        e.fx_slot_duplicate(1, 0);
        e.fx_slot_remove(1, 0);
        assert_eq!(e.fx_slots(1), vec![SlotRef::Copy(0)]);
        assert!(e.fx_slot_focus(1, 0));
        assert_eq!(e.fx_slots(1), vec![SlotRef::Primary(M_DELAY)]);
        assert!(e.fx.slots.is_empty());
        assert!(!e.fx_slot_focus(1, 0), "a primary has nothing to swap with");
    }

    #[test]
    fn focus_is_refused_while_the_matrix_drives_the_module() {
        let mut e = eng();
        e.fx_slot_add(M_DELAY as usize, 0);
        e.fx_slot_duplicate(0, 0);
        e.params.mod_slots[0].dest = 286;
        assert!(!e.fx_slot_focus(0, 1));
        e.params.mod_slots[0].dest = 0;
        assert!(e.fx_slot_focus(0, 1));
    }

    #[test]
    fn copies_survive_a_patch_and_render_the_same() {
        let mut e = eng();
        e.fx_slot_add(M_DIST as usize, 0);
        e.fx_slot_add(M_DELAY as usize, 0);
        e.fx_slot_duplicate(0, 1);
        e.fx_slot_duplicate(0, 0);
        e.fx_slot_set_bus(0, 1, 1);
        e.set_param(2058, 0.5);
        let dc = e.fx.slots.copies.iter().position(|c| c.kind == M_DELAY).unwrap();
        e.fx.slots.copies[dc].params.set_id(284, 333.3);
        let text = e.export_patch();
        assert_eq!(text.matches(LINE_PREFIX).count(), 2);
        let mut f = BassSynthEngine::new(SR);
        assert!(f.import_patch(&text));
        assert_eq!(f.fx.slots.to_lines(), e.fx.slots.to_lines());
        for b in 0..3 {
            assert_eq!(f.fx_slots(b), e.fx_slots(b));
        }
        let (mut ra, mut rb) = (FxRack::new(SR), FxRack::new(SR));
        ra.slots = core::mem::take(&mut e.fx.slots);
        rb.slots = core::mem::take(&mut f.fx.slots);
        ra.slots.reset();
        rb.slots.reset();
        assert_eq!(
            render_rack(&mut ra, &e.params.fx_params, 6000),
            render_rack(&mut rb, &f.params.fx_params, 6000)
        );
        let mut g = eng();
        g.fx_slot_add(M_EQ as usize, 0);
        assert!(g.fx_slot_add(M_EQ as usize, 0));
        assert!(!g.fx.slots.is_empty());
        assert!(g.import_patch(&src_without_copies()));
        assert!(g.fx.slots.is_empty(), "a patch replaces the copies");
    }

    fn src_without_copies() -> String {
        BassSynthEngine::new(SR).export_patch()
    }

    #[test]
    fn copies_round_trip_through_numbers() {
        let mut e = eng();
        e.fx_slot_add(M_DELAY as usize, 0);
        e.fx_slot_duplicate(0, 0);
        e.fx_slot_add(M_REVERB as usize, 1);
        e.fx_slot_add(M_REVERB as usize, 1);
        e.fx_slot_move(1, 1, 0);
        let data = e.fx.slots.to_floats();
        let mut src = &data[..];
        assert_eq!(SlotRack::read_floats(&mut src).as_deref(), Some(&data[..]));
        assert!(src.is_empty());
        let mut f = eng();
        f.fx_load_copies(&data);
        assert_eq!(f.fx.slots.to_lines(), e.fx.slots.to_lines());
        assert!(SlotRack::read_floats(&mut &data[..data.len() - 1]).is_none());
        assert!(SlotRack::read_floats(&mut &[99.0][..]).is_none());
    }

    #[test]
    fn undo_restores_the_copies() {
        let mut e = eng();
        e.fx_slot_add(M_EQ as usize, 0);
        let before = crate::history::Snapshot::capture(&e, false);
        e.fx_slot_duplicate(0, 0);
        assert_eq!(e.fx.slots.copies.len(), 1);
        before.apply(&mut e, &[]);
        assert!(e.fx.slots.is_empty());
    }

    #[test]
    fn rack_init_and_bus_clear_drop_copies() {
        let mut e = eng();
        e.fx_slot_add(M_EQ as usize, 0);
        e.fx_slot_add(M_EQ as usize, 1);
        e.fx_slot_add(M_EQ as usize, 2);
        e.fx_bus_clear(1);
        assert_eq!(e.fx.slots.copies.len(), 1);
        e.fx_bus_bypass_toggle(2);
        assert!(e.fx_slot_code(2, 0) & crate::fx_rack::SLOT_BYPASSED != 0);
        e.fx_rack_init();
        assert!(e.fx.slots.is_empty());
    }
}

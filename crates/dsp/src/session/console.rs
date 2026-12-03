// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/pan.rs, crates/mix/src/routing.rs, crates/mix/src/click.rs, crates/dsp/src/offline.rs, craft-libs crates/scraft-format/src/mixer.rs
//! Console features around the strips: pan laws, trim and polarity, solo safe and solo modes,
//! VCA groups, mixer snapshots, click settings, the meter map and clip fade shapes.

use super::strip::Strip;
use super::timesig::{MeterEvent, MeterMap};
use super::{Session, Track, MASTER_ID, MAX_TRACKS, NUM_CHAINS, PPQN, SEND_A};

pub const LAW_BALANCE: u8 = 0;
pub const LAW_M3: u8 = 1;
pub const LAW_M4_5: u8 = 2;
pub const LAW_M6: u8 = 3;

pub const SOLO_SIP: u8 = 0;
pub const SOLO_AFL: u8 = 1;
pub const SOLO_PFL: u8 = 2;

pub const MON_AUTO: u8 = 0;
pub const MON_IN: u8 = 1;
pub const MON_OFF: u8 = 2;

pub const MAX_VCA: usize = 8;
pub const MAX_SNAPS: usize = 8;

pub const FADE_CURVE: u8 = 0;
pub const FADE_LINEAR: u8 = 1;
pub const FADE_EQUAL_POWER: u8 = 2;
pub const FADE_S_CURVE: u8 = 3;
pub const FADE_EXP: u8 = 4;
pub const FADE_LOG: u8 = 5;

const TAG: &[u8; 4] = b"BSC1";
const AUTO_TAG: &[u8; 4] = b"BSA1";

/// Left/right gains for `pan` -1..1. Balance keeps 0 dB at centre and fades the far side;
/// the other laws are constant-power curves reaching -3, -4.5 or -6 dB at centre.
#[inline]
pub fn pan_gains(pan: f32, law: u8) -> (f32, f32) {
    let pan = if pan.is_nan() { 0.0 } else { pan.clamp(-1.0, 1.0) };
    let center_db = match law {
        LAW_M3 => -3.0,
        LAW_M4_5 => -4.5,
        LAW_M6 => -6.0,
        _ => return ((1.0 - pan).min(1.0), (1.0 + pan).min(1.0)),
    };
    let theta = (pan + 1.0) * core::f32::consts::FRAC_PI_4;
    let (l, r) = (theta.cos().max(0.0), theta.sin().max(0.0));
    let exp = center_db / -3.010_3;
    let l = if pan <= -1.0 { 1.0 } else { l.powf(exp) };
    let r = if pan >= 1.0 { 1.0 } else { r.powf(exp) };
    (l, r)
}

/// Fader taper: position 0..1 to dB (-144 = off, top +12).
pub fn fader_pos_to_db(pos: f32) -> f32 {
    let p = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.0 };
    if p <= 0.0 {
        return -144.0;
    }
    if p >= 0.25 {
        -24.0 + (p - 0.25) / 0.75 * 36.0
    } else {
        -24.0 - (1.0 - p / 0.25).powf(1.5) * 120.0
    }
}

pub fn fader_db_to_pos(db: f32) -> f32 {
    let db = if db.is_finite() { db } else { -144.0 };
    if db <= -144.0 {
        return 0.0;
    }
    if db >= -24.0 {
        (0.25 + (db.min(12.0) + 24.0) / 36.0 * 0.75).min(1.0)
    } else {
        let x = ((-24.0 - db) / 120.0).clamp(0.0, 1.0).powf(1.0 / 1.5);
        ((1.0 - x) * 0.25).max(0.0)
    }
}

/// Fade-in gain at `t` 0..1 for a fade shape (`FADE_*`, not `FADE_CURVE`).
#[inline]
pub fn fade_shape_gain(shape: u8, t: f32) -> f32 {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    const K: f32 = 4.0;
    match shape {
        FADE_EQUAL_POWER => (t * core::f32::consts::FRAC_PI_2).sin(),
        FADE_S_CURVE => 0.5 - 0.5 * (t * core::f32::consts::PI).cos(),
        FADE_EXP => ((K * t).exp() - 1.0) / (K.exp() - 1.0),
        FADE_LOG => (1.0 + (K.exp() - 1.0) * t).ln() / K,
        _ => t,
    }
}

pub fn db_to_lin(db: f32) -> f32 {
    if db <= -144.0 {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub fn lin_to_db(g: f32) -> f32 {
    if g <= 0.0 {
        -144.0
    } else {
        (20.0 * g.log10()).max(-144.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vca {
    pub gain: f32,
    pub mute: bool,
    pub solo: bool,
}

impl Default for Vca {
    fn default() -> Self {
        Self { gain: 1.0, mute: false, solo: false }
    }
}

#[derive(Clone)]
pub struct MixSnap {
    pub strips: [Strip; NUM_CHAINS],
    pub vcas: [Vca; MAX_VCA],
}

pub struct Console {
    pub vcas: [Vca; MAX_VCA],
    pub solo_mode: u8,
    pub pan_law: u8,
    pub snaps: Vec<Option<Box<MixSnap>>>,
    pub meters: MeterMap,
    soloed: u32,
    pub(super) listen: bool,
}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

impl Console {
    pub fn new() -> Self {
        Self { vcas: [Vca::default(); MAX_VCA], solo_mode: SOLO_SIP, pan_law: LAW_BALANCE, snaps: (0..MAX_SNAPS).map(|_| None).collect(), meters: MeterMap::new(), soloed: 0, listen: false }
    }

    #[inline]
    fn vca(&self, v: i8) -> Option<Vca> {
        if v >= 0 {
            self.vcas.get(v as usize).copied()
        } else {
            None
        }
    }

    /// Per sample before the faders move: VCA gains, solo state; returns the audible tracks.
    #[inline]
    pub fn update(&mut self, tracks: &mut [Track]) -> u32 {
        let mut soloed = 0u32;
        for (i, t) in tracks.iter_mut().enumerate().take(32) {
            if !t.used {
                continue;
            }
            let v = self.vca(t.strip.vca);
            t.strip.vca_gain = v.map_or(1.0, |v| v.gain);
            t.strip.law = self.pan_law;
            if t.strip.solo || v.is_some_and(|v| v.solo) {
                soloed |= 1 << i;
            }
        }
        let sip = self.solo_mode == SOLO_SIP;
        let solo_mutes = soloed != 0 && sip;
        let mut mask = 0u32;
        for (i, t) in tracks.iter().enumerate().take(32) {
            if !t.used {
                continue;
            }
            let muted = t.strip.mute || self.vca(t.strip.vca).is_some_and(|v| v.mute);
            if !muted && (!solo_mutes || soloed & (1 << i) != 0 || t.strip.safe) {
                mask |= 1 << i;
            }
        }
        self.soloed = soloed;
        self.listen = soloed != 0 && !sip;
        mask
    }

    /// AFL / PFL: whether track `i` feeds the listen bus, and from before the fader.
    #[inline]
    pub fn listens(&self, i: usize) -> Option<bool> {
        (self.listen && i < 32 && self.soloed & (1 << i) != 0).then_some(self.solo_mode == SOLO_PFL)
    }

    /// Count-in beats per bar and quarter notes per beat at `tick`.
    pub fn count_in_meter(&self, tick: f64, beats_per_bar: u32) -> (u32, f64) {
        if self.meters.is_default() {
            return (beats_per_bar.max(1), 1.0);
        }
        let m = self.meters.at(tick.max(0.0) as i64);
        (m.num.max(1), 4.0 / m.den.max(1) as f64)
    }

    /// Whether a click falls in ticks [lo, hi) and whether it is the bar's first beat.
    #[inline]
    pub fn click_beat(&self, lo: f64, hi: f64, beats_per_bar: u32) -> Option<bool> {
        const E: f64 = 1e-6;
        if self.meters.is_default() {
            let k = ((lo - E) / PPQN).ceil();
            if k * PPQN < hi - E {
                return Some(k.rem_euclid(beats_per_bar.max(1) as f64) == 0.0);
            }
            return None;
        }
        self.meters.beat_in(lo - E, hi - E).map(|(_, acc)| acc)
    }
}

fn chan_strip(s: &Session, id: usize) -> Option<&Strip> {
    if id == MASTER_ID {
        return Some(&s.master.strip);
    }
    if id >= SEND_A {
        return s.sends.get(id - SEND_A).map(|b| &b.strip);
    }
    s.tracks.get(id).map(|t| &t.strip)
}

fn chan_strip_mut(s: &mut Session, id: usize) -> Option<&mut Strip> {
    if id == MASTER_ID {
        return Some(&mut s.master.strip);
    }
    if id >= SEND_A {
        return s.sends.get_mut(id - SEND_A).map(|b| &mut b.strip);
    }
    s.tracks.get_mut(id).map(|t| &mut t.strip)
}

pub const CH_TRIM_DB: u32 = 0;
pub const CH_INVERT: u32 = 1;
pub const CH_SAFE: u32 = 2;
pub const CH_VCA: u32 = 3;
pub const CH_MONITOR: u32 = 4;
pub const CH_MIDI_CH: u32 = 5;
pub const CH_FADER_POS: u32 = 6;

impl Session {
    /// Channel settings (`CH_*`) of a track, return or the master.
    pub fn chan_set(&mut self, id: usize, field: u32, v: f32) -> bool {
        if !v.is_finite() || (id < MAX_TRACKS && !self.tracks[id].used) {
            return false;
        }
        let track = id < MAX_TRACKS;
        let Some(st) = chan_strip_mut(self, id) else { return false };
        match field {
            CH_TRIM_DB => st.trim = db_to_lin(v.clamp(-144.0, 24.0)),
            CH_INVERT => st.invert = v >= 0.5,
            CH_SAFE => st.safe = v >= 0.5,
            CH_VCA if track => st.vca = if v < 0.0 { -1 } else { (v as usize).min(MAX_VCA - 1) as i8 },
            CH_MONITOR if track => st.monitor = (v as u8).min(MON_OFF),
            CH_MIDI_CH if track => st.midi_ch = (v.max(0.0) as u8).min(16),
            CH_FADER_POS => st.gain = db_to_lin(fader_pos_to_db(v)).min(4.0),
            _ => return false,
        }
        true
    }

    pub fn chan_get(&self, id: usize, field: u32) -> f32 {
        let Some(st) = chan_strip(self, id) else { return 0.0 };
        match field {
            CH_TRIM_DB => lin_to_db(st.trim),
            CH_INVERT => st.invert as u8 as f32,
            CH_SAFE => st.safe as u8 as f32,
            CH_VCA => st.vca as f32,
            CH_MONITOR => st.monitor as f32,
            CH_MIDI_CH => st.midi_ch as f32,
            CH_FADER_POS => fader_db_to_pos(lin_to_db(st.gain)),
            _ => 0.0,
        }
    }

    /// VCA group field 0 gain (linear 0..4), 1 mute, 2 solo.
    pub fn vca_set(&mut self, g: usize, field: u32, v: f32) -> bool {
        let Some(x) = self.console.vcas.get_mut(g) else { return false };
        if !v.is_finite() {
            return false;
        }
        match field {
            0 => x.gain = v.clamp(0.0, 4.0),
            1 => x.mute = v >= 0.5,
            2 => x.solo = v >= 0.5,
            _ => return false,
        }
        true
    }

    pub fn vca_get(&self, g: usize, field: u32) -> f32 {
        let Some(x) = self.console.vcas.get(g) else { return 0.0 };
        match field {
            0 => x.gain,
            1 => x.mute as u8 as f32,
            2 => x.solo as u8 as f32,
            _ => 0.0,
        }
    }

    /// Tracks assigned to VCA group `g` as a bit mask.
    pub fn vca_members(&self, g: usize) -> u32 {
        let mut m = 0;
        for (i, t) in self.tracks.iter().enumerate() {
            if t.used && t.strip.vca >= 0 && t.strip.vca as usize == g {
                m |= 1 << i;
            }
        }
        m
    }

    pub fn set_pan_law(&mut self, law: u8) {
        let law = law.min(LAW_M6);
        self.console.pan_law = law;
        for t in &mut self.tracks {
            t.strip.law = law;
        }
        for b in &mut self.sends {
            b.strip.law = law;
        }
        self.master.strip.law = law;
    }

    pub fn set_solo_mode(&mut self, mode: u8) {
        self.console.solo_mode = mode.min(SOLO_PFL);
    }

    /// Exclusive solo: solos `id` and clears every other track's and group's solo.
    pub fn solo_exclusive(&mut self, id: usize) -> bool {
        if !self.tracks.get(id).is_some_and(|t| t.used) {
            return false;
        }
        for (i, t) in self.tracks.iter_mut().enumerate() {
            t.strip.solo = i == id;
        }
        for v in &mut self.console.vcas {
            v.solo = false;
        }
        true
    }

    /// Clears every solo (0) or every mute (1) on tracks, returns and groups; returns how many changed.
    pub fn clear_switches(&mut self, mutes: bool) -> usize {
        let mut n = 0;
        let mut clear = |b: &mut bool| {
            n += *b as usize;
            *b = false;
        };
        for t in self.tracks.iter_mut().filter(|t| t.used) {
            clear(if mutes { &mut t.strip.mute } else { &mut t.strip.solo });
        }
        for b in &mut self.sends {
            clear(if mutes { &mut b.strip.mute } else { &mut b.strip.solo });
        }
        for v in &mut self.console.vcas {
            clear(if mutes { &mut v.mute } else { &mut v.solo });
        }
        n
    }

    /// Stores the mixer (every channel's settings and the groups) in snapshot `slot`.
    pub fn snap_store(&mut self, slot: usize) -> bool {
        if slot >= MAX_SNAPS {
            return false;
        }
        let mut strips = [Strip::default(); NUM_CHAINS];
        for (i, st) in strips.iter_mut().enumerate() {
            if let Some(s) = chan_strip(self, i) {
                st.assign_params(s, u32::MAX);
            }
        }
        self.console.snaps[slot] = Some(Box::new(MixSnap { strips, vcas: self.console.vcas }));
        true
    }

    /// Recalls snapshot `slot`: `what` bits 1 levels, 2 pan, 4 mute/solo/safe, 8 sends, 16 trim and
    /// polarity, 32 VCA assignments, 64 VCA groups. Faders glide to the recalled values.
    pub fn snap_recall(&mut self, slot: usize, what: u32) -> bool {
        let Some(Some(snap)) = self.console.snaps.get(slot).cloned() else { return false };
        for (i, src) in snap.strips.iter().enumerate() {
            if let Some(st) = chan_strip_mut(self, i) {
                st.assign_params(src, what);
            }
        }
        if what & 64 != 0 {
            self.console.vcas = snap.vcas;
        }
        true
    }

    pub fn snap_clear(&mut self, slot: usize) -> bool {
        self.console.snaps.get_mut(slot).is_some_and(|s| s.take().is_some())
    }

    /// Bit mask of the stored snapshots.
    pub fn snap_used(&self) -> u32 {
        self.console.snaps.iter().enumerate().filter(|(_, s)| s.is_some()).fold(0, |m, (i, _)| m | 1 << i)
    }

    /// Click field 0 accent pitch (MIDI note), 1 beat pitch, 2 accent level 0..1, 3 beat level,
    /// 4 only while recording.
    pub fn click_set(&mut self, field: u32, v: f32) -> bool {
        if !v.is_finite() {
            return false;
        }
        let m = &mut self.metronome;
        let hz = |n: f32| 440.0 * ((n.clamp(0.0, 127.0) - 69.0) / 12.0).exp2();
        match field {
            0 => m.accent_hz = hz(v),
            1 => m.normal_hz = hz(v),
            2 => m.accent_lvl = v.clamp(0.0, 1.0),
            3 => m.normal_lvl = v.clamp(0.0, 1.0),
            4 => m.rec_only = v >= 0.5,
            _ => return false,
        }
        true
    }

    pub fn click_get(&self, field: u32) -> f32 {
        let m = &self.metronome;
        let note = |hz: f32| 69.0 + 12.0 * (hz.max(1.0) / 440.0).log2();
        match field {
            0 => note(m.accent_hz),
            1 => note(m.normal_hz),
            2 => m.accent_lvl,
            3 => m.normal_lvl,
            4 => m.rec_only as u8 as f32,
            _ => 0.0,
        }
    }

    /// Fade shapes (`FADE_*`) of an audio clip; a negative value leaves that side as it is.
    pub fn clip_fade_shape(&mut self, clip: usize, fade_in: i32, fade_out: i32) -> bool {
        let Some(Some(c)) = self.audio_clips.get_mut(clip) else { return false };
        if fade_in >= 0 {
            c.fade_in_shape = (fade_in as u8).min(FADE_LOG);
        }
        if fade_out >= 0 {
            c.fade_out_shape = (fade_out as u8).min(FADE_LOG);
        }
        true
    }

    /// Sets the meter at the bar line at or before `tick`.
    pub fn meter_set(&mut self, tick: f64, num: u32, den: u32) -> bool {
        tick.is_finite() && self.console.meters.set(tick.max(0.0) as i64, num, den)
    }

    pub fn meter_remove(&mut self, tick: f64) -> bool {
        tick.is_finite() && self.console.meters.remove(tick as i64)
    }

    /// Meter changes as (tick, numerator, denominator) triples into `out`; returns the count.
    pub fn meter_list(&self, out: &mut [f32]) -> usize {
        let mut n = 0;
        for (e, o) in self.console.meters.meters().iter().zip(out.chunks_exact_mut(3)) {
            o[0] = e.tick as f32;
            o[1] = e.num as f32;
            o[2] = e.den as f32;
            n += 1;
        }
        n
    }

    /// (bar, beat, tick within beat) at `tick`.
    pub fn bar_beat_at(&self, tick: f64) -> [f64; 3] {
        let b = self.console.meters.bar_beat(tick.floor() as i64);
        [b.bar as f64, b.beat as f64, b.tick as f64 + tick.fract()]
    }

    pub fn bar_start_tick(&self, bar: i64) -> f64 {
        self.console.meters.bar_start(bar) as f64
    }

    pub(super) fn console_put(&self, out: &mut Vec<u8>) {
        let c = &self.console;
        let default_chan = (0..NUM_CHAINS).all(|i| chan_strip(self, i).map_or(true, |s| s.trim == 1.0 && !s.invert && !s.safe && s.vca < 0 && s.monitor == 0 && s.midi_ch == 0));
        let shapes: Vec<(u32, u8, u8)> =
            self.audio_clips.iter().enumerate().filter_map(|(i, c)| c.as_ref().filter(|c| c.fade_in_shape != 0 || c.fade_out_shape != 0).map(|c| (i as u32, c.fade_in_shape, c.fade_out_shape))).collect();
        let m = &self.metronome;
        let default_click = m.accent_hz == 2000.0 && m.normal_hz == 1200.0 && m.accent_lvl == 1.0 && m.normal_lvl == 0.6 && !m.rec_only;
        if default_chan && shapes.is_empty() && default_click && c.pan_law == 0 && c.solo_mode == 0 && c.meters.is_default() && c.vcas.iter().all(|v| *v == Vca::default()) && c.snaps.iter().all(Option::is_none) {
            return;
        }
        let start = out.len();
        out.push(1);
        out.push(c.pan_law);
        out.push(c.solo_mode);
        for i in 0..NUM_CHAINS {
            let s = chan_strip(self, i).copied().unwrap_or_default();
            put_chan(out, &s);
        }
        put_vcas(out, &c.vcas);
        for v in [m.accent_hz, m.normal_hz, m.accent_lvl, m.normal_lvl] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(m.rec_only as u8);
        out.extend_from_slice(&(c.meters.meters().len() as u32).to_le_bytes());
        for e in c.meters.meters() {
            out.extend_from_slice(&e.tick.to_le_bytes());
            out.extend_from_slice(&e.num.to_le_bytes());
            out.extend_from_slice(&e.den.to_le_bytes());
        }
        for s in &c.snaps {
            match s {
                Some(s) => {
                    out.push(1);
                    for st in &s.strips {
                        out.extend_from_slice(&st.gain.to_le_bytes());
                        out.extend_from_slice(&st.pan.to_le_bytes());
                        out.extend_from_slice(&st.send[0].to_le_bytes());
                        out.extend_from_slice(&st.send[1].to_le_bytes());
                        out.push(st.mute as u8 | (st.solo as u8) << 1 | (st.send_pre[0] as u8) << 2 | (st.send_pre[1] as u8) << 3);
                        put_chan(out, st);
                    }
                    put_vcas(out, &s.vcas);
                }
                None => out.push(0),
            }
        }
        out.extend_from_slice(&(shapes.len() as u32).to_le_bytes());
        for (i, a, b) in shapes {
            out.extend_from_slice(&i.to_le_bytes());
            out.push(a);
            out.push(b);
        }
        let len = (out.len() - start) as u32;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(TAG);
    }

    /// Reads the console section of a document (defaults when it has none).
    pub(super) fn console_from_doc(&mut self, doc: &[u8]) {
        let body = section(doc);
        self.console = Console::new();
        let m = &mut self.metronome;
        (m.accent_hz, m.normal_hz, m.accent_lvl, m.normal_lvl, m.rec_only) = (2000.0, 1200.0, 1.0, 0.6, false);
        for c in self.audio_clips.iter_mut().flatten() {
            c.fade_in_shape = 0;
            c.fade_out_shape = 0;
        }
        let mut chans = [Strip::default(); NUM_CHAINS];
        if let Some(b) = body {
            let _ = self.console_read(b, &mut chans);
        }
        for (i, src) in chans.iter().enumerate() {
            if let Some(st) = chan_strip_mut(self, i) {
                st.assign_params(src, 16 | 32);
                st.safe = src.safe;
                st.monitor = src.monitor;
                st.midi_ch = src.midi_ch;
            }
        }
        let law = self.console.pan_law;
        self.set_pan_law(law);
    }

    fn console_read(&mut self, b: &[u8], chans: &mut [Strip; NUM_CHAINS]) -> Option<()> {
        let mut r = Rd { b, i: 0 };
        if r.u8()? != 1 {
            return None;
        }
        self.console.pan_law = r.u8()?.min(LAW_M6);
        self.console.solo_mode = r.u8()?.min(SOLO_PFL);
        for c in chans.iter_mut() {
            get_chan(&mut r, c)?;
        }
        self.console.vcas = get_vcas(&mut r)?;
        let m = &mut self.metronome;
        m.accent_hz = r.f32()?.clamp(20.0, 12_000.0);
        m.normal_hz = r.f32()?.clamp(20.0, 12_000.0);
        m.accent_lvl = r.f32()?.clamp(0.0, 1.0);
        m.normal_lvl = r.f32()?.clamp(0.0, 1.0);
        m.rec_only = r.u8()? != 0;
        let n = r.u32()? as usize;
        if n > super::timesig::MAX_METERS {
            return None;
        }
        let mut ev = Vec::with_capacity(n);
        for _ in 0..n {
            ev.push(MeterEvent { tick: r.i64()?, num: r.u32()?, den: r.u32()? });
        }
        self.console.meters = MeterMap::from_events(&ev);
        for k in 0..MAX_SNAPS {
            if r.u8()? == 0 {
                continue;
            }
            let mut strips = [Strip::default(); NUM_CHAINS];
            for st in strips.iter_mut() {
                st.gain = r.f32()?.clamp(0.0, 4.0);
                st.pan = r.f32()?.clamp(-1.0, 1.0);
                st.send = [r.f32()?.clamp(0.0, 4.0), r.f32()?.clamp(0.0, 4.0)];
                let f = r.u8()?;
                st.mute = f & 1 != 0;
                st.solo = f & 2 != 0;
                st.send_pre = [f & 4 != 0, f & 8 != 0];
                get_chan(&mut r, st)?;
            }
            let vcas = get_vcas(&mut r)?;
            self.console.snaps[k] = Some(Box::new(MixSnap { strips, vcas }));
        }
        let n = r.u32()? as usize;
        for _ in 0..n.min(super::MAX_CLIPS) {
            let (i, a, b) = (r.u32()? as usize, r.u8()?, r.u8()?);
            if let Some(Some(c)) = self.audio_clips.get_mut(i) {
                c.fade_in_shape = a.min(FADE_LOG);
                c.fade_out_shape = b.min(FADE_LOG);
            }
        }
        Some(())
    }
}

fn put_chan(out: &mut Vec<u8>, s: &Strip) {
    out.extend_from_slice(&s.trim.to_le_bytes());
    out.push(s.invert as u8 | (s.safe as u8) << 1);
    out.push(s.vca as u8);
    out.push(s.monitor);
    out.push(s.midi_ch);
}

fn get_chan(r: &mut Rd, s: &mut Strip) -> Option<()> {
    s.trim = r.f32()?.clamp(0.0, 16.0);
    let f = r.u8()?;
    s.invert = f & 1 != 0;
    s.safe = f & 2 != 0;
    let v = r.u8()? as i8;
    s.vca = if v >= 0 && (v as usize) < MAX_VCA { v } else { -1 };
    s.monitor = r.u8()?.min(MON_OFF);
    s.midi_ch = r.u8()?.min(16);
    Some(())
}

fn put_vcas(out: &mut Vec<u8>, v: &[Vca; MAX_VCA]) {
    for x in v {
        out.extend_from_slice(&x.gain.to_le_bytes());
        out.push(x.mute as u8 | (x.solo as u8) << 1);
    }
}

fn get_vcas(r: &mut Rd) -> Option<[Vca; MAX_VCA]> {
    let mut v = [Vca::default(); MAX_VCA];
    for x in v.iter_mut() {
        x.gain = r.f32()?.clamp(0.0, 4.0);
        let f = r.u8()?;
        x.mute = f & 1 != 0;
        x.solo = f & 2 != 0;
    }
    Some(v)
}

/// The console section: it sits just before the automation trailer (or at the end).
fn section(doc: &[u8]) -> Option<&[u8]> {
    let mut end = doc.len();
    if end >= 8 && &doc[end - 4..] == AUTO_TAG {
        let len = u32::from_le_bytes(doc[end - 8..end - 4].try_into().ok()?) as usize;
        end = end.checked_sub(8 + len)?;
    }
    if end < 8 || &doc[end - 4..end] != TAG {
        return None;
    }
    let len = u32::from_le_bytes(doc[end - 8..end - 4].try_into().ok()?) as usize;
    doc.get(end.checked_sub(8 + len)?..end - 8)
}

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).and_then(|s| s.try_into().ok()).map(u32::from_le_bytes)
    }
    fn i64(&mut self) -> Option<i64> {
        self.take(8).and_then(|s| s.try_into().ok()).map(i64::from_le_bytes)
    }
    fn f32(&mut self) -> Option<f32> {
        self.take(4).and_then(|s| s.try_into().ok()).map(f32::from_le_bytes).filter(|v| v.is_finite())
    }
}

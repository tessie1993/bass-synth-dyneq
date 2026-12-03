// Ported from SoundCraft (MIT OR Apache-2.0), crates/dsp/src/plugins/*.rs
//! Device pack: rack modules 16-36 (24 subharmonic and 25 FDN reverb read `scfx::FX9`), params 3900-4199.

pub mod auto_pan;
pub mod dsp;
pub mod eq;
pub mod harmonic;
pub mod modulation;
pub mod strip;
pub mod utility;

use crate::scfx::fdn_reverb::FdnReverb;
use crate::scfx::subharmonic::SubHarmonic;
use crate::scfx::{fx9_fdn, fx9_is_switch, fx9_sub, FX9, FX9_LEN, X9_FDN};

pub const LIN: u8 = 0;
pub const LOG: u8 = 1;
pub const TOG: u8 = 2;
pub const CHO: u8 = 3;

/// A parameter: (min, max, default, kind).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct P {
    pub min: f32,
    pub max: f32,
    pub def: f32,
    pub kind: u8,
}

impl P {
    pub const fn new(min: f32, max: f32, def: f32, kind: u8) -> Self {
        Self { min, max, def, kind }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub sr: f32,
    pub bpm: f32,
    pub beats: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub playing: bool,
    pub tempo: f64,
    pub numerator: u32,
    pub denominator: u32,
    pub quarters: f64,
    pub bar_start: f64,
    pub bar: i64,
}

impl Default for Transport {
    fn default() -> Self {
        Self { playing: false, tempo: 120.0, numerator: 4, denominator: 4, quarters: 0.0, bar_start: 0.0, bar: 0 }
    }
}

pub const FIRST: u8 = 16;
pub const LAST: u8 = 36;
/// Module slots 16..=36.
pub const SLOTS: usize = 21;
pub const M_EQ1: u8 = 16;
pub const M_EQ7: u8 = 17;
pub const M_CHORUS2: u8 = 18;
pub const M_FLANGER2: u8 = 19;
pub const M_PHASER2: u8 = 20;
pub const M_MODDELAY: u8 = 21;
pub const M_RINGMOD: u8 = 22;
pub const M_SATURATOR: u8 = 23;
pub const M_SUBHARM: u8 = 24;
pub const M_FDNVERB: u8 = 25;
pub const M_LOFI: u8 = 26;
pub const M_RECTIFIER: u8 = 27;
pub const M_AUTOPAN: u8 = 28;
pub const M_PITCH: u8 = 29;
pub const M_STRIP: u8 = 30;
pub const M_TIMESHIFT: u8 = 31;
pub const M_GAIN: u8 = 32;
pub const M_TRIM: u8 = 33;
pub const M_INVERT: u8 = 34;
pub const M_DCREMOVE: u8 = 35;
pub const M_SIGGEN: u8 = 36;

pub const ID_BASE: u32 = 3900;
pub const ID_END: u32 = 4199;
pub const LEN: usize = 300;
pub const ON: usize = 0;
pub const BYPASS: usize = 25;
pub const LEVEL: usize = 50;
pub const BUS: usize = 75;
pub const SPLIT: usize = 100;
pub const ORDER: usize = 125;
pub const PLUG: usize = 150;

pub const FX9_ID_BASE: u32 = 4600;
pub const FX9_ID_END: u32 = 4639;

const NONE: [P; 0] = [];

/// Plugin parameters per slot (the subharmonic and FDN reverb keep theirs in `scfx::FX9`).
pub const SLOT_PARAMS: [&[P]; SLOTS] = [
    &eq::EQ1_PARAMS,
    &eq::EQ7_PARAMS,
    &modulation::CHORUS_PARAMS,
    &modulation::FLANGER_PARAMS,
    &modulation::PHASER_PARAMS,
    &modulation::DELAY_PARAMS,
    &modulation::RING_PARAMS,
    &harmonic::SAT_PARAMS,
    &NONE,
    &NONE,
    &harmonic::LOFI_PARAMS,
    &harmonic::RECT_PARAMS,
    &auto_pan::AUTOPAN_PARAMS,
    &utility::PITCH_PARAMS,
    &strip::STRIP_PARAMS,
    &utility::SHIFT_PARAMS,
    &utility::GAIN_PARAMS,
    &utility::TRIM_PARAMS,
    &NONE,
    &utility::DC_PARAMS,
    &utility::GEN_PARAMS,
];

const fn offsets() -> [usize; SLOTS + 1] {
    let mut o = [0usize; SLOTS + 1];
    o[0] = PLUG;
    let mut i = 0;
    while i < SLOTS {
        o[i + 1] = o[i] + SLOT_PARAMS[i].len();
        i += 1;
    }
    o
}

/// Index (id - 3900) of each slot's first plugin param; the last entry ends the table.
pub const OFFSETS: [usize; SLOTS + 1] = offsets();

const fn table() -> [P; LEN] {
    let mut t = [P::new(0.0, 1.0, 0.0, 4); LEN];
    let mut s = 0;
    while s < SLOTS {
        t[ON + s] = P::new(0.0, 1.0, 0.0, TOG);
        t[BYPASS + s] = P::new(0.0, 1.0, 0.0, TOG);
        t[LEVEL + s] = P::new(-24.0, 12.0, 0.0, LIN);
        t[BUS + s] = P::new(0.0, 2.0, 0.0, CHO);
        t[SPLIT + s] = P::new(0.0, 4.0, 0.0, CHO);
        t[ORDER + s] = P::new(0.0, LAST as f32, (FIRST as usize + s) as f32, 4);
        let ps = SLOT_PARAMS[s];
        let mut k = 0;
        while k < ps.len() {
            t[OFFSETS[s] + k] = ps[k];
            k += 1;
        }
        s += 1;
    }
    t
}

/// Every param of the block by `id - 3900`. Kind 4 marks routing and unused entries.
pub static TABLE: [P; LEN] = table();

pub fn defaults() -> [f32; LEN] {
    TABLE.map(|p| p.def)
}

/// Clamped value for block index `i`; NaN keeps the default.
pub fn clamp(i: usize, v: f32) -> f32 {
    let p = TABLE[i];
    if v.is_nan() {
        p.def
    } else {
        v.clamp(p.min, p.max)
    }
}

/// Matrix scaling for a pack param: Some((min, max, log)) for continuous ones.
pub fn mod_range(id: u32) -> Option<(f32, f32, bool)> {
    match id {
        ID_BASE..=ID_END => {
            let p = TABLE[(id - ID_BASE) as usize];
            match p.kind {
                LIN => Some((p.min, p.max, false)),
                LOG => Some((p.min, p.max, true)),
                _ => None,
            }
        }
        FX9_ID_BASE..=FX9_ID_END => {
            let i = (id - FX9_ID_BASE) as usize;
            let (min, max, _) = *FX9.get(i)?;
            match i {
                _ if fx9_is_switch(i) => None,
                17..=19 | 29..=35 | 37.. => None,
                10 | 12 => Some((min, max, true)),
                _ if i == X9_FDN + crate::scfx::fdn_reverb::FDN_LOWCUT => Some((min, max, true)),
                _ => Some((min, max, false)),
            }
        }
        _ => None,
    }
}

/// Button or selector handling for a pack param: Some((min, max, toggle)).
pub fn switch_range(id: u32) -> Option<(f32, f32, bool)> {
    match id {
        ID_BASE..=ID_END => {
            let p = TABLE[(id - ID_BASE) as usize];
            match p.kind {
                TOG => Some((0.0, 1.0, true)),
                CHO => Some((p.min, p.max, false)),
                _ => None,
            }
        }
        FX9_ID_BASE..=FX9_ID_END => {
            let i = (id - FX9_ID_BASE) as usize;
            let (min, max, _) = *FX9.get(i)?;
            match i {
                _ if !fx9_is_switch(i) => None,
                5 | 6 | 7 | 15 => Some((0.0, 1.0, true)),
                _ if max <= 1.0 && min >= 0.0 => Some((0.0, 1.0, true)),
                _ => Some((min, max, false)),
            }
        }
        _ => None,
    }
}

/// State of every pack module, allocated off the audio thread when the first pack param is set.
pub struct Pack {
    sr: f32,
    eq1: eq::Eq1,
    eq7: eq::Eq7,
    chorus: modulation::ModFx,
    flanger: modulation::ModFx,
    phaser: modulation::Phaser,
    delay: modulation::ModDelay,
    ring: modulation::RingMod,
    sat: harmonic::Saturator,
    sub: SubHarmonic,
    fdn: FdnReverb,
    lofi: harmonic::LoFi,
    rect: harmonic::Rectifier,
    pan: auto_pan::AutoPan,
    pitch: utility::PitchShifter,
    pub strip: strip::Strip,
    shift: utility::TimeShift,
    gain: utility::GainFx,
    trim: utility::GainFx,
    dc: utility::DcRemoval,
    gen: utility::SignalGenerator,
    /// Per bus and slot: 0 bypassed .. 1 running; < 0 not yet seen.
    pub fade: [[f32; SLOTS]; 3],
    pub band_lp: [[f32; 2]; SLOTS],
    level_key: [f32; SLOTS],
    level_gain: [f32; SLOTS],
    last_beats: f64,
}

impl Pack {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            eq1: eq::Eq1::new(),
            eq7: eq::Eq7::new(),
            chorus: modulation::ModFx::new(sr, true),
            flanger: modulation::ModFx::new(sr, false),
            phaser: modulation::Phaser::new(sr),
            delay: modulation::ModDelay::new(sr),
            ring: modulation::RingMod::new(sr),
            sat: harmonic::Saturator::new(sr),
            sub: SubHarmonic::new(sr),
            fdn: FdnReverb::new(sr),
            lofi: harmonic::LoFi::new(sr),
            rect: harmonic::Rectifier::new(sr),
            pan: auto_pan::AutoPan::new(sr),
            pitch: utility::PitchShifter::new(sr),
            strip: strip::Strip::new(sr),
            shift: utility::TimeShift::new(sr),
            gain: utility::GainFx::new(sr, false),
            trim: utility::GainFx::new(sr, true),
            dc: utility::DcRemoval::new(sr),
            gen: utility::SignalGenerator::new(sr),
            fade: [[-1.0; SLOTS]; 3],
            band_lp: [[0.0; 2]; SLOTS],
            level_key: [0.0; SLOTS],
            level_gain: [1.0; SLOTS],
            last_beats: f64::NAN,
        }
    }

    pub fn reset(&mut self) {
        self.fade = [[-1.0; SLOTS]; 3];
        self.band_lp = [[0.0; 2]; SLOTS];
        self.last_beats = f64::NAN;
        self.sub.reset();
        self.fdn.reset();
    }

    /// Output gain of slot `s` for `db`.
    #[inline]
    pub fn level(&mut self, s: usize, db: f32) -> f32 {
        if db == 0.0 {
            return 1.0;
        }
        if db != self.level_key[s] {
            self.level_key[s] = db;
            self.level_gain[s] = 10f32.powf(db / 20.0);
        }
        self.level_gain[s]
    }

    fn sync_x9(&mut self, m: u8, x9: &[f32; FX9_LEN], sr: f32) {
        if sr != self.sr {
            self.sr = sr;
            self.sub.set_sample_rate(sr);
            self.fdn = FdnReverb::new(sr);
        }
        if m == M_SUBHARM {
            self.sub.sync(&fx9_sub(x9));
        } else {
            self.fdn.sync(&fx9_fdn(x9));
        }
    }

    /// Clears module `m` and lands it on its params, for a module switched on from silence.
    pub fn restart(&mut self, m: u8, v: &[f32; LEN], x9: &[f32; FX9_LEN], c: &Ctx) {
        let s = (m - FIRST) as usize;
        let pv = &v[OFFSETS[s]..OFFSETS[s + 1]];
        let sr = c.sr;
        match m {
            M_EQ1 => self.eq1.restart(pv, sr),
            M_EQ7 => self.eq7.restart(pv, sr),
            M_CHORUS2 => self.chorus.restart(pv, c),
            M_FLANGER2 => self.flanger.restart(pv, c),
            M_PHASER2 => self.phaser.restart(pv, c),
            M_MODDELAY => self.delay.restart(pv, c),
            M_RINGMOD => self.ring.restart(pv, c),
            M_SATURATOR => self.sat.restart(pv, c),
            M_SUBHARM => {
                self.sync_x9(m, x9, sr);
                self.sub.reset();
            }
            M_FDNVERB => {
                self.sync_x9(m, x9, sr);
                self.fdn.reset();
            }
            M_LOFI => self.lofi.restart(pv, c),
            M_RECTIFIER => self.rect.restart(pv, c),
            M_AUTOPAN => {
                self.last_beats = f64::NAN;
                self.pan.restart(pv, sr)
            }
            M_PITCH => self.pitch.restart(pv, sr),
            M_STRIP => self.strip.restart(pv, sr),
            M_TIMESHIFT => self.shift.restart(pv, sr),
            M_GAIN => self.gain.restart(pv, sr),
            M_TRIM => self.trim.restart(pv, sr),
            M_DCREMOVE => self.dc.restart(pv, sr),
            M_SIGGEN => self.gen.restart(pv, sr),
            _ => {}
        }
    }

    #[inline]
    pub fn run(&mut self, m: u8, l: f32, r: f32, v: &[f32; LEN], x9: &[f32; FX9_LEN], c: &Ctx) -> (f32, f32) {
        let s = (m - FIRST) as usize;
        let pv = &v[OFFSETS[s]..OFFSETS[s + 1]];
        let sr = c.sr;
        match m {
            M_EQ1 => {
                self.eq1.set(pv, sr);
                self.eq1.tick(l, r)
            }
            M_EQ7 => {
                self.eq7.set(pv, sr);
                self.eq7.tick(l, r)
            }
            M_CHORUS2 => self.chorus.tick(l, r, pv, c),
            M_FLANGER2 => self.flanger.tick(l, r, pv, c),
            M_PHASER2 => self.phaser.tick(l, r, pv, c),
            M_MODDELAY => self.delay.tick(l, r, pv, c),
            M_RINGMOD => self.ring.tick(l, r, pv, c),
            M_SATURATOR => self.sat.tick(l, r, pv, c),
            M_SUBHARM => {
                self.sync_x9(m, x9, sr);
                self.sub.tick(l, r)
            }
            M_FDNVERB => {
                self.sync_x9(m, x9, sr);
                self.fdn.tick(l, r)
            }
            M_LOFI => self.lofi.tick(l, r, pv, c),
            M_RECTIFIER => self.rect.tick(l, r, pv, c),
            M_AUTOPAN => {
                let playing = self.last_beats.is_finite() && c.beats != self.last_beats;
                self.last_beats = c.beats;
                let bar = (c.beats / 4.0).floor();
                let t = Transport {
                    playing,
                    tempo: f64::from(c.bpm),
                    numerator: 4,
                    denominator: 4,
                    quarters: c.beats,
                    bar_start: bar * 4.0,
                    bar: bar as i64,
                };
                self.pan.set_transport(&t, pv[7]);
                self.pan.tick(l, r, pv, sr)
            }
            M_PITCH => self.pitch.tick(l, r, pv, sr),
            M_STRIP => self.strip.tick(l, r, pv, sr),
            M_TIMESHIFT => self.shift.tick(l, r, pv, sr),
            M_GAIN => self.gain.tick(l, r, pv, sr),
            M_TRIM => self.trim.tick(l, r, pv, sr),
            M_INVERT => (-l, -r),
            M_DCREMOVE => self.dc.tick(l, r, pv, sr),
            M_SIGGEN => self.gen.tick(pv, sr),
            _ => (l, r),
        }
    }
}

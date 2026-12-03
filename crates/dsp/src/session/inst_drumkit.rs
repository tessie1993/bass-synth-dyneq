//! DRUM KIT instrument: 128 pads (one per MIDI note), each a chain of up to four layered
//! sample players with envelope, filter and one playback effect, choke groups, pad mixer,
//! two kit return chains, up to eight pad insert chains and eight macros.

use super::clips::AudioClip;
use super::fxchain::FxChain;
use super::pool::SamplePool;
use crate::sidechain::NUM_TRACK_TAPS;

pub const NUM_PADS: usize = 128;
pub const MAX_LAYERS: usize = 4;
pub const KIT_VOICES: usize = 32;
pub const SYNTH_VOICES: usize = 16;
const FADE_VOICES: usize = 4;
const ALL_VOICES: usize = KIT_VOICES + FADE_VOICES;
pub const MAX_INSERTS: usize = 8;
pub const NUM_RETURNS: usize = 2;
pub const NUM_MACROS: usize = 8;
pub const MAX_MAPPINGS: usize = 64;
pub const CHOKE_GROUPS: u8 = 16;
pub const HOLD_INF: f32 = 60.0;
pub const DEFAULT_BANK: u8 = 2;
pub const MAX_NAME: usize = 64;
const CHOKE_S: f32 = 0.005;
const STEAL_S: f32 = 0.003;
const MIN_DB: f32 = -70.0;

/// Layer (per-pad sampler) fields.
pub mod lf {
    pub const SAMPLE: u32 = 0;
    pub const START: u32 = 1;
    pub const LENGTH: u32 = 2;
    pub const GAIN: u32 = 3;
    pub const ATTACK: u32 = 4;
    pub const HOLD: u32 = 5;
    pub const DECAY: u32 = 6;
    pub const GATE: u32 = 7;
    pub const TRANSPOSE: u32 = 8;
    pub const DETUNE: u32 = 9;
    pub const VEL_VOL: u32 = 10;
    pub const PAN: u32 = 11;
    pub const REVERSE: u32 = 12;
    pub const FILTER_ON: u32 = 13;
    pub const FILTER_TYPE: u32 = 14;
    pub const FREQ: u32 = 15;
    pub const RES: u32 = 16;
    pub const PEAK_GAIN: u32 = 17;
    pub const FX: u32 = 18;
    pub const FX1: u32 = 19;
    pub const FX2: u32 = 20;
    pub const MOD_DEST: u32 = 21;
    pub const MOD_AMT: u32 = 22;
    pub const COUNT: usize = 23;
}

/// Pad chain fields.
pub mod pf {
    pub const MUTE: u32 = 0;
    pub const SOLO: u32 = 1;
    pub const VOLUME: u32 = 2;
    pub const PAN: u32 = 3;
    pub const SEND_A: u32 = 4;
    pub const SEND_B: u32 = 5;
    pub const PLAY_NOTE: u32 = 6;
    pub const CHOKE: u32 = 7;
    pub const COLOUR: u32 = 8;
    pub const COUNT: usize = 9;
    pub const LAYERS: u32 = 9;
    pub const HAS_INSERT: u32 = 10;
    pub const USED: u32 = 11;
}

/// Kit fields.
pub mod kf {
    pub const VOLUME: u32 = 0;
    pub const RETURN_A: u32 = 1;
    pub const RETURN_B: u32 = 2;
    pub const RETURNS: u32 = 3;
    pub const BANK: u32 = 4;
    pub const PAD: u32 = 5;
    pub const MACRO0: u32 = 10;
    pub const COUNT: usize = 18;
}

/// Playback effects.
pub mod fx {
    pub const NONE: u8 = 0;
    pub const STRETCH: u8 = 1;
    pub const LOOP: u8 = 2;
    pub const PITCH_ENV: u8 = 3;
    pub const PUNCH: u8 = 4;
    pub const BIT8: u8 = 5;
    pub const FM: u8 = 6;
    pub const RING: u8 = 7;
    pub const SUB: u8 = 8;
    pub const NOISE: u8 = 9;
}

/// Velocity modulation destinations.
pub mod md {
    pub const NONE: u8 = 0;
    pub const FILTER: u8 = 1;
    pub const ATTACK: u8 = 2;
    pub const HOLD: u8 = 3;
    pub const DECAY: u8 = 4;
    pub const FX1: u8 = 5;
    pub const FX2: u8 = 6;
}

/// (min, max, default, integer)
pub const LAYER_DEFS: [(f32, f32, f32, bool); lf::COUNT] = [
    (-1.0, 1e9, -1.0, true),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 1.0, false),
    (-70.0, 24.0, 0.0, false),
    (0.0, 10.0, 0.0, false),
    (0.0, HOLD_INF, HOLD_INF, false),
    (0.001, 60.0, 0.3, false),
    (0.0, 1.0, 0.0, true),
    (-48.0, 48.0, 0.0, false),
    (-50.0, 50.0, 0.0, false),
    (0.0, 1.0, 1.0, false),
    (-1.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, true),
    (0.0, 1.0, 0.0, true),
    (0.0, 3.0, 0.0, true),
    (20.0, 20_000.0, 20_000.0, false),
    (0.0, 1.0, 0.0, false),
    (-24.0, 24.0, 0.0, false),
    (0.0, 9.0, 0.0, true),
    (0.0, 1.0, 0.5, false),
    (0.0, 1.0, 0.5, false),
    (0.0, 6.0, 0.0, true),
    (-1.0, 1.0, 0.0, false),
];

pub const PAD_DEFS: [(f32, f32, f32, bool); pf::COUNT] = [
    (0.0, 1.0, 0.0, true),
    (0.0, 1.0, 0.0, true),
    (-70.0, 12.0, 0.0, false),
    (-1.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 127.0, 60.0, true),
    (0.0, 16.0, 0.0, true),
    (0.0, 16_777_215.0, 0.0, true),
];

pub const KIT_DEFS: [(f32, f32, f32, bool); kf::COUNT] = [
    (-70.0, 12.0, 0.0, false),
    (-70.0, 12.0, 0.0, false),
    (-70.0, 12.0, 0.0, false),
    (0.0, 2.0, 0.0, true),
    (0.0, 7.0, DEFAULT_BANK as f32, true),
    (0.0, 127.0, 36.0, true),
    (0.0, 0.0, 0.0, false),
    (0.0, 0.0, 0.0, false),
    (0.0, 0.0, 0.0, false),
    (0.0, 0.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
    (0.0, 1.0, 0.0, false),
];

#[inline]
fn clamp_def(d: (f32, f32, f32, bool), v: f32) -> f32 {
    let v = v.clamp(d.0, d.1);
    if d.3 {
        v.round()
    } else {
        v
    }
}

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    if db <= MIN_DB {
        0.0
    } else {
        (db * (core::f32::consts::LN_10 / 20.0)).exp()
    }
}

#[inline]
pub fn lin_to_db(g: f32) -> f32 {
    if g <= 0.0 {
        MIN_DB
    } else {
        (20.0 * g.log10()).max(MIN_DB)
    }
}

#[inline]
fn exp_map(p: f32, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(p.clamp(0.0, 1.0))
}

/// An effect parameter in real units (see the contract table).
pub fn fx_display(kind: u8, which: u32, p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    match (kind, which) {
        (fx::STRETCH, 0) => (4.0 * p - 2.0).exp2(),
        (fx::STRETCH, _) => 5.0 + 195.0 * p,
        (fx::LOOP, 0) => p,
        (fx::LOOP, _) => exp_map(p, 1.0, 1000.0),
        (fx::PITCH_ENV, 0) => (p - 0.5) * 96.0,
        (fx::PITCH_ENV, _) => exp_map(p, 1.0, 2000.0),
        (fx::PUNCH, 0) => p,
        (fx::PUNCH, _) => exp_map(p, 1.0, 1000.0),
        (fx::BIT8, 0) => exp_map(p, 30_000.0, 500.0),
        (fx::BIT8, _) => exp_map(p, 10.0, 10_000.0),
        (fx::FM, 0) => p,
        (fx::FM, _) => exp_map(p, 1.0, 10_000.0),
        (fx::RING, 0) => p,
        (fx::RING, _) => exp_map(p, 1.0, 5000.0),
        (fx::SUB, 0) => p,
        (fx::SUB, _) => 30.0 + 90.0 * p,
        (fx::NOISE, 0) => p,
        (fx::NOISE, _) => exp_map(p, 200.0, 20_000.0),
        _ => p,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub v: [f32; lf::COUNT],
}

impl Default for Layer {
    fn default() -> Self {
        let mut v = [0.0; lf::COUNT];
        for (i, d) in LAYER_DEFS.iter().enumerate() {
            v[i] = d.2;
        }
        Self { v }
    }
}

impl Layer {
    #[inline]
    pub fn get(&self, f: u32) -> f32 {
        self.v.get(f as usize).copied().unwrap_or(0.0)
    }
    pub fn set(&mut self, f: u32, val: f32) -> bool {
        let Some(d) = LAYER_DEFS.get(f as usize) else { return false };
        if !val.is_finite() {
            return false;
        }
        self.v[f as usize] = clamp_def(*d, val);
        true
    }
    #[inline]
    pub fn sample(&self) -> i32 {
        self.v[lf::SAMPLE as usize] as i32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub v: [f32; pf::COUNT],
    pub layers: [Layer; MAX_LAYERS],
    pub n_layers: u8,
    pub name: String,
    /// Index into the kit's insert slots, or `NO_INSERT`.
    pub insert: u8,
    /// Synthesised source; when its kind is set the pad plays it instead of its sample layers.
    pub synth: crate::scfx::drum_synth::SynthPad,
}

pub const NO_INSERT: u8 = u8::MAX;

impl Default for Pad {
    fn default() -> Self {
        let mut v = [0.0; pf::COUNT];
        for (i, d) in PAD_DEFS.iter().enumerate() {
            v[i] = d.2;
        }
        Self { v, layers: [Layer::default(); MAX_LAYERS], n_layers: 0, name: String::new(), insert: NO_INSERT, synth: Default::default() }
    }
}

impl Pad {
    #[inline]
    pub fn get(&self, f: u32) -> f32 {
        match f {
            pf::LAYERS => self.n_layers as f32,
            pf::HAS_INSERT => (self.insert != NO_INSERT) as u8 as f32,
            pf::USED => self.used() as u8 as f32,
            _ => self.v.get(f as usize).copied().unwrap_or(0.0),
        }
    }
    pub fn set(&mut self, f: u32, val: f32) -> bool {
        let Some(d) = PAD_DEFS.get(f as usize) else { return false };
        if !val.is_finite() {
            return false;
        }
        self.v[f as usize] = clamp_def(*d, val);
        true
    }
    pub fn used(&self) -> bool {
        self.synth.kind() != 0 || self.layers[..self.n_layers as usize].iter().any(|l| l.sample() >= 0)
    }
    #[inline]
    pub fn choke(&self) -> u8 {
        self.v[pf::CHOKE as usize] as u8
    }
    #[inline]
    fn flag(&self, f: u32) -> bool {
        self.v[f as usize] >= 0.5
    }
    /// Left/right gain of the pad mixer (volume and pan; mute and solo applied by the kit).
    fn gains(&self) -> [f32; 2] {
        let g = db_to_lin(self.v[pf::VOLUME as usize]);
        let p = self.v[pf::PAN as usize].clamp(-1.0, 1.0);
        [g * (1.0 - p).min(1.0), g * (1.0 + p).min(1.0)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    pub macro_i: u8,
    /// 0 layer field, 1 pad chain field, 2 kit field, 3 kit return FX param.
    pub scope: u8,
    pub pad: u8,
    pub layer: u8,
    pub field: u32,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Off,
    Attack,
    Hold,
    Sustain,
    Decay,
    Fade,
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    stage: Stage,
    pad: u8,
    layer: u8,
    vel: f32,
    age: u64,
    sample: i32,
    pos: f64,
    step: f64,
    lo: f64,
    hi: f64,
    reverse: bool,
    env: f32,
    atk_step: f32,
    hold_left: u32,
    hold_inf: bool,
    dec_coef: f32,
    fade_step: f32,
    amp: f32,
    pan: [f32; 2],
    mix: [f32; 2],
    gate: bool,
    held: bool,
    flt: u8,
    flt_on: bool,
    g: f32,
    k: f32,
    peak_a: f32,
    ic: [[[f32; 2]; 2]; 2],
    fx: u8,
    fx1: f32,
    fx2: f32,
    phase: f32,
    fx_env: f32,
    fx_coef: f32,
    hold_ctr: f32,
    held_lr: [f32; 2],
    rng: u32,
    noise_lp: [f32; 2],
    grain: [f64; 2],
    gphase: f32,
    src: f64,
    loop_lo: f64,
    loop_hi: f64,
    /// Plays the layer's warp settings at the song tempo.
    warp: bool,
    wbeat: f64,
    wend: f64,
    wslot: u8,
}

/// Pad insert slot: the chain and its pad.
pub struct InsertSlot {
    pub pad: u8,
    pub fx: FxChain,
    buf: [f32; 2],
}

pub struct DrumKit {
    sr: f32,
    pub pads: Vec<Pad>,
    pub v: [f32; kf::COUNT],
    pub returns: [FxChain; NUM_RETURNS],
    pub inserts: Vec<InsertSlot>,
    pub mappings: Vec<Mapping>,
    pub macro_names: [String; NUM_MACROS],
    voices: [Voice; ALL_VOICES],
    svoices: [crate::scfx::drum_synth::DrumSynthVoice; SYNTH_VOICES],
    age: u64,
    hit: [f32; NUM_PADS],
    coef: f32,
    any_solo: bool,
    seed: u32,
    /// Warp settings per pad layer (pad * MAX_LAYERS + layer), created on first use.
    pub warps: Vec<Option<Box<AudioClip>>>,
    wpool: super::warp::WarpPool,
}

impl DrumKit {
    pub fn new(sr: f32) -> Self {
        let mut v = [0.0; kf::COUNT];
        for (i, d) in KIT_DEFS.iter().enumerate() {
            v[i] = d.2;
        }
        Self {
            sr,
            pads: vec![Pad::default(); NUM_PADS],
            v,
            returns: [FxChain::new(sr), FxChain::new(sr)],
            inserts: Vec::with_capacity(MAX_INSERTS),
            mappings: Vec::new(),
            macro_names: Default::default(),
            voices: [Voice::default(); ALL_VOICES],
            svoices: [Default::default(); SYNTH_VOICES],
            age: 0,
            hit: [0.0; NUM_PADS],
            coef: super::strip::smooth_coef(sr),
            any_solo: false,
            seed: 0x1234_5678,
            warps: (0..NUM_PADS * MAX_LAYERS).map(|_| None).collect(),
            wpool: super::warp::WarpPool::default(),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    /// Warp settings of pad `pad` layer `layer`, created for the layer's sample on first use
    /// (a new sample keeps the settings and drops the markers).
    pub fn warp_mut(&mut self, pad: usize, layer: usize) -> Option<&mut AudioClip> {
        if pad >= NUM_PADS || layer >= MAX_LAYERS {
            return None;
        }
        let sample = self.pads[pad].layers[layer].sample();
        let slot = &mut self.warps[pad * MAX_LAYERS + layer];
        let fresh = match slot {
            Some(c) => c.sample != sample,
            None => true,
        };
        if fresh {
            let mut c = AudioClip::new(sample);
            if let Some(old) = slot.as_deref() {
                c.copy_settings(old);
                c.warp = old.warp;
                c.transpose = old.transpose;
                c.detune = old.detune;
            }
            *slot = Some(Box::new(c));
        }
        slot.as_deref_mut()
    }

    pub fn warp_ref(&self, pad: usize, layer: usize) -> Option<&AudioClip> {
        if pad >= NUM_PADS || layer >= MAX_LAYERS {
            return None;
        }
        self.warps[pad * MAX_LAYERS + layer].as_deref()
    }

    /// After a warp setting changed: stretchers when any layer uses a granular or spectral mode.
    pub fn warp_changed(&mut self, sr: f32) {
        if self.warps.iter().flatten().any(|c| c.warp && super::stretch::is_stretch_mode(c.mode)) {
            self.wpool.ensure(super::inst_sampler::WARP_STRETCHERS, sr);
        }
    }

    // ---- fields ----

    pub fn get(&self, f: u32) -> f32 {
        self.v.get(f as usize).copied().unwrap_or(0.0)
    }

    pub fn set(&mut self, f: u32, val: f32) -> bool {
        let Some(d) = KIT_DEFS.get(f as usize) else { return false };
        if !val.is_finite() || (6..10).contains(&f) {
            return false;
        }
        self.v[f as usize] = clamp_def(*d, val);
        if f >= kf::MACRO0 {
            self.apply_macro((f - kf::MACRO0) as usize);
        }
        true
    }

    pub fn pad(&self, pad: usize) -> Option<&Pad> {
        self.pads.get(pad)
    }

    pub fn pad_get(&self, pad: usize, f: u32) -> f32 {
        self.pads.get(pad).map_or(0.0, |p| p.get(f))
    }

    pub fn pad_set(&mut self, pad: usize, f: u32, val: f32) -> bool {
        let Some(p) = self.pads.get_mut(pad) else { return false };
        let ok = p.set(f, val);
        if f == pf::SOLO {
            self.any_solo = self.pads.iter().any(|p| p.flag(pf::SOLO));
        }
        ok
    }

    pub fn layer_get(&self, pad: usize, layer: usize, f: u32) -> f32 {
        match self.pads.get(pad) {
            Some(p) if layer < p.n_layers as usize => p.layers[layer].get(f),
            Some(_) if layer < MAX_LAYERS => Layer::default().get(f),
            _ => 0.0,
        }
    }

    /// Sets a layer field; `layer` equal to the layer count adds that layer.
    pub fn layer_set(&mut self, pad: usize, layer: usize, f: u32, val: f32) -> bool {
        let Some(p) = self.pads.get_mut(pad) else { return false };
        if layer >= MAX_LAYERS || layer > p.n_layers as usize {
            return false;
        }
        let mut l = if layer < p.n_layers as usize { p.layers[layer] } else { Layer::default() };
        if !l.set(f, val) {
            return false;
        }
        p.layers[layer] = l;
        if layer == p.n_layers as usize {
            p.n_layers += 1;
        }
        true
    }

    pub fn layer_remove(&mut self, pad: usize, layer: usize) -> bool {
        let Some(p) = self.pads.get_mut(pad) else { return false };
        let n = p.n_layers as usize;
        if layer >= n {
            return false;
        }
        for i in layer..n - 1 {
            p.layers[i] = p.layers[i + 1];
        }
        p.layers[n - 1] = Layer::default();
        p.n_layers -= 1;
        for v in &mut self.voices {
            if v.stage != Stage::Off && v.pad as usize == pad {
                Self::fade(v, CHOKE_S, self.sr);
            }
        }
        true
    }

    /// Replaces only the sample of a layer (`layer` equal to the count adds it).
    pub fn assign(&mut self, pad: usize, layer: usize, sample: i32) -> bool {
        self.layer_set(pad, layer, lf::SAMPLE, sample as f32)
    }

    /// Puts `samples` on layer 0 of pads `pad`, `pad + 1`, ... (fresh parameters); returns pads filled.
    pub fn fill(&mut self, pad: usize, samples: &[i32]) -> usize {
        let mut n = 0;
        for (i, &s) in samples.iter().enumerate() {
            let Some(p) = self.pads.get_mut(pad + i) else { break };
            let mut l = Layer::default();
            l.set(lf::SAMPLE, s as f32);
            p.layers = [Layer::default(); MAX_LAYERS];
            p.layers[0] = l;
            p.n_layers = 1;
            n += 1;
        }
        n
    }

    pub fn pads_used(&self) -> impl Iterator<Item = usize> + '_ {
        self.pads.iter().enumerate().filter(|(_, p)| p.used()).map(|(i, _)| i)
    }

    pub fn name(&self, pad: usize) -> &str {
        self.pads.get(pad).map_or("", |p| p.name.as_str())
    }

    pub fn set_name(&mut self, pad: usize, name: &str) -> bool {
        let Some(p) = self.pads.get_mut(pad) else { return false };
        p.name = name.chars().take(MAX_NAME).collect();
        true
    }

    // ---- pad operations ----

    fn kill_pad(&mut self, pad: usize) {
        for v in &mut self.voices {
            if v.stage != Stage::Off && v.pad as usize == pad {
                Self::fade(v, CHOKE_S, self.sr);
            }
        }
        for v in &mut self.svoices {
            if v.active() && v.pad as usize == pad {
                v.choke(CHOKE_S * 1000.0, self.sr);
            }
        }
    }

    pub fn synth_get(&self, pad: usize, f: u32) -> f32 {
        self.pads.get(pad).map_or(0.0, |p| p.synth.get(f))
    }

    pub fn synth_set(&mut self, pad: usize, f: u32, val: f32) -> bool {
        self.pads.get_mut(pad).map_or(false, |p| p.synth.set(f, val))
    }

    /// Sample-free kit: every General MIDI drum note without sample layers gets its synthesised voice.
    pub fn load_synth_kit(&mut self) -> usize {
        let mut n = 0;
        for note in 35..=59u8 {
            let k = crate::scfx::drum_synth::gm_kind(note);
            let p = &mut self.pads[note as usize];
            if k == 0 || p.used() {
                continue;
            }
            p.synth.set(crate::scfx::drum_synth::sf::KIND, k as f32);
            if p.name.is_empty() {
                p.name = crate::scfx::drum_synth::kind_name(k).to_string();
            }
            if matches!(note, 42 | 44 | 46) {
                p.v[pf::CHOKE as usize] = 1.0;
            }
            n += 1;
        }
        n
    }

    pub fn swap(&mut self, a: usize, b: usize) -> bool {
        if a >= NUM_PADS || b >= NUM_PADS {
            return false;
        }
        if a == b {
            return true;
        }
        self.kill_pad(a);
        self.kill_pad(b);
        self.pads.swap(a, b);
        for s in &mut self.inserts {
            if s.pad as usize == a {
                s.pad = b as u8;
            } else if s.pad as usize == b {
                s.pad = a as u8;
            }
        }
        for m in &mut self.mappings {
            if m.scope <= 1 {
                if m.pad as usize == a {
                    m.pad = b as u8;
                } else if m.pad as usize == b {
                    m.pad = a as u8;
                }
            }
        }
        true
    }

    /// Copies pad `a` onto pad `b` (its insert chain too when a slot is free).
    pub fn copy(&mut self, a: usize, b: usize) -> bool {
        if a >= NUM_PADS || b >= NUM_PADS {
            return false;
        }
        if a == b {
            return true;
        }
        self.clear(b);
        let mut p = self.pads[a].clone();
        p.insert = NO_INSERT;
        self.pads[b] = p;
        if let Some(src) = self.inserts.iter().position(|s| s.pad as usize == a) {
            let diffs = super::store::chain_diffs(&self.inserts[src].fx);
            if self.ensure_insert(b).is_some() {
                if let Some(slot) = self.inserts.iter_mut().find(|s| s.pad as usize == b) {
                    slot.fx.assign(&diffs);
                }
            }
        }
        true
    }

    pub fn clear(&mut self, pad: usize) -> bool {
        if pad >= NUM_PADS {
            return false;
        }
        self.kill_pad(pad);
        self.remove_insert(pad);
        self.pads[pad] = Pad::default();
        self.mappings.retain(|m| !(m.scope <= 1 && m.pad as usize == pad));
        self.any_solo = self.pads.iter().any(|p| p.flag(pf::SOLO));
        true
    }

    // ---- FX chains ----

    /// Insert slot of `pad`, allocated when missing; None when all slots are taken.
    pub fn ensure_insert(&mut self, pad: usize) -> Option<&mut FxChain> {
        if pad >= NUM_PADS {
            return None;
        }
        if let Some(i) = self.inserts.iter().position(|s| s.pad as usize == pad) {
            return Some(&mut self.inserts[i].fx);
        }
        if self.inserts.len() >= MAX_INSERTS {
            return None;
        }
        self.inserts.push(InsertSlot { pad: pad as u8, fx: FxChain::new(self.sr), buf: [0.0; 2] });
        self.reindex_inserts();
        let i = self.inserts.len() - 1;
        Some(&mut self.inserts[i].fx)
    }

    pub fn remove_insert(&mut self, pad: usize) -> bool {
        let Some(i) = self.inserts.iter().position(|s| s.pad as usize == pad) else { return false };
        self.inserts.remove(i);
        self.reindex_inserts();
        true
    }

    fn reindex_inserts(&mut self) {
        for p in &mut self.pads {
            p.insert = NO_INSERT;
        }
        for (i, s) in self.inserts.iter().enumerate() {
            self.pads[s.pad as usize].insert = i as u8;
        }
    }

    pub fn insert(&self, pad: usize) -> Option<&FxChain> {
        self.inserts.iter().find(|s| s.pad as usize == pad).map(|s| &s.fx)
    }

    /// Kit FX slot: 0 / 1 returns, 2 + pad that pad's insert.
    pub fn fx_set(&mut self, slot: usize, id: u32, val: f32) -> i32 {
        if slot < NUM_RETURNS {
            return self.returns[slot].set(id, val) as i32;
        }
        match self.ensure_insert(slot - NUM_RETURNS) {
            Some(c) => c.set(id, val) as i32,
            None => -5,
        }
    }

    pub fn fx_get(&self, slot: usize, id: u32) -> f32 {
        if slot < NUM_RETURNS {
            return self.returns[slot].get(id);
        }
        match self.insert(slot - NUM_RETURNS) {
            Some(c) => c.get(id),
            None => FxChain::new(self.sr).get(id),
        }
    }

    pub fn fx_clear(&mut self, slot: usize) -> bool {
        if slot < NUM_RETURNS {
            self.returns[slot].clear();
            return true;
        }
        self.remove_insert(slot - NUM_RETURNS)
    }

    // ---- macros ----

    pub fn map_macro(&mut self, m: Mapping) -> i32 {
        if m.macro_i as usize >= NUM_MACROS || self.mappings.len() >= MAX_MAPPINGS || !(m.min.is_finite() && m.max.is_finite()) {
            return -1;
        }
        let ok = match m.scope {
            0 => (m.pad as usize) < NUM_PADS && (m.layer as usize) < MAX_LAYERS && (m.field as usize) < lf::COUNT,
            1 => (m.pad as usize) < NUM_PADS && (m.field as usize) < pf::COUNT,
            2 => (m.field as usize) < kf::COUNT && m.field < kf::MACRO0 && !(6..10).contains(&m.field),
            3 => (m.pad as usize) < NUM_RETURNS,
            _ => false,
        };
        if !ok {
            return -1;
        }
        self.mappings.push(m);
        self.apply_macro(m.macro_i as usize);
        self.mappings.len() as i32 - 1
    }

    pub fn unmap_macro(&mut self, index: usize) -> bool {
        if index >= self.mappings.len() {
            return false;
        }
        self.mappings.remove(index);
        true
    }

    pub fn macro_value(&self, i: usize) -> f32 {
        self.get(kf::MACRO0 + i as u32)
    }

    fn apply_macro(&mut self, i: usize) {
        let v = self.macro_value(i);
        for k in 0..self.mappings.len() {
            let m = self.mappings[k];
            if m.macro_i as usize != i {
                continue;
            }
            let x = m.min + (m.max - m.min) * v;
            match m.scope {
                0 => {
                    let p = &mut self.pads[m.pad as usize];
                    if (m.layer as usize) < p.n_layers as usize {
                        p.layers[m.layer as usize].set(m.field, x);
                    }
                }
                1 => {
                    self.pad_set(m.pad as usize, m.field, x);
                }
                2 => {
                    if let Some(d) = KIT_DEFS.get(m.field as usize) {
                        self.v[m.field as usize] = clamp_def(*d, x);
                    }
                }
                3 => {
                    self.returns[m.pad as usize].set(m.field, x);
                }
                _ => {}
            }
        }
    }

    // ---- playing ----

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.stage != Stage::Off).count() + self.svoices.iter().filter(|v| v.active()).count()
    }

    pub fn is_idle(&self) -> bool {
        self.active_voices() == 0 && self.returns.iter().all(|r| r.idle()) && self.inserts.iter().all(|s| s.fx.idle())
    }

    /// Activity 0..1 of each pad (newest hit or the loudest sounding voice); clears the hit latch.
    pub fn activity(&mut self, out: &mut [f32]) {
        let n = out.len().min(NUM_PADS);
        for i in 0..n {
            out[i] = self.hit[i];
            self.hit[i] = 0.0;
        }
        for v in &self.voices {
            if v.stage != Stage::Off && (v.pad as usize) < n {
                let a = (v.env * v.vel).clamp(0.0, 1.0);
                if a > out[v.pad as usize] {
                    out[v.pad as usize] = a;
                }
            }
        }
    }

    pub fn panic(&mut self) {
        for v in &mut self.voices {
            v.stage = Stage::Off;
        }
        for v in &mut self.svoices {
            v.kind = 0;
        }
    }

    /// Releases every voice with a short fade.
    pub fn all_off(&mut self) {
        let sr = self.sr;
        for v in &mut self.svoices {
            if v.active() {
                v.choke(30.0, sr);
            }
        }
        for v in &mut self.voices {
            if v.stage != Stage::Off {
                Self::fade(v, CHOKE_S, sr);
            }
        }
    }

    fn fade(v: &mut Voice, secs: f32, sr: f32) {
        v.stage = Stage::Fade;
        v.fade_step = v.env.max(1e-6) / (secs * sr).max(1.0);
    }

    fn slot(&mut self) -> usize {
        if let Some(i) = self.voices[..KIT_VOICES].iter().position(|v| v.stage == Stage::Off) {
            return i;
        }
        let mut best = 0;
        for i in 1..KIT_VOICES {
            if self.voices[i].age < self.voices[best].age {
                best = i;
            }
        }
        let fi = (KIT_VOICES..ALL_VOICES).find(|&i| self.voices[i].stage == Stage::Off).unwrap_or_else(|| {
            let mut f = KIT_VOICES;
            for i in KIT_VOICES + 1..ALL_VOICES {
                if self.voices[i].age < self.voices[f].age {
                    f = i;
                }
            }
            f
        });
        let mut old = self.voices[best];
        Self::fade(&mut old, STEAL_S, self.sr);
        self.voices[fi] = old;
        best
    }

    /// Hits pad `note` with velocity `vel` (0..1): every layer starts a voice.
    pub fn note_on(&mut self, note: u8, vel: f32, pool: &SamplePool) {
        let pi = (note & 0x7F) as usize;
        let vel = vel.clamp(0.0, 1.0);
        let sr = self.sr;
        let choke = self.pads[pi].choke();
        if choke != 0 {
            for v in &mut self.voices {
                if v.stage != Stage::Off && v.stage != Stage::Fade && v.pad as usize != pi && self.pads[v.pad as usize].choke() == choke {
                    Self::fade(v, CHOKE_S, sr);
                }
            }
        }
        if choke != 0 {
            for v in &mut self.svoices {
                if v.active() && v.pad as usize != pi && self.pads[v.pad as usize].choke() == choke {
                    v.choke(CHOKE_S * 1000.0, sr);
                }
            }
        }
        self.hit[pi] = self.hit[pi].max(vel.max(0.05));
        if self.pads[pi].synth.kind() != 0 {
            self.age += 1;
            self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let i = self.svoices.iter().position(|v| !v.active()).unwrap_or_else(|| {
                let mut best = 0;
                for i in 1..SYNTH_VOICES {
                    if self.svoices[i].age < self.svoices[best].age {
                        best = i;
                    }
                }
                best
            });
            let sp = self.pads[pi].synth;
            self.svoices[i].trigger(&sp, pi as u8, vel, sr, self.age, self.seed);
            return;
        }
        let n = self.pads[pi].n_layers as usize;
        for li in 0..n {
            let l = self.pads[pi].layers[li];
            let Some(s) = pool.get(l.sample()) else { continue };
            let frames = s.frames() as f64;
            if frames < 2.0 {
                continue;
            }
            let play_note = self.pads[pi].v[pf::PLAY_NOTE as usize];
            self.age += 1;
            self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let v = Self::make_voice(&l, pi as u8, li as u8, vel, play_note, frames, s.rate, sr, self.age, self.seed);
            let Some(mut v) = v else { continue };
            v.wslot = super::warp::NO_SLOT;
            if let Some(c) = self.warps.get(pi * MAX_LAYERS + li).and_then(|c| c.as_deref()) {
                if c.warp && c.warp_valid() && c.sample == l.sample() {
                    v.warp = true;
                    v.wbeat = c.src_to_beat(v.lo.min(v.hi));
                    v.wend = c.src_to_beat(v.hi.max(v.lo)).min(c.beat_end);
                    v.wbeat = v.wbeat.max(c.beat_start);
                    if super::stretch::is_stretch_mode(c.mode) {
                        v.wslot = self.wpool.claim(v.age);
                    }
                }
            }
            let i = self.slot();
            self.voices[i] = v;
        }
    }

    /// Releases GATE-mode voices of pad `note`.
    pub fn note_off(&mut self, note: u8) {
        let pi = note & 0x7F;
        for v in &mut self.voices {
            if v.pad == pi && v.held {
                v.held = false;
                if v.gate && matches!(v.stage, Stage::Attack | Stage::Hold | Stage::Sustain) {
                    v.stage = Stage::Decay;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_voice(l: &Layer, pad: u8, layer: u8, vel: f32, play_note: f32, frames: f64, rate: f32, sr: f32, age: u64, seed: u32) -> Option<Voice> {
        let g = |f: u32| l.v[f as usize];
        let start = g(lf::START).clamp(0.0, 1.0) as f64;
        let length = g(lf::LENGTH).clamp(0.0, 1.0) as f64;
        let lo = (start * frames).floor();
        let hi = (lo + (frames - lo) * length).floor().min(frames);
        if hi - lo < 1.0 {
            return None;
        }
        let mod_dest = g(lf::MOD_DEST) as u8;
        let ma = g(lf::MOD_AMT) * vel;
        let tmod = |d: u8| if mod_dest == d { (ma * 4.0).exp2() } else { 1.0 };
        let attack = g(lf::ATTACK) * tmod(md::ATTACK);
        let hold = g(lf::HOLD);
        let hold_inf = hold >= HOLD_INF;
        let hold = hold * tmod(md::HOLD);
        let decay = (g(lf::DECAY) * tmod(md::DECAY)).max(0.001);
        let mut fx1 = g(lf::FX1);
        let mut fx2 = g(lf::FX2);
        if mod_dest == md::FX1 {
            fx1 = (fx1 + ma).clamp(0.0, 1.0);
        }
        if mod_dest == md::FX2 {
            fx2 = (fx2 + ma).clamp(0.0, 1.0);
        }
        let mut freq = g(lf::FREQ);
        if mod_dest == md::FILTER {
            freq *= (ma * 6.0).exp2();
        }
        let semis = play_note - 60.0 + g(lf::TRANSPOSE) + g(lf::DETUNE) / 100.0;
        let reverse = g(lf::REVERSE) >= 0.5;
        let step = (rate / sr) as f64 * ((semis / 12.0) as f64).exp2();
        let vv = g(lf::VEL_VOL);
        let amp = db_to_lin(g(lf::GAIN)) * ((1.0 - vv) + vv * vel);
        let p = g(lf::PAN).clamp(-1.0, 1.0);
        let fx_kind = g(lf::FX) as u8;
        let (flt, fg, fk) = filter_coefs(g(lf::FILTER_TYPE) as u8, freq, g(lf::RES), g(lf::PEAK_GAIN), sr);
        let fx_env_s = match fx_kind {
            fx::PITCH_ENV => fx_display(fx_kind, 1, fx2) * 0.001,
            fx::PUNCH => fx_display(fx_kind, 1, fx2) * 0.001,
            fx::BIT8 => {
                if fx2 >= 0.999 {
                    f32::INFINITY
                } else {
                    fx_display(fx_kind, 1, fx2) * 0.001
                }
            }
            _ => 1.0,
        };
        let fx_coef = if fx_env_s.is_finite() { (-1.0 / (fx_env_s.max(1e-4) * sr)).exp() } else { 1.0 };
        let mut v = Voice {
            stage: Stage::Attack,
            pad,
            layer,
            vel,
            age,
            sample: l.sample(),
            pos: if reverse { hi - 1.0 } else { lo },
            step: if reverse { -step } else { step },
            lo,
            hi,
            reverse,
            env: 0.0,
            atk_step: 1.0 / (attack.max(0.0005) * sr),
            hold_left: (hold.max(0.0) * sr) as u32,
            hold_inf,
            dec_coef: (-6.9 / (decay * sr)).exp(),
            fade_step: 0.0,
            amp,
            pan: [(1.0 - p).min(1.0), (1.0 + p).min(1.0)],
            mix: [-1.0; 2],
            gate: g(lf::GATE) >= 0.5,
            held: true,
            flt,
            flt_on: g(lf::FILTER_ON) >= 0.5,
            g: fg,
            k: fk,
            peak_a: db_to_lin(g(lf::PEAK_GAIN)),
            ic: [[[0.0; 2]; 2]; 2],
            fx: fx_kind,
            fx1,
            fx2,
            phase: 0.0,
            fx_env: 1.0,
            fx_coef,
            hold_ctr: 1.0,
            held_lr: [0.0; 2],
            rng: seed | 1,
            noise_lp: [0.0; 2],
            grain: [0.0; 2],
            gphase: 0.0,
            src: 0.0,
            loop_lo: lo,
            loop_hi: hi,
            warp: false,
            wbeat: 0.0,
            wend: 0.0,
            wslot: 0,
        };
        match fx_kind {
            fx::STRETCH => {
                v.src = v.pos;
                v.grain = [v.pos, v.pos];
                v.gphase = 0.0;
            }
            fx::LOOP => {
                let off = (fx1 as f64).clamp(0.0, 1.0) * (hi - lo);
                let len = (fx_display(fx::LOOP, 1, fx2) * 0.001 * rate) as f64;
                if reverse {
                    v.loop_hi = hi - off;
                    v.loop_lo = (v.loop_hi - len.max(2.0)).max(lo);
                } else {
                    v.loop_lo = lo + off;
                    v.loop_hi = (v.loop_lo + len.max(2.0)).min(hi);
                }
            }
            _ => {}
        }
        Some(v)
    }

    /// One sample of the kit: voices -> pad inserts -> pad mixer / sends -> returns -> kit volume.
    #[inline]
    pub fn render(&mut self, pool: &SamplePool, taps: &[[f32; 2]; NUM_TRACK_TAPS], bpm: f32, beats: f64) -> (f32, f32) {
        let sr = self.sr;
        let coef = self.coef;
        let any_solo = self.any_solo;
        let (mut ol, mut or) = (0.0_f32, 0.0_f32);
        let mut bus = [[0.0_f32; 2]; NUM_RETURNS];
        for s in &mut self.inserts {
            s.buf = [0.0; 2];
        }
        for v in &mut self.voices {
            if v.stage == Stage::Off {
                continue;
            }
            let Some(s) = pool.get(v.sample) else {
                v.stage = Stage::Off;
                continue;
            };
            let pad = &self.pads[v.pad as usize];
            let w = if v.warp {
                self.warps.get(v.pad as usize * MAX_LAYERS + v.layer as usize).and_then(|c| c.as_deref()).map(|c| {
                    let st = if v.wslot == super::warp::NO_SLOT { None } else { self.wpool.get(v.wslot, v.age) };
                    (c, st, bpm.max(1.0) as f64)
                })
            } else {
                None
            };
            let (l, r) = match Self::voice_tick(v, s, sr, w) {
                Some(x) => x,
                None => continue,
            };
            let insert = pad.insert;
            if insert != NO_INSERT {
                if let Some(slot) = self.inserts.get_mut(insert as usize) {
                    slot.buf[0] += l;
                    slot.buf[1] += r;
                }
                continue;
            }
            let audible = !pad.flag(pf::MUTE) && (!any_solo || pad.flag(pf::SOLO));
            let tg = if audible { pad.gains() } else { [0.0; 2] };
            for c in 0..2 {
                v.mix[c] = if v.mix[c] < 0.0 { tg[c] } else { v.mix[c] + coef * (tg[c] - v.mix[c]) };
            }
            let send = [pad.v[pf::SEND_A as usize], pad.v[pf::SEND_B as usize]];
            let on = if audible { 1.0 } else { 0.0 };
            for k in 0..NUM_RETURNS {
                bus[k][0] += l * send[k] * on;
                bus[k][1] += r * send[k] * on;
            }
            ol += l * v.mix[0];
            or += r * v.mix[1];
        }
        for v in &mut self.svoices {
            if !v.active() {
                continue;
            }
            let y = v.tick(sr);
            let pad = &self.pads[v.pad as usize];
            if pad.insert != NO_INSERT {
                if let Some(slot) = self.inserts.get_mut(pad.insert as usize) {
                    slot.buf[0] += y;
                    slot.buf[1] += y;
                }
                continue;
            }
            let audible = !pad.flag(pf::MUTE) && (!any_solo || pad.flag(pf::SOLO));
            let tg = if audible { pad.gains() } else { [0.0; 2] };
            for c in 0..2 {
                v.mix[c] = if v.mix[c] < 0.0 { tg[c] } else { v.mix[c] + coef * (tg[c] - v.mix[c]) };
            }
            let on = if audible { 1.0 } else { 0.0 };
            for k in 0..NUM_RETURNS {
                let sg = [pad.v[pf::SEND_A as usize], pad.v[pf::SEND_B as usize]][k] * on;
                bus[k][0] += y * sg;
                bus[k][1] += y * sg;
            }
            ol += y * v.mix[0];
            or += y * v.mix[1];
        }
        for s in &mut self.inserts {
            let pad = &self.pads[s.pad as usize];
            let (fl, fr) = s.fx.process(s.buf[0], s.buf[1], taps, bpm, beats);
            let audible = !pad.flag(pf::MUTE) && (!any_solo || pad.flag(pf::SOLO));
            let tg = if audible { pad.gains() } else { [0.0; 2] };
            let on = if audible { 1.0 } else { 0.0 };
            for k in 0..NUM_RETURNS {
                let sg = [pad.v[pf::SEND_A as usize], pad.v[pf::SEND_B as usize]][k] * on;
                bus[k][0] += fl * sg;
                bus[k][1] += fr * sg;
            }
            ol += fl * tg[0];
            or += fr * tg[1];
        }
        let n_ret = (self.v[kf::RETURNS as usize] as usize).min(NUM_RETURNS);
        for k in 0..n_ret {
            let c = &mut self.returns[k];
            if bus[k] == [0.0; 2] && c.idle() {
                continue;
            }
            let (fl, fr) = c.process(bus[k][0], bus[k][1], taps, bpm, beats);
            let g = db_to_lin(self.v[kf::RETURN_A as usize + k]);
            ol += fl * g;
            or += fr * g;
        }
        let g = db_to_lin(self.v[kf::VOLUME as usize]);
        (ol * g, or * g)
    }

    /// Advances one voice by a sample; None when it has ended.
    #[inline]
    fn voice_tick(v: &mut Voice, s: &super::pool::Sample, sr: f32, w: Option<(&AudioClip, Option<&mut super::stretch::Stretcher>, f64)>) -> Option<(f32, f32)> {
        match v.stage {
            Stage::Attack => {
                v.env += v.atk_step;
                if v.env >= 1.0 {
                    v.env = 1.0;
                    v.stage = if v.gate { Stage::Sustain } else { Stage::Hold };
                }
            }
            Stage::Hold => {
                if !v.hold_inf {
                    if v.hold_left == 0 {
                        v.stage = Stage::Decay;
                    } else {
                        v.hold_left -= 1;
                    }
                }
            }
            Stage::Sustain => {}
            Stage::Decay => {
                v.env *= v.dec_coef;
                if v.env < 1e-4 {
                    v.stage = Stage::Off;
                    return None;
                }
            }
            Stage::Fade => {
                v.env -= v.fade_step;
                if v.env <= 0.0 {
                    v.stage = Stage::Off;
                    return None;
                }
            }
            Stage::Off => return None,
        }
        let tau = core::f32::consts::TAU;
        let (mut l, mut r);
        if v.warp {
            let Some((c, st, bpm)) = w else {
                v.stage = Stage::Off;
                return None;
            };
            if v.wbeat >= v.wend {
                v.stage = Stage::Off;
                return None;
            }
            let bps = bpm / 60.0 / sr as f64;
            let ratio = v.step.abs() * sr as f64 / s.rate as f64;
            let out = super::warp::voice_read(c, s, st, v.age, v.wbeat, bps, bpm, ratio * c.ratio(), None, false);
            v.wbeat += bps;
            (l, r) = out.unwrap_or((0.0, 0.0));
        } else {
        match v.fx {
            fx::STRETCH => {
                let factor = fx_display(fx::STRETCH, 0, v.fx1) as f64;
                let gl = (fx_display(fx::STRETCH, 1, v.fx2) * 0.001 * sr).max(16.0);
                if (v.step > 0.0 && v.src >= v.hi) || (v.step < 0.0 && v.src < v.lo) {
                    v.stage = Stage::Off;
                    return None;
                }
                let ph = [v.gphase, (v.gphase + 0.5).fract()];
                l = 0.0;
                r = 0.0;
                for k in 0..2 {
                    let w = (core::f32::consts::PI * ph[k]).sin();
                    let w = w * w;
                    let p = v.grain[k] + (ph[k] * gl) as f64 * v.step;
                    if p >= v.lo && p < v.hi {
                        let (a, b) = s.read2(p);
                        l += a * w;
                        r += b * w;
                    }
                }
                v.src += v.step / factor.max(0.01);
                let d = 1.0 / gl;
                let old = v.gphase;
                v.gphase += d;
                if v.gphase >= 1.0 {
                    v.gphase -= 1.0;
                    v.grain[0] = v.src;
                }
                if old < 0.5 && v.gphase >= 0.5 {
                    v.grain[1] = v.src;
                }
            }
            _ => {
                if v.fx == fx::LOOP && v.loop_hi - v.loop_lo >= 2.0 {
                    let len = v.loop_hi - v.loop_lo;
                    if v.step > 0.0 && v.pos >= v.loop_hi {
                        v.pos -= len * ((v.pos - v.loop_lo) / len).floor();
                    } else if v.step < 0.0 && v.pos < v.loop_lo {
                        v.pos += len * ((v.loop_hi - v.pos) / len).floor();
                    }
                }
                if v.pos >= v.hi || v.pos < v.lo {
                    v.stage = Stage::Off;
                    return None;
                }
                let (a, b) = s.read2(v.pos);
                l = a;
                r = b;
                let mut st = v.step;
                match v.fx {
                    fx::PITCH_ENV => {
                        let semis = fx_display(fx::PITCH_ENV, 0, v.fx1) * v.fx_env;
                        st *= ((semis / 12.0) as f64).exp2();
                        v.fx_env *= v.fx_coef;
                    }
                    fx::FM => {
                        let f = fx_display(fx::FM, 1, v.fx2);
                        v.phase = (v.phase + f / sr).fract();
                        st *= 1.0 + (v.fx1 * (tau * v.phase).sin()) as f64;
                    }
                    _ => {}
                }
                v.pos += st;
            }
        }
        }
        match v.fx {
            fx::PUNCH => {
                let g = 1.0 + 2.0 * v.fx1 * v.fx_env;
                v.fx_env *= v.fx_coef;
                l = (l * g).tanh();
                r = (r * g).tanh();
            }
            fx::BIT8 => {
                let rate = fx_display(fx::BIT8, 0, v.fx1);
                v.hold_ctr += rate / sr;
                if v.hold_ctr >= 1.0 {
                    v.hold_ctr -= v.hold_ctr.floor();
                    v.held_lr = [(l * 127.0).round() / 127.0, (r * 127.0).round() / 127.0];
                }
                let w = v.fx_env;
                v.fx_env *= v.fx_coef;
                l = l + (v.held_lr[0] - l) * w;
                r = r + (v.held_lr[1] - r) * w;
            }
            fx::RING => {
                let f = fx_display(fx::RING, 1, v.fx2);
                v.phase = (v.phase + f / sr).fract();
                let m = (1.0 - v.fx1) + v.fx1 * (tau * v.phase).sin();
                l *= m;
                r *= m;
            }
            fx::SUB => {
                let f = fx_display(fx::SUB, 1, v.fx2) * (v.step.abs() as f32 * sr / s.rate.max(1.0));
                v.phase = (v.phase + f / sr).fract();
                let o = v.fx1 * (tau * v.phase).sin();
                l += o;
                r += o;
            }
            fx::NOISE => {
                v.rng ^= v.rng << 13;
                v.rng ^= v.rng >> 17;
                v.rng ^= v.rng << 5;
                let n = (v.rng as f32 / u32::MAX as f32) * 2.0 - 1.0;
                let fc = fx_display(fx::NOISE, 1, v.fx2);
                let a = 1.0 - (-tau * fc / sr).exp();
                v.noise_lp[0] += a * (n - v.noise_lp[0]);
                v.noise_lp[1] += a * (v.noise_lp[0] - v.noise_lp[1]);
                let o = v.fx1 * v.noise_lp[1];
                l += o;
                r += o;
            }
            _ => {}
        }
        if v.flt_on {
            let stages = if v.flt == 1 || v.flt == 2 { 2 } else { 1 };
            for (c, x) in [&mut l, &mut r].into_iter().enumerate() {
                for st in 0..stages {
                    let [ic1, ic2] = &mut v.ic[st][c];
                    let a1 = 1.0 / (1.0 + v.g * (v.g + v.k));
                    let v3 = *x - *ic2;
                    let v1 = a1 * (*ic1 + v.g * v3);
                    let v2 = *ic2 + v.g * v1;
                    *ic1 = crate::math::flush_denormal(2.0 * v1 - *ic1);
                    *ic2 = crate::math::flush_denormal(2.0 * v2 - *ic2);
                    *x = match v.flt {
                        2 => *x - v.k * v1 - v2,
                        3 => *x + v.k * (v.peak_a * v.peak_a - 1.0) * v1,
                        _ => v2,
                    };
                }
            }
        }
        let g = v.env * v.amp;
        Some((l * g * v.pan[0], r * g * v.pan[1]))
    }
}

/// (type, g, k) of the voice filter: LP12 / LP24 / HP24 state-variable stages, PEAK as a bell.
fn filter_coefs(kind: u8, freq: f32, res: f32, peak_db: f32, sr: f32) -> (u8, f32, f32) {
    let f = freq.clamp(20.0, 0.45 * sr);
    let g = (core::f32::consts::PI * f / sr).tan();
    let kind = kind.min(3);
    let k = if kind == 3 {
        let a = db_to_lin(peak_db).max(1e-3).sqrt();
        let q = 0.7 + res.clamp(0.0, 1.0) * 9.3;
        1.0 / (q * a)
    } else {
        2.0 - 1.95 * res.clamp(0.0, 1.0)
    };
    (kind, g, k)
}

impl Clone for DrumKit {
    fn clone(&self) -> Self {
        let mut k = DrumKit::new(self.sr);
        k.pads = self.pads.clone();
        k.v = self.v;
        k.mappings = self.mappings.clone();
        k.macro_names = self.macro_names.clone();
        for (i, r) in self.returns.iter().enumerate() {
            k.returns[i].assign(&super::store::chain_diffs(r));
        }
        for s in &self.inserts {
            if let Some(c) = k.ensure_insert(s.pad as usize) {
                c.assign(&super::store::chain_diffs(&s.fx));
            }
        }
        k.any_solo = k.pads.iter().any(|p| p.flag(pf::SOLO));
        k
    }
}

impl DrumKit {
    /// Recomputes cached state after the pads were replaced wholesale.
    pub fn refresh(&mut self) {
        self.any_solo = self.pads.iter().any(|p| p.flag(pf::SOLO));
        self.reindex_inserts();
    }
}

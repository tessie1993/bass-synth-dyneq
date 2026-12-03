//! Serum 2-inspired Oscillator Engine:
//! - 3 Main Oscillators (OSC A, OSC B, OSC C) each switchable between
//!   Wavetable, Sample, Granular, and Spectral engines
//! - Dual Simultaneous Warp Slots per oscillator (16 warp modes incl. True FM & PD)
//! - Up to 16-voice Stereo Unison with detune, blend, stereo spread, phase & phase random
//! - Phase-locked Sub Oscillator (Sine/Tri/Saw/Square/Pulse/RoundRect + Direct Out)
//! - Noise / Attack Transient Oscillator

use crate::math::{midi_to_hz, semitones_to_ratio, Rng};
use crate::wavetable::WavetableLibrary;
use std::f32::consts::{PI, TAU};

pub const MAX_UNISON: usize = 16;
pub const NUM_STACK_MODES: u8 = 9;

/// Unison stack: 0 Off, 1-3 "12 (1-3x)", 4-6 "12+7 (1-3x)", 7 Center-12, 8 Center-24.
#[inline(always)]
fn stack_ratio(stack: u8, voice: usize, is_center: bool) -> f32 {
    const OCT: [f32; 4] = [1.0, 2.0, 4.0, 8.0];
    const FIFTH: [f32; 7] = [1.0, 1.498_307, 2.0, 2.996_614, 4.0, 5.993_228, 8.0];
    match stack {
        1..=3 => OCT[voice % (stack as usize + 1)],
        4..=6 => FIFTH[voice % ((stack as usize - 3) * 2 + 1)],
        7 if is_center => 0.5,
        8 if is_center => 0.25,
        _ => 1.0,
    }
}

/// (center gain, side gain): 0 = center only, 0.75 = even, 1 = unison voices only.
#[inline(always)]
pub fn blend_gains(blend: f32) -> (f32, f32) {
    let b = blend.clamp(0.0, 1.0);
    if b <= 0.75 {
        (1.0, b / 0.75)
    } else {
        ((1.0 - b) * 4.0, 1.0)
    }
}
pub const MAX_GRAINS: usize = 12;
pub const SAMPLE_BANK_LEN: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OscMode {
    Wavetable = 0,
    Sample = 1,
    Granular = 2,
    Spectral = 3,
    /// Key-zoned playback across the built-in sample banks
    Multisample = 4,
}

impl OscMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Sample,
            2 => Self::Granular,
            3 => Self::Spectral,
            4 => Self::Multisample,
            _ => Self::Wavetable,
        }
    }
}

/// Sample playback region behaviour (Serum 2 sample loop menu). `Scan` is the original
/// behaviour where the POS knob sets the start offset and loop start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SampleLoop {
    Scan = 0,
    OneShot = 1,
    Forward = 2,
    Reverse = 3,
    PingPong = 4,
}

impl SampleLoop {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::OneShot,
            2 => Self::Forward,
            3 => Self::Reverse,
            4 => Self::PingPong,
            _ => Self::Scan,
        }
    }
}

pub const SAMPLE_ROOT_DEFAULT: f32 = 36.0;
const SAMPLE_MIN_REGION: f64 = 1.0e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WarpMode {
    Off = 0,
    Sync = 1,
    BendPlus = 2,
    BendMinus = 3,
    BendPlusMinus = 4,
    Pwm = 5,
    AsymPlus = 6,
    AsymMinus = 7,
    Flip = 8,
    Mirror = 9,
    Quantize = 10,
    FmFromOther = 11,
    PdFromOther = 12,
    AmFromOther = 13,
    RmFromOther = 14,
    Wavefold = 15,
}

impl WarpMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Sync,
            2 => Self::BendPlus,
            3 => Self::BendMinus,
            4 => Self::BendPlusMinus,
            5 => Self::Pwm,
            6 => Self::AsymPlus,
            7 => Self::AsymMinus,
            8 => Self::Flip,
            9 => Self::Mirror,
            10 => Self::Quantize,
            11 => Self::FmFromOther,
            12 => Self::PdFromOther,
            13 => Self::AmFromOther,
            14 => Self::RmFromOther,
            15 => Self::Wavefold,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OscRoute {
    Filter1 = 0,
    Filter2 = 1,
    BothFilters = 2,
    MainFx = 3,
    DirectOut = 4,
    None = 5, // Modulator-only oscillator!
}

impl OscRoute {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Filter2,
            2 => Self::BothFilters,
            3 => Self::MainFx,
            4 => Self::DirectOut,
            5 => Self::None,
            _ => Self::Filter1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OscParams {
    pub enabled: bool,
    pub mode: OscMode,
    pub bank: usize,
    pub octave: i32,     // -4..+4
    pub semitone: i32,   // -12..+12
    pub fine_cents: f32, // -100..+100
    pub wt_pos: f32,     // 0..1 (also Scan for Sample/Granular, Tilt for Spectral)
    pub unison: usize,   // 1..MAX_UNISON
    pub detune: f32,     // 0..1 (quadratic up to 2 semitones)
    pub blend: f32,      // 0..1 (center only .. 0.75 even .. unison voices only)
    pub stack: u8,       // unison stack mode, see stack_ratio
    pub spread: f32,     // 0..1 (stereo width)
    pub phase: f32,      // 0..1
    pub phase_rand: f32, // 0..1
    pub warp1_mode: WarpMode,
    pub warp1_amt: f32,  // 0..1
    pub warp2_mode: WarpMode,
    pub warp2_amt: f32,  // 0..1
    pub pan: f32,        // -1..+1
    pub level: f32,      // 0..1
    pub route: OscRoute,
    pub smp_start: f32,      // 0..1
    pub smp_end: f32,        // 0..1
    pub smp_loop: SampleLoop,
    pub smp_loop_start: f32, // 0..1
    pub smp_loop_end: f32,   // 0..1
    pub smp_reverse: bool,
    pub smp_keytrack: bool,
    pub smp_root: f32,       // MIDI note the sample plays at its recorded pitch
    pub smp_tempo_sync: bool,
    pub smp_bpm: f32,        // tempo of the loaded loop, 0 = unknown
    pub host_bpm: f32,
    pub wt_item: u32,        // content-pack wavetable id, 0 = none
    pub smp_item: u32,       // content-pack sample id, 0 = none
}

impl Default for OscParams {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: OscMode::Wavetable,
            bank: 0,
            octave: 0,
            semitone: 0,
            fine_cents: 0.0,
            wt_pos: 0.25,
            unison: 1,
            detune: 0.22,
            blend: 0.75,
            stack: 0,
            spread: 0.65,
            phase: 0.0,
            phase_rand: 0.15,
            warp1_mode: WarpMode::Off,
            warp1_amt: 0.0,
            warp2_mode: WarpMode::Off,
            warp2_amt: 0.0,
            pan: 0.0,
            level: 0.8,
            route: OscRoute::Filter1,
            smp_start: 0.0,
            smp_end: 1.0,
            smp_loop: SampleLoop::Scan,
            smp_loop_start: 0.0,
            smp_loop_end: 1.0,
            smp_reverse: false,
            smp_keytrack: true,
            smp_root: SAMPLE_ROOT_DEFAULT,
            smp_tempo_sync: false,
            smp_bpm: 0.0,
            host_bpm: 120.0,
            wt_item: 0,
            smp_item: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Grain {
    active: bool,
    pos: f32,
    age: f32,
    len_samples: f32,
    rate: f32,
    pan: f32,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            active: false,
            pos: 0.0,
            age: 0.0,
            len_samples: 1024.0,
            rate: 1.0,
            pan: 0.0,
        }
    }
}

/// Embedded synthesized sample banks for Sample & Granular engines
/// (Reese Slab, Sub Pluck 808, Metallic Bow, Acid Slap).
pub struct SampleLibrary {
    pub samples: Vec<Vec<f32>>,
    /// Fundamental cycles contained in each sample (sets the playback pitch)
    pub cycles: Vec<f32>,
}

pub const NUM_BUILTIN_SAMPLES: usize = 4;
pub const NUM_USER_SAMPLES: usize = 4;

impl SampleLibrary {
    pub fn new() -> Self {
        let mut samples = Vec::with_capacity(4);
        // 0: Gritty Reese Bass loop
        samples.push(
            (0..SAMPLE_BANK_LEN)
                .map(|i| {
                    let t = i as f32 / SAMPLE_BANK_LEN as f32;
                    let a = (TAU * 16.0 * t).sin() + 0.5 * (TAU * 32.0 * t + 0.3).sin();
                    let b = (TAU * 16.25 * t).sin() + 0.4 * (TAU * 48.5 * t).sin();
                    let c = (TAU * 64.0 * t).sin() * 0.25 * (TAU * 2.0 * t).cos();
                    ((a + b + c) * 0.85).tanh()
                })
                .collect(),
        );
        // 1: Punchy 808 Kick-Bass transient + tail
        samples.push(
            (0..SAMPLE_BANK_LEN)
                .map(|i| {
                    let t = i as f32 / SAMPLE_BANK_LEN as f32;
                    let pitch_env = 1.0 + 4.0 * (-t * 28.0).exp();
                    let phase = TAU * 12.0 * (t + 0.14 * (1.0 - (-t * 28.0).exp()));
                    let env = (1.0 - (-t * 250.0).exp()) * (-t * 1.4).exp();
                    let click = (TAU * 140.0 * t).sin() * (-t * 95.0).exp() * 0.6;
                    ((phase.sin() * pitch_env.min(1.8) + click) * env * 1.3).tanh()
                })
                .collect(),
        );
        // 2: Metallic Neuro Texture
        samples.push(
            (0..SAMPLE_BANK_LEN)
                .map(|i| {
                    let t = i as f32 / SAMPLE_BANK_LEN as f32;
                    let fm = (TAU * 45.0 * t).sin() * (2.5 + 2.0 * (TAU * 3.0 * t).sin());
                    let s = (TAU * 16.0 * t + fm).sin() + 0.45 * (TAU * 8.0 * t).sin();
                    (s * 0.85).tanh()
                })
                .collect(),
        );
        // 3: Bass Slap / Pluck Harmonics
        samples.push(
            (0..SAMPLE_BANK_LEN)
                .map(|i| {
                    let t = i as f32 / SAMPLE_BANK_LEN as f32;
                    let mut sum = 0.0_f32;
                    for h in 1..=14 {
                        let hf = h as f32;
                        let decay = (-t * (1.0 + 0.45 * hf)).exp();
                        sum += (decay / hf.powf(0.65)) * (TAU * 16.0 * hf * t).sin();
                    }
                    (sum * 0.9).tanh()
                })
                .collect(),
        );
        for _ in 0..NUM_USER_SAMPLES {
            samples.push(vec![0.0; 64]);
        }
        let cycles = vec![16.0; samples.len()];
        Self { samples, cycles }
    }

    pub fn set_user(&mut self, slot: usize, data: &[f32], cycles: f32) {
        if data.len() < 16 {
            return;
        }
        let idx = NUM_BUILTIN_SAMPLES + slot.min(NUM_USER_SAMPLES - 1);
        self.samples[idx] = data.iter().map(|v| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 }).collect();
        self.cycles[idx] = cycles.max(0.01);
    }

    #[inline(always)]
    pub fn cycles_of(&self, bank: usize) -> f32 {
        self.cycles[bank % self.cycles.len()]
    }

    #[inline(always)]
    pub fn read_interp(&self, bank: usize, pos_norm: f32) -> f32 {
        let buf = &self.samples[bank % self.samples.len()];
        let p = pos_norm.rem_euclid(1.0) * (buf.len() as f32);
        let i0 = (p as usize) % buf.len();
        let i1 = (i0 + 1) % buf.len();
        let frac = p - p.floor();
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    /// Non-wrapping read for region playback; `pos_norm` is clamped to the buffer.
    #[inline(always)]
    pub fn read_region(&self, bank: usize, pos_norm: f64) -> f32 {
        let buf = &self.samples[bank % self.samples.len()];
        let last = buf.len() - 1;
        let p = (pos_norm.clamp(0.0, 1.0) * buf.len() as f64).min(last as f64);
        let i0 = p as usize;
        let i1 = (i0 + 1).min(last);
        let frac = (p - i0 as f64) as f32;
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }
}

impl Default for SampleLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// Ordered playback region (start, end) in normalised sample position.
#[inline(always)]
fn sample_region(params: &OscParams) -> (f64, f64) {
    let start = (params.smp_start as f64).clamp(0.0, 1.0 - SAMPLE_MIN_REGION);
    let end = (params.smp_end as f64).clamp(start + SAMPLE_MIN_REGION, 1.0);
    (start, end)
}

#[derive(Clone)]
pub struct OscState {
    phases: [f32; MAX_UNISON],
    sample_pos: f32,
    region_pos: f64,
    region_dir: f64,
    region_done: bool,
    grains: [Grain; MAX_GRAINS],
    grain_timer: f32,
    spectral_phase: f32,
    pub last_mono: f32,
}

impl OscState {
    pub fn new() -> Self {
        Self {
            phases: [0.0; MAX_UNISON],
            sample_pos: 0.0,
            region_pos: 0.0,
            region_dir: 1.0,
            region_done: false,
            grains: [Grain::default(); MAX_GRAINS],
            grain_timer: 0.0,
            spectral_phase: 0.0,
            last_mono: 0.0,
        }
    }

    /// `keep_phase`: the voice was still sounding, so the wavetable phase carries on.
    pub fn note_on(&mut self, params: &OscParams, rng: &mut Rng, keep_phase: bool) {
        if !keep_phase {
            for p in &mut self.phases {
                *p = (params.phase + rng.next_f32() * params.phase_rand).rem_euclid(1.0);
            }
            self.spectral_phase = params.phase;
        }
        self.sample_pos = params.wt_pos * 0.5;
        let (start, end) = sample_region(params);
        self.region_dir = if params.smp_reverse { -1.0 } else { 1.0 };
        self.region_pos = if params.smp_reverse { end } else { start };
        self.region_done = false;
        self.grain_timer = 0.0;
        for g in &mut self.grains {
            g.active = false;
        }
    }

    /// Process one stereo sample for this oscillator.
    /// `mod_osc_val` is the previous-sample mono output of the cross-modulation partner oscillator
    /// (for FM / PD / AM / RM warps).
    #[allow(clippy::too_many_arguments)]
    pub fn process_sample(
        &mut self,
        params: &OscParams,
        base_freq: f32,
        pitch_mod_st: f32,
        wt_pos_mod: f32,
        warp1_mod: f32,
        warp2_mod: f32,
        level_mod: f32,
        mod_osc_val: f32,
        wt_lib: &WavetableLibrary,
        sample_lib: &SampleLibrary,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        if !params.enabled {
            self.last_mono = 0.0;
            return (0.0, 0.0);
        }
        let level = (params.level + level_mod).clamp(0.0, 1.5);
        if level <= 1e-5 && params.route != OscRoute::None {
            self.last_mono = 0.0;
            return (0.0, 0.0);
        }

        let total_st = (params.octave * 12 + params.semitone) as f32
            + params.fine_cents * 0.01
            + pitch_mod_st;
        let freq = (base_freq * semitones_to_ratio(total_st)).clamp(12.0, sample_rate * 0.45);
        let wt_pos = (params.wt_pos + wt_pos_mod).clamp(0.0, 1.0);
        let w1 = (params.warp1_amt + warp1_mod).clamp(0.0, 1.0);
        let w2 = (params.warp2_amt + warp2_mod).clamp(0.0, 1.0);

        let (mut out_l, mut out_r) = match params.mode {
            OscMode::Wavetable => self.process_wavetable(
                params,
                freq,
                wt_pos,
                w1,
                w2,
                mod_osc_val,
                wt_lib,
                sample_rate,
            ),
            OscMode::Sample => {
                self.process_sample_mode(params, freq, base_freq, wt_pos, w1, w2, mod_osc_val, sample_lib, sample_rate)
            }
            OscMode::Multisample => {
                let zone = if base_freq < 65.0 {
                    1
                } else if base_freq < 130.0 {
                    0
                } else if base_freq < 260.0 {
                    3
                } else {
                    2
                };
                let mut zoned = *params;
                zoned.bank = zone;
                self.process_sample_mode(&zoned, freq, base_freq, wt_pos, w1, w2, mod_osc_val, sample_lib, sample_rate)
            }
            OscMode::Granular => {
                self.process_granular(params, freq, wt_pos, w1, w2, sample_lib, sample_rate, rng)
            }
            OscMode::Spectral => {
                self.process_spectral(params, freq, wt_pos, w1, w2, mod_osc_val, sample_rate)
            }
        };

        // Constant-power pan
        let pan_angle = (params.pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * (PI * 0.5);
        let pan_l = pan_angle.cos() * std::f32::consts::SQRT_2;
        let pan_r = pan_angle.sin() * std::f32::consts::SQRT_2;

        out_l *= level * pan_l;
        out_r *= level * pan_r;
        self.last_mono = 0.5 * (out_l + out_r);

        if params.route == OscRoute::None {
            (0.0, 0.0)
        } else {
            (out_l, out_r)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn process_wavetable(
        &mut self,
        params: &OscParams,
        freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        mod_osc_val: f32,
        wt_lib: &WavetableLibrary,
        sample_rate: f32,
    ) -> (f32, f32) {
        let bank = wt_lib.bank(params.bank);
        let unison = params.unison.clamp(1, MAX_UNISON);
        // Quadratic detune up to ±2 semitones (matching Serum!)
        let max_detune_st = params.detune * params.detune * 2.0;

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        let mut norm = 0.0_f32;

        // True FM modulates instantaneous frequency before phase integration
        let fm_mult = {
            let mut fm = 0.0_f32;
            if params.warp1_mode == WarpMode::FmFromOther {
                fm += mod_osc_val * w1 * 3.5;
            }
            if params.warp2_mode == WarpMode::FmFromOther {
                fm += mod_osc_val * w2 * 3.5;
            }
            (1.0 + fm).clamp(0.05, 8.0)
        };

        let (center_gain, side_gain) = if unison <= 2 { (1.0, 1.0) } else { blend_gains(params.blend) };
        let (center_lo, center_hi) = ((unison - 1) / 2, unison / 2);
        for (v, phase_slot) in self.phases.iter_mut().enumerate().take(unison) {
            let is_center = v == center_lo || v == center_hi;
            let (detune_norm, pan_norm) = if unison == 1 {
                (0.0_f32, 0.0_f32)
            } else {
                let u = (v as f32) / ((unison - 1) as f32) * 2.0 - 1.0; // -1..+1
                (u, u * params.spread)
            };

            let mut voice_freq = freq * semitones_to_ratio(detune_norm * max_detune_st) * fm_mult;
            if params.stack != 0 {
                voice_freq = (voice_freq * stack_ratio(params.stack, v, is_center)).min(sample_rate * 0.45);
            }
            let inc = voice_freq / sample_rate;
            let raw_p = *phase_slot;
            *phase_slot = (raw_p + inc).rem_euclid(1.0);

            // Apply dual sequential phase warps
            let p1 = apply_phase_warp(raw_p, params.warp1_mode, w1, mod_osc_val);
            let p2 = apply_phase_warp(p1, params.warp2_mode, w2, mod_osc_val);

            let mut s = bank.sample(p2, wt_pos, voice_freq, sample_rate);
            // Apply amplitude / waveshaping warps (AM, RM, Wavefold)
            s = apply_amp_warp(s, params.warp1_mode, w1, mod_osc_val);
            s = apply_amp_warp(s, params.warp2_mode, w2, mod_osc_val);

            let voice_gain = if is_center { center_gain } else { side_gain };
            let g_l = voice_gain * (0.5 * (1.0 - pan_norm)).sqrt();
            let g_r = voice_gain * (0.5 * (1.0 + pan_norm)).sqrt();
            sum_l += s * g_l;
            sum_r += s * g_r;
            norm += voice_gain * voice_gain;
        }

        let inv = 1.0 / norm.sqrt().max(1.0);
        (sum_l * inv * 1.414, sum_r * inv * 1.414)
    }

    #[allow(clippy::too_many_arguments)]
    fn process_sample_mode(
        &mut self,
        params: &OscParams,
        freq: f32,
        base_freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        mod_osc_val: f32,
        sample_lib: &SampleLibrary,
        sample_rate: f32,
    ) -> (f32, f32) {
        let root_hz = midi_to_hz(params.smp_root);
        let pitch_hz = if params.smp_keytrack { freq } else { root_hz * freq / base_freq.max(1.0) };
        let cycles = sample_lib.cycles_of(params.bank) * root_hz / midi_to_hz(SAMPLE_ROOT_DEFAULT);
        let mut rate = pitch_hz / (cycles * sample_rate);
        if params.smp_tempo_sync && params.smp_bpm > 1.0 {
            rate *= params.host_bpm / params.smp_bpm;
        }
        rate *= 1.0 + if params.warp1_mode == WarpMode::FmFromOther { mod_osc_val * w1 * 2.0 } else { 0.0 };

        let mut s = if params.smp_loop == SampleLoop::Scan && !params.smp_reverse {
            // Loop start controlled by wt_pos
            let loop_start = wt_pos * 0.65;
            let loop_len = (1.0 - loop_start).max(0.15);
            self.sample_pos += rate;
            if self.sample_pos >= 1.0 || self.sample_pos < loop_start {
                self.sample_pos = loop_start + (self.sample_pos - loop_start).rem_euclid(loop_len);
            }
            sample_lib.read_interp(params.bank, self.sample_pos)
        } else {
            self.process_region(params, rate as f64, sample_lib)
        };
        s = apply_amp_warp(s, params.warp1_mode, w1, mod_osc_val);
        s = apply_amp_warp(s, params.warp2_mode, w2, mod_osc_val);
        (s, s)
    }

    fn process_region(&mut self, params: &OscParams, rate: f64, sample_lib: &SampleLibrary) -> f32 {
        if self.region_done {
            return 0.0;
        }
        let (start, end) = sample_region(params);
        let (ls, le) = match params.smp_loop {
            SampleLoop::Scan | SampleLoop::OneShot => (start, end),
            _ => {
                let ls = (params.smp_loop_start as f64).clamp(start, end - SAMPLE_MIN_REGION);
                let le = (params.smp_loop_end as f64).clamp(ls + SAMPLE_MIN_REGION, end);
                (ls, le)
            }
        };
        let len = le - ls;
        let out = sample_lib.read_region(params.bank, self.region_pos);
        let mut pos = self.region_pos + rate * self.region_dir;
        match params.smp_loop {
            SampleLoop::OneShot => {
                if pos >= end || pos < start {
                    self.region_done = true;
                }
            }
            SampleLoop::Scan | SampleLoop::Forward => {
                if self.region_dir >= 0.0 {
                    if pos >= le {
                        pos = ls + (pos - le).rem_euclid(len);
                    }
                } else if pos < ls {
                    pos = le - (ls - pos).rem_euclid(len);
                }
            }
            SampleLoop::Reverse => {
                // Runs up to the loop end once, then the loop plays backwards.
                if self.region_dir >= 0.0 {
                    if pos >= le {
                        self.region_dir = -1.0;
                        pos = le - (pos - le).rem_euclid(len);
                    }
                } else if pos < ls {
                    pos = le - (ls - pos).rem_euclid(len);
                }
            }
            SampleLoop::PingPong => {
                if self.region_dir >= 0.0 {
                    if pos >= le {
                        self.region_dir = -1.0;
                        pos = le - (pos - le).rem_euclid(len);
                    }
                } else if pos < ls {
                    self.region_dir = 1.0;
                    pos = ls + (ls - pos).rem_euclid(len);
                }
            }
        }
        self.region_pos = pos;
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn process_granular(
        &mut self,
        params: &OscParams,
        freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        sample_lib: &SampleLibrary,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        // Serum 2 Granular: wt_pos = Scan position, w1 = Density, w2 = Grain Length
        let density_hz = 8.0 + w1 * 52.0;
        let grain_len = sample_rate * (0.025 + (1.0 - w2 * 0.7) * 0.14);
        let pitch_rate = freq / (sample_lib.cycles_of(params.bank) * sample_rate);

        self.grain_timer -= 1.0;
        if self.grain_timer <= 0.0 {
            self.grain_timer = (sample_rate / density_hz).max(64.0);
            if let Some(slot) = self.grains.iter_mut().find(|g| !g.active) {
                let jitter = rng.next_bipolar() * params.detune * 0.12;
                slot.active = true;
                slot.pos = (wt_pos + jitter).rem_euclid(1.0);
                slot.age = 0.0;
                slot.len_samples = grain_len;
                slot.rate = pitch_rate * semitones_to_ratio(rng.next_bipolar() * params.detune * 0.8);
                slot.pan = rng.next_bipolar() * params.spread;
            }
        }

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        let mut active_cnt = 0.0_f32;
        for g in &mut self.grains {
            if !g.active {
                continue;
            }
            let u = g.age / g.len_samples;
            if u >= 1.0 {
                g.active = false;
                continue;
            }
            let win = 0.5 * (1.0 - (TAU * u).cos());
            let s = sample_lib.read_interp(params.bank, g.pos) * win;
            g.pos = (g.pos + g.rate).rem_euclid(1.0);
            g.age += 1.0;
            sum_l += s * (0.5 * (1.0 - g.pan)).sqrt();
            sum_r += s * (0.5 * (1.0 + g.pan)).sqrt();
            active_cnt += 1.0;
        }
        let norm = 1.0 / active_cnt.sqrt().max(1.0);
        (sum_l * norm * 1.4, sum_r * norm * 1.4)
    }

    #[allow(clippy::too_many_arguments)]
    fn process_spectral(
        &mut self,
        params: &OscParams,
        freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        mod_osc_val: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        // Real-time additive spectral harmonic resynthesis:
        // wt_pos = Formant/Tilt shift, w1 = Odd/Even Harmonic Blur, w2 = Inharmonic Stretch
        let inc = freq / sample_rate;
        self.spectral_phase = (self.spectral_phase + inc).rem_euclid(1.0);
        let p = self.spectral_phase;
        let nyquist = sample_rate * 0.44;

        let formant_center = 1.0 + wt_pos * 18.0;
        let stretch = 1.0 + w2 * 0.12;
        let odd_tilt = w1;

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        let max_partials = 20usize;
        for h in 1..=max_partials {
            let hf = (h as f32).powf(stretch);
            if freq * hf >= nyquist {
                break;
            }
            let formant = (-((h as f32 - formant_center) * 0.35).powi(2)).exp();
            let parity = if h % 2 == 0 { 1.0 - 0.75 * odd_tilt } else { 1.0 };
            let amp = (0.35 / (h as f32).powf(0.75) + 0.65 * formant) * parity;
            let spread_phase = (h as f32) * params.spread * 0.25;
            let angle = TAU * hf * p + mod_osc_val * w1 * 0.8;
            sum_l += amp * (angle + spread_phase).sin();
            sum_r += amp * (angle - spread_phase).sin();
        }
        ((sum_l * 0.45).tanh(), (sum_r * 0.45).tanh())
    }
}

impl Default for OscState {
    fn default() -> Self {
        Self::new()
    }
}

#[inline(always)]
fn apply_phase_warp(p: f32, mode: WarpMode, amt: f32, mod_val: f32) -> f32 {
    if amt <= 1e-5 {
        return p;
    }
    match mode {
        WarpMode::Off | WarpMode::AmFromOther | WarpMode::RmFromOther | WarpMode::Wavefold | WarpMode::FmFromOther => p,
        WarpMode::Sync => (p * (1.0 + amt * 7.0)).fract(),
        WarpMode::BendPlus => {
            let k = 1.0 + amt * 4.0;
            p.powf(1.0 / k)
        }
        WarpMode::BendMinus => {
            let k = 1.0 + amt * 4.0;
            p.powf(k)
        }
        WarpMode::BendPlusMinus => {
            let k = 2.0_f32.powf((amt * 2.0 - 1.0) * 2.2);
            p.powf(k)
        }
        WarpMode::Pwm => {
            let split = (0.5 - amt * 0.44).clamp(0.05, 0.95);
            if p < split {
                0.5 * (p / split)
            } else {
                0.5 + 0.5 * ((p - split) / (1.0 - split))
            }
        }
        WarpMode::AsymPlus => {
            let shift = 0.5 + amt * 0.42;
            if p < shift {
                0.5 * (p / shift)
            } else {
                0.5 + 0.5 * ((p - shift) / (1.0 - shift))
            }
        }
        WarpMode::AsymMinus => {
            let shift = 0.5 - amt * 0.42;
            if p < shift {
                0.5 * (p / shift)
            } else {
                0.5 + 0.5 * ((p - shift) / (1.0 - shift))
            }
        }
        WarpMode::Flip => {
            if p < amt {
                1.0 - p
            } else {
                p
            }
        }
        WarpMode::Mirror => {
            let s = p * (1.0 + amt * 3.0);
            let frac = s.fract();
            if (s.floor() as i32) & 1 == 1 {
                1.0 - frac
            } else {
                frac
            }
        }
        WarpMode::Quantize => {
            let steps = (32.0 - amt * 28.0).clamp(3.0, 32.0);
            (p * steps).floor() / steps
        }
        WarpMode::PdFromOther => (p + mod_val * amt * 0.75).rem_euclid(1.0),
    }
}

#[inline(always)]
fn apply_amp_warp(s: f32, mode: WarpMode, amt: f32, mod_val: f32) -> f32 {
    if amt <= 1e-5 {
        return s;
    }
    match mode {
        WarpMode::AmFromOther => s * (1.0 - amt + amt * (0.5 + 0.5 * mod_val)),
        WarpMode::RmFromOther => s * (1.0 - amt) + (s * mod_val) * amt,
        WarpMode::Wavefold => {
            let gain = 1.0 + amt * 5.0;
            (s * gain * std::f32::consts::FRAC_PI_2).sin()
        }
        _ => s,
    }
}

/// Phase-locked Sub Oscillator (essential for clean club/808 bass).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SubShape {
    Sine = 0,
    Triangle = 1,
    Saw = 2,
    Square = 3,
    Pulse = 4,
    RoundRect = 5,
}

impl SubShape {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Triangle,
            2 => Self::Saw,
            3 => Self::Square,
            4 => Self::Pulse,
            5 => Self::RoundRect,
            _ => Self::Sine,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SubParams {
    pub enabled: bool,
    pub shape: SubShape,
    pub octave: i32, // -3..+2
    pub level: f32,
    pub pan: f32,
    pub direct_out: bool, // Bypasses synth filters & distortion, optionally enters Dynamic EQ!
}

impl Default for SubParams {
    fn default() -> Self {
        Self {
            enabled: true,
            shape: SubShape::Sine,
            octave: -1,
            level: 0.75,
            pan: 0.0,
            direct_out: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SubState {
    phase: f32,
}

impl SubState {
    pub fn note_on(&mut self) {
        // Phase-locked at 0 on note-on just like Serum!
        self.phase = 0.0;
    }

    pub fn process_sample(
        &mut self,
        params: &SubParams,
        base_freq: f32,
        pitch_mod_st: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        if !params.enabled || params.level <= 1e-5 {
            return (0.0, 0.0);
        }
        let freq = (base_freq * semitones_to_ratio((params.octave * 12) as f32 + pitch_mod_st))
            .clamp(16.0, sample_rate * 0.45);
        let p = self.phase;
        self.phase = (p + freq / sample_rate).rem_euclid(1.0);

        let raw = match params.shape {
            SubShape::Sine => (TAU * p).sin(),
            SubShape::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            SubShape::Saw => {
                // Softened bass saw to avoid harsh clicks
                let s = 2.0 * p - 1.0;
                (s * 1.1).tanh()
            }
            SubShape::Square => ((TAU * p).sin() * 4.5).tanh(),
            SubShape::Pulse => (((TAU * p).sin() + 0.45) * 5.0).tanh() - 0.35,
            SubShape::RoundRect => ((TAU * p).sin() * 2.2).tanh(),
        };

        let s = raw * params.level;
        let pan_a = (params.pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * (PI * 0.5);
        (s * pan_a.cos() * 1.414, s * pan_a.sin() * 1.414)
    }
}

/// Noise & Bass Attack Transient Oscillator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum NoiseType {
    White = 0,
    Pink = 1,
    Crackle = 2,
    SubClick = 3,
}

impl NoiseType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Pink,
            2 => Self::Crackle,
            3 => Self::SubClick,
            _ => Self::White,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct NoiseParams {
    pub enabled: bool,
    pub kind: NoiseType,
    pub level: f32,
    pub pitch: f32, // 0..1 tone/filter
    pub one_shot: bool,
    pub route: OscRoute,
}

impl Default for NoiseParams {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: NoiseType::SubClick,
            level: 0.25,
            pitch: 0.55,
            one_shot: true,
            route: OscRoute::Filter1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoiseState {
    b0: f32,
    b1: f32,
    b2: f32,
    lp: f32,
    age_samples: f32,
}

impl NoiseState {
    pub fn note_on(&mut self) {
        self.age_samples = 0.0;
    }

    pub fn process_sample(
        &mut self,
        params: &NoiseParams,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        if !params.enabled || params.level <= 1e-5 {
            return (0.0, 0.0);
        }
        let t = self.age_samples / sample_rate;
        self.age_samples += 1.0;

        let white = rng.next_bipolar();
        let raw = match params.kind {
            NoiseType::White => white,
            NoiseType::Pink => {
                self.b0 = 0.997 * self.b0 + white * 0.029;
                self.b1 = 0.985 * self.b1 + white * 0.032;
                self.b2 = 0.950 * self.b2 + white * 0.048;
                (self.b0 + self.b1 + self.b2 + white * 0.02) * 3.5
            }
            NoiseType::Crackle => {
                if rng.next_f32() < 0.015 {
                    rng.next_bipolar() * 2.5
                } else {
                    white * 0.08
                }
            }
            NoiseType::SubClick => {
                // Crisp punchy transient click for 808 / bass pluck attack
                let env = (-t * (40.0 + params.pitch * 140.0)).exp();
                let body = (TAU * (900.0 + params.pitch * 3500.0) * t).sin();
                (body * 0.7 + white * 0.5) * env
            }
        };

        // Simple one-pole tone control via pitch
        let alpha = (0.04 + params.pitch * 0.92).clamp(0.02, 0.99);
        self.lp += alpha * (raw - self.lp);

        let env = if params.one_shot && params.kind != NoiseType::SubClick {
            (-t * 24.0).exp()
        } else {
            1.0
        };
        let out = self.lp * params.level * env;
        (out, out)
    }
}

#[cfg(test)]
mod sample_region_tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const LEN: usize = 4800;

    fn ramp_lib() -> SampleLibrary {
        let mut lib = SampleLibrary::new();
        let ramp: Vec<f32> = (0..LEN).map(|i| i as f32 / LEN as f32).collect();
        // Recorded at 48 kHz, so 0.1 s long
        lib.set_user(0, &ramp, midi_to_hz(SAMPLE_ROOT_DEFAULT) * (LEN as f32 / SR));
        lib
    }

    fn params(mode: SampleLoop) -> OscParams {
        OscParams {
            mode: OscMode::Sample,
            bank: NUM_BUILTIN_SAMPLES,
            level: 1.0,
            pan: 0.0,
            smp_loop: mode,
            ..Default::default()
        }
    }

    fn render(p: &OscParams, midi: f32, n: usize) -> Vec<f32> {
        let lib = ramp_lib();
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(1);
        let mut osc = OscState::new();
        osc.note_on(p, &mut rng, false);
        (0..n)
            .map(|_| osc.process_sample(p, midi_to_hz(midi), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &lib, SR, &mut rng).0)
            .collect()
    }

    #[test]
    fn root_note_plays_at_recorded_speed() {
        let out = render(&params(SampleLoop::OneShot), 36.0, 2000);
        let step = out[1500] - out[500];
        assert!((step - 1000.0 / LEN as f32).abs() < 2.0e-3, "one source sample per output sample, got {step}");
    }

    #[test]
    fn one_shot_goes_silent_after_the_end() {
        let out = render(&params(SampleLoop::OneShot), 36.0, LEN * 2);
        assert!(out[LEN - 200] > 0.9);
        assert!(out[LEN + 8..].iter().all(|v| *v == 0.0), "one-shot must not retrigger or loop");
    }

    #[test]
    fn one_shot_respects_start_and_end_markers() {
        let p = OscParams { smp_start: 0.25, smp_end: 0.5, ..params(SampleLoop::OneShot) };
        let out = render(&p, 36.0, LEN);
        assert!((out[0] - 0.25).abs() < 0.01);
        let sounding: Vec<f32> = out.iter().copied().filter(|v| *v != 0.0).collect();
        assert!((sounding.len() as i32 - (LEN / 4) as i32).abs() < 8, "{}", sounding.len());
        assert!(sounding.iter().all(|v| *v >= 0.249 && *v <= 0.501));
    }

    #[test]
    fn forward_loop_plays_the_onset_then_stays_in_the_loop() {
        let p = OscParams { smp_loop_start: 0.5, smp_loop_end: 0.75, ..params(SampleLoop::Forward) };
        let out = render(&p, 36.0, LEN * 4);
        assert!(out[100] < 0.1, "starts at the start marker");
        assert!(out[LEN..].iter().all(|v| *v >= 0.499 && *v <= 0.751));
        assert!(out[LEN..].iter().any(|v| *v > 0.7) && out[LEN..].iter().any(|v| *v < 0.55));
    }

    #[test]
    fn ping_pong_alternates_direction() {
        let p = OscParams { smp_loop_start: 0.5, smp_loop_end: 0.75, ..params(SampleLoop::PingPong) };
        let out = render(&p, 36.0, LEN * 3);
        let tail = &out[LEN..];
        let ups = tail.windows(2).filter(|w| w[1] > w[0]).count();
        let downs = tail.windows(2).filter(|w| w[1] < w[0]).count();
        assert!(ups > LEN / 2 && downs > LEN / 2, "ups {ups} downs {downs}");
        assert!(tail.iter().all(|v| *v >= 0.499 && *v <= 0.751));
        let max_jump = tail.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0_f32, f32::max);
        assert!(max_jump < 0.01, "ping-pong has no wrap discontinuity, got {max_jump}");
    }

    #[test]
    fn reverse_loop_runs_the_loop_backwards() {
        let p = OscParams { smp_loop_start: 0.5, smp_loop_end: 0.75, ..params(SampleLoop::Reverse) };
        let out = render(&p, 36.0, LEN * 3);
        let tail = &out[LEN..];
        let downs = tail.windows(2).filter(|w| w[1] < w[0]).count();
        assert!(downs > tail.len() * 9 / 10);
    }

    #[test]
    fn reverse_switch_plays_from_the_end() {
        let p = OscParams { smp_reverse: true, ..params(SampleLoop::OneShot) };
        let out = render(&p, 36.0, LEN * 2);
        assert!(out[10] > 0.95 && out[LEN / 2] < 0.55 && out[LEN / 2] > 0.45);
        assert!(out[LEN + 8..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn key_tracking_can_be_switched_off() {
        let on = params(SampleLoop::OneShot);
        let off = OscParams { smp_keytrack: false, ..on };
        let hi_on = render(&on, 48.0, 1000);
        let hi_off = render(&off, 48.0, 1000);
        let lo_off = render(&off, 24.0, 1000);
        assert!((hi_on[900] - 2.0 * 900.0 / LEN as f32).abs() < 3.0e-3, "octave up doubles the speed");
        assert!((hi_off[900] - 900.0 / LEN as f32).abs() < 3.0e-3);
        assert!((hi_off[900] - lo_off[900]).abs() < 1.0e-4, "fixed speed on every key");
        let tuned = OscParams { semitone: 12, ..off };
        assert!((render(&tuned, 24.0, 1000)[900] - 2.0 * 900.0 / LEN as f32).abs() < 3.0e-3, "pitch knobs still apply");
    }

    #[test]
    fn root_note_retunes_the_sample() {
        let p = OscParams { smp_root: 48.0, ..params(SampleLoop::OneShot) };
        let out = render(&p, 48.0, 1000);
        assert!((out[900] - 900.0 / LEN as f32).abs() < 3.0e-3);
    }

    #[test]
    fn tempo_sync_scales_speed_with_host_bpm() {
        let p = OscParams {
            smp_keytrack: false,
            smp_tempo_sync: true,
            smp_bpm: 120.0,
            host_bpm: 180.0,
            ..params(SampleLoop::Forward)
        };
        let out = render(&p, 60.0, 1000);
        assert!((out[900] - 1.5 * 900.0 / LEN as f32).abs() < 3.0e-3);
    }

    #[test]
    fn scan_mode_keeps_the_original_looping_behaviour() {
        let p = OscParams { bank: 0, wt_pos: 0.4, ..params(SampleLoop::Scan) };
        let lib = SampleLibrary::new();
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(1);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        let mut pos = p.wt_pos * 0.5;
        let rate = midi_to_hz(36.0) / (16.0 * SR);
        for _ in 0..20_000 {
            let got = osc.process_sample(&p, midi_to_hz(36.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &lib, SR, &mut rng).0;
            pos += rate;
            let ls = p.wt_pos * 0.65;
            if pos >= 1.0 || pos < ls {
                pos = ls + (pos - ls).rem_euclid((1.0 - ls).max(0.15));
            }
            let want = lib.read_interp(0, pos) * p.level;
            assert!((got - want).abs() < 1.0e-4, "{got} vs {want}");
        }
    }

    #[test]
    fn sample_and_content_params_survive_a_patch_round_trip() {
        let mut a = crate::BassSynthEngine::new(SR);
        let vals = [0.1, 0.9, 4.0, 0.2, 0.8, 1.0, 0.0, 43.0, 1.0, 140.0, 2017.0, 3012.0];
        for o in 0..3u32 {
            for (k, v) in vals.iter().enumerate() {
                a.set_param(2200 + o * 12 + k as u32, *v + if k == 10 || k == 11 { o as f32 } else { 0.0 });
            }
        }
        let text = a.export_patch();
        let mut b = crate::BassSynthEngine::new(SR);
        assert!(b.import_patch(&text));
        for id in 2200..=2235u32 {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        assert_eq!(b.get_param(2200 + 12 + 10), 2018.0);
        assert_eq!(b.osc_params[2].smp_loop, SampleLoop::PingPong);
        b.apply_preset(0);
        assert_eq!(b.get_param(2210), 0.0, "a factory preset clears the content reference");
        assert_eq!(b.get_param(2202), 0.0);
        assert_eq!(b.get_param(2206), 1.0);
    }

    #[test]
    fn patches_without_the_new_ids_keep_the_original_sample_behaviour() {
        let mut e = crate::BassSynthEngine::new(SR);
        assert!(e.import_patch("BSP3\n101=1\n102=1\n"));
        let o = e.osc_params[0];
        assert_eq!(o.smp_loop, SampleLoop::Scan);
        assert!(o.smp_keytrack && !o.smp_reverse && o.smp_root == SAMPLE_ROOT_DEFAULT);
        assert_eq!((o.wt_item, o.smp_item), (0, 0));
    }

    #[test]
    fn long_user_samples_are_kept_whole() {
        let mut lib = SampleLibrary::new();
        let long = vec![0.25_f32; 200_000];
        lib.set_user(1, &long, 100.0);
        assert_eq!(lib.samples[NUM_BUILTIN_SAMPLES + 1].len(), 200_000);
        assert!((lib.read_region(NUM_BUILTIN_SAMPLES + 1, 0.999_99) - 0.25).abs() < 1e-6);
    }
}

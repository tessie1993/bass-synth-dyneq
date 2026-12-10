//! Oscillator Engine:
//! - 3 Main Oscillators (OSC A, OSC B, OSC C) each switchable between
//!   Wavetable, Sample, Granular, and Spectral engines
//! - Dual Simultaneous Warp Slots per oscillator (16 warp modes incl. True FM & PD)
//! - Up to 16-voice Stereo Unison with detune, blend, stereo spread, phase & phase random
//! - Phase-locked Sub Oscillator (Sine/Tri/Saw/Square/Pulse/RoundRect + Direct Out)
//! - Noise / Attack Transient Oscillator

use crate::fx::oversample::Decimator4;
use crate::math::{midi_to_hz, semitones_to_ratio, Rng};
use crate::multisample::{self, Instrument, LoopMode, MsParams, MsVoice, MAX_LAYERS};
use crate::sample_play::{self, SmpExtras};
use crate::sample_read;
use crate::spectral::{self, SPEC_H};
use crate::wavetable::{WavetableLibrary, WtView, WtViewCursor, WtViewKey, WT_FRAMES, WT_SIZE, WT_SMOOTH_S};
use std::f32::consts::{PI, TAU};

mod remap;
mod shape;
pub use remap::{default_remap_curve, RemapShape};
use shape::Adaa;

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
pub const MAX_GRAINS: usize = sample_play::MAX_GRAIN_POOL;
pub const SAMPLE_BANK_LEN: usize = 4096;
const SPEC_REFRESH: u32 = 64;
pub const SPEC_VIEW_COLS: usize = 64;
pub const SPEC_VIEW_ROWS: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OscMode {
    Wavetable = 0,
    Sample = 1,
    Granular = 2,
    Spectral = 3,
    /// A loaded instrument's zones (`multisample`); without one, key-zoned playback of the built-in banks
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

/// Sample playback region behaviour (the reference synth sample loop menu). `Scan` is the original
/// behaviour where the POS knob sets the start offset and loop start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SampleLoop {
    Scan = 0,
    OneShot = 1,
    Forward = 2,
    Reverse = 3,
    PingPong = 4,
    /// Plays from the start marker and loops the second half of the region with a crossfade.
    Tailed = 5,
}

impl SampleLoop {
    /// Loop modes, the Loop Mode param's choices.
    pub const COUNT: usize = 6;

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::OneShot,
            2 => Self::Forward,
            3 => Self::Reverse,
            4 => Self::PingPong,
            5 => Self::Tailed,
            _ => Self::Scan,
        }
    }
}

pub const SAMPLE_ROOT_DEFAULT: f32 = 36.0;
/// Scan Loop in Sample mode: POS moves the loop start over this part of the sample.
pub const SCAN_LOOP_START_SPAN: f32 = 0.65;
const SAMPLE_MIN_REGION: f64 = 1.0e-4;

pub const NUM_WARP_MODES: u8 = 37;

/// Indices 0-15 are the original list (kept for saved patches); 16+ follow the manual's warp menu.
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
    AsymPlusMinus = 16,
    OddEven = 17,
    Lpf = 18,
    Hpf = 19,
    Tube = 20,
    SoftClip = 21,
    HardClip = 22,
    Diode1 = 23,
    Diode2 = 24,
    LinearFold = 25,
    ZeroSquare = 26,
    AsymDist = 27,
    Rectify = 28,
    SineShaper = 29,
    StompBox = 30,
    TapeSat = 31,
    SoftSat = 32,
    Remap3 = 33,
    Remap1 = 34,
    Remap2 = 35,
    Remap4 = 36,
}

const WARP_ALL: [WarpMode; NUM_WARP_MODES as usize] = [
    WarpMode::Off,
    WarpMode::Sync,
    WarpMode::BendPlus,
    WarpMode::BendMinus,
    WarpMode::BendPlusMinus,
    WarpMode::Pwm,
    WarpMode::AsymPlus,
    WarpMode::AsymMinus,
    WarpMode::Flip,
    WarpMode::Mirror,
    WarpMode::Quantize,
    WarpMode::FmFromOther,
    WarpMode::PdFromOther,
    WarpMode::AmFromOther,
    WarpMode::RmFromOther,
    WarpMode::Wavefold,
    WarpMode::AsymPlusMinus,
    WarpMode::OddEven,
    WarpMode::Lpf,
    WarpMode::Hpf,
    WarpMode::Tube,
    WarpMode::SoftClip,
    WarpMode::HardClip,
    WarpMode::Diode1,
    WarpMode::Diode2,
    WarpMode::LinearFold,
    WarpMode::ZeroSquare,
    WarpMode::AsymDist,
    WarpMode::Rectify,
    WarpMode::SineShaper,
    WarpMode::StompBox,
    WarpMode::TapeSat,
    WarpMode::SoftSat,
    WarpMode::Remap3,
    WarpMode::Remap1,
    WarpMode::Remap2,
    WarpMode::Remap4,
];

impl WarpMode {
    pub fn from_u8(v: u8) -> Self {
        WARP_ALL.get(v as usize).copied().unwrap_or(Self::Off)
    }

    /// Modes that read the oscillator's drawn remap curve.
    pub fn draws_remap(self) -> bool {
        matches!(self, Self::Remap1 | Self::Remap2 | Self::Remap4)
    }

    /// Modes that reshape the source cycle (or source position), as opposed to amplitude-domain
    /// modes that the sample-based engines handle separately.
    pub fn needs_cycle(self) -> bool {
        matches!(
            self,
            Self::Sync
                | Self::BendPlus
                | Self::BendMinus
                | Self::BendPlusMinus
                | Self::Pwm
                | Self::AsymPlus
                | Self::AsymMinus
                | Self::Flip
                | Self::Mirror
                | Self::Quantize
                | Self::AsymPlusMinus
                | Self::OddEven
                | Self::Remap3
                | Self::Remap1
                | Self::Remap2
                | Self::Remap4
        )
    }

    /// Modes whose output has corners, steps or harmonics past the table's band limit: the
    /// wavetable oscillator renders them oversampled.
    pub fn needs_oversampling(self) -> bool {
        !matches!(
            self,
            Self::Off
                | Self::FmFromOther
                | Self::PdFromOther
                | Self::AmFromOther
                | Self::RmFromOther
                | Self::OddEven
                | Self::Lpf
                | Self::Hpf
        )
    }

    /// Memoryless shapers of the read value.
    fn shapes(self) -> bool {
        matches!(
            self,
            Self::Wavefold
                | Self::Tube
                | Self::SoftClip
                | Self::HardClip
                | Self::Diode1
                | Self::Diode2
                | Self::LinearFold
                | Self::ZeroSquare
                | Self::AsymDist
                | Self::Rectify
                | Self::SineShaper
                | Self::StompBox
                | Self::TapeSat
                | Self::SoftSat
        )
    }

    /// Modes that move the read position.
    fn moves_phase(self) -> bool {
        matches!(
            self,
            Self::Sync
                | Self::BendPlus
                | Self::BendMinus
                | Self::BendPlusMinus
                | Self::Pwm
                | Self::AsymPlus
                | Self::AsymMinus
                | Self::AsymPlusMinus
                | Self::Mirror
                | Self::Quantize
                | Self::Remap3
                | Self::Remap1
                | Self::Remap2
                | Self::Remap4
                | Self::PdFromOther
        )
    }
}

/// Oversampling of the wavetable warp stage for the modes that need it.
const WARP_OS: usize = 4;
/// Crossfade from the old warp modes to the new ones when a mode changes under a note.
const WARP_XFADE_S: f32 = 0.010;
/// Group delay of the warp decimators in samples: an oversampled path reads that far ahead.
const WARP_LEAD: f32 = 14.25;
/// Samples of the cycle an oversampled path runs through before its first output: the decimators' memory.
const WARP_PRIME: usize = 32;
/// Ramp of an oscillator switched on or off under a note.
const OSC_SWITCH_S: f32 = 0.005;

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

/// Unison detune spacing: Linear, Super, Exp, Inv, Random.
pub const NUM_UNISON_MODES: u8 = 5;
pub const NUM_GRAIN_RAND: usize = 6;

#[derive(Clone, Copy, Debug)]
pub struct OscParams {
    pub enabled: bool,
    pub mode: OscMode,
    pub bank: usize,
    pub octave: i32,     // -4..+4
    pub semitone: i32,   // -12..+12
    pub fine_cents: f32, // -100..+100
    pub wt_pos: f32,     // 0..1 (position for Manual / Scan loop on sample sources)
    /// WT POS blends neighbouring frames of a table kept at its own frame count instead of stepping.
    pub wt_smooth: bool,
    pub unison: usize,   // 1..MAX_UNISON
    pub detune: f32,     // 0..1 (quadratic up to uni_range semitones)
    pub blend: f32,      // 0..1 (center only .. 0.75 even .. unison voices only)
    pub stack: u8,       // unison stack mode, see stack_ratio
    pub spread: f32,     // 0..1 (stereo width)
    pub phase: f32,      // 0..1
    pub phase_rand: f32, // 0..1
    pub warp1_mode: WarpMode,
    pub warp1_amt: f32, // 0..1
    pub warp2_mode: WarpMode,
    pub warp2_amt: f32, // 0..1
    /// Sync softness: 0 hard sync, 1 the slave cycle fades to silence at each reset.
    pub sync_var: f32,
    pub pan: f32,   // -1..+1
    pub level: f32, // 0..1
    pub route: OscRoute,
    pub smp_start: f32, // 0..1
    pub smp_end: f32,   // 0..1
    pub smp_loop: SampleLoop,
    pub smp_loop_start: f32, // 0..1
    pub smp_loop_end: f32,   // 0..1
    pub smp_reverse: bool,
    pub smp_keytrack: bool,
    pub smp_root: f32, // MIDI note the sample plays at its recorded pitch
    pub smp_tempo_sync: bool,
    pub smp_bpm: f32, // tempo of the loaded loop, 0 = unknown
    pub host_bpm: f32,
    pub wt_item: u32,  // content-pack wavetable id, 0 = none
    pub smp_item: u32, // content-pack sample id, 0 = none
    pub scan: f32,     // playback speed and direction, 1 = 100%
    pub uni_mode: u8,
    pub uni_range: f32, // semitones reached at full DETUNE
    pub uni_wt: f32,    // 0..1 per-voice WT POS spread
    pub uni_warp1: f32,
    pub uni_warp2: f32,
    pub uni_start: f32,    // random start offset per unison voice
    pub uni_span: f32,     // fixed start offset spread across unison voices
    pub gran_density: f32, // grains per second
    pub gran_len_ms: f32,
    /// Per-grain randomisation: offset, direction, pitch, length, pan, level.
    pub gran_rand: [f32; NUM_GRAIN_RAND],
    pub gran_window: u8,
    pub spec_cut: f32, // 0..1 log 20 Hz..20 kHz
    pub spec_filter: u8,
    pub spec_mix: f32,
    /// Multisample mode knobs.
    pub ms: MsParams,
    /// Cross-mod sources and FM laws, phase memory, pitch tracking and pitch mode.
    pub opts: crate::osc_opts::OscOpts,
    /// Loop, scan and granular options (`sample_play`).
    pub sx: SmpExtras,
    /// The drawn curve of the Remap 1, 2 and 4 warps.
    pub remap: RemapShape,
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
            wt_smooth: false,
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
            sync_var: 0.0,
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
            scan: 1.0,
            uni_mode: 0,
            uni_range: 2.0,
            uni_wt: 0.0,
            uni_warp1: 0.0,
            uni_warp2: 0.0,
            uni_start: 0.0,
            uni_span: 0.0,
            gran_density: 30.0,
            gran_len_ms: 100.0,
            gran_rand: [0.0; NUM_GRAIN_RAND],
            gran_window: 0,
            spec_cut: 1.0,
            spec_filter: 0,
            spec_mix: 1.0,
            ms: MsParams::default(),
            opts: crate::osc_opts::OscOpts::default(),
            sx: SmpExtras::default(),
            remap: RemapShape::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Grain {
    active: bool,
    pos: f64,
    age: f32,
    len_samples: f32,
    rate: f64,
    gain_l: f32,
    gain_r: f32,
    /// Unison position of the voice that spawned the grain, for the warp spread.
    u: f32,
    /// Window amount and skew drawn for this grain.
    amount: f32,
    skew: f32,
}

impl Default for Grain {
    fn default() -> Self {
        Self {
            active: false,
            pos: 0.0,
            age: 0.0,
            len_samples: 1024.0,
            rate: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            u: 0.0,
            amount: 1.0,
            skew: 0.0,
        }
    }
}

/// Embedded synthesized sample banks for Sample, Granular and Spectral engines
/// (Reese Slab, Sub Pluck 808, Metallic Bow, Acid Slap).
pub struct SampleLibrary {
    pub samples: Vec<Vec<f32>>,
    /// Fundamental cycles contained in each sample (sets the playback pitch)
    pub cycles: Vec<f32>,
    /// Octave-decimated copies of each sample for band-limited fast reads (`sample_read`).
    mips: Vec<Vec<Vec<f32>>>,
    spec: Vec<Vec<f32>>,
    spec_frames: Vec<usize>,
    windows: Vec<f32>,
    /// The instruments OSC A / B / C play in Multisample mode.
    pub multi: multisample::Instruments,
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
        // 1: Punchy 808 bass transient + tail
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
        sample_read::warm();
        let mips = samples.iter().map(|s| sample_read::build_mips(s)).collect();
        let mut spec = Vec::with_capacity(samples.len());
        let mut spec_frames = Vec::with_capacity(samples.len());
        for (s, c) in samples.iter().zip(cycles.iter()) {
            let (a, f) = spectral::analyze(s, *c);
            spec.push(a);
            spec_frames.push(f);
        }
        Self {
            samples,
            cycles,
            mips,
            spec,
            spec_frames,
            windows: spectral::build_window_tables(),
            multi: multisample::Instruments::default(),
        }
    }

    pub fn set_user(&mut self, slot: usize, data: &[f32], cycles: f32) {
        if data.len() < 16 {
            return;
        }
        let idx = NUM_BUILTIN_SAMPLES + slot.min(NUM_USER_SAMPLES - 1);
        self.samples[idx] = data
            .iter()
            .map(|v| if v.is_finite() { v.clamp(-4.0, 4.0) } else { 0.0 })
            .collect();
        self.cycles[idx] = cycles.max(0.01);
        self.mips[idx] = sample_read::build_mips(&self.samples[idx]);
        let (a, f) = spectral::analyze(&self.samples[idx], self.cycles[idx]);
        self.spec[idx] = a;
        self.spec_frames[idx] = f;
    }

    #[inline(always)]
    pub fn cycles_of(&self, bank: usize) -> f32 {
        self.cycles[bank % self.cycles.len()]
    }

    #[inline(always)]
    pub fn len_of(&self, bank: usize) -> usize {
        self.samples[bank % self.samples.len()].len()
    }

    /// Wrapping read at the recorded speed.
    #[inline(always)]
    pub fn read_interp(&self, bank: usize, pos_norm: f32) -> f32 {
        self.read_bl(bank, pos_norm as f64, 1.0, true)
    }

    /// Non-wrapping read at the recorded speed; `pos_norm` is clamped to the buffer.
    #[inline(always)]
    pub fn read_region(&self, bank: usize, pos_norm: f64) -> f32 {
        self.read_bl(bank, pos_norm, 1.0, false)
    }

    /// Band-limited read at normalised `pos_norm` for playback moving `ratio` recorded frames per output
    /// sample: wrapping around the buffer, or holding its first and last frames.
    #[inline(always)]
    pub fn read_bl(&self, bank: usize, pos_norm: f64, ratio: f32, wrap: bool) -> f32 {
        let b = bank % self.samples.len();
        let mips = &self.mips[b];
        let (level, stretch) = sample_read::level_for(ratio, mips.len());
        let buf: &[f32] = if level == 0 { &self.samples[b] } else { &mips[level - 1] };
        let n = buf.len();
        let last = n as i64 - 1;
        if wrap {
            let p = pos_norm.rem_euclid(1.0) * n as f64;
            sample_read::read(p, stretch, |i| buf[i.rem_euclid(n as i64) as usize])
        } else {
            let p = (pos_norm.clamp(0.0, 1.0) * n as f64).min(last as f64);
            sample_read::read(p, stretch, |i| buf[i.clamp(0, last) as usize])
        }
    }

    #[inline(always)]
    pub fn window(&self, shape: u8, u: f32) -> f32 {
        let s = (shape as usize).min(spectral::NUM_GRAIN_WINDOWS - 1) * (spectral::WINDOW_LEN + 1);
        let p = u.clamp(0.0, 1.0) * spectral::WINDOW_LEN as f32;
        let i = (p as usize).min(spectral::WINDOW_LEN - 1);
        let f = p - i as f32;
        self.windows[s + i] + (self.windows[s + i + 1] - self.windows[s + i]) * f
    }

    /// Harmonic amplitudes at normalised position `pos`, interpolated between analysis frames.
    pub fn spec_frame(&self, bank: usize, pos: f64, out: &mut [f32; SPEC_H]) {
        let b = bank % self.spec.len();
        let frames = self.spec_frames[b];
        let data = &self.spec[b];
        let fp = (pos.clamp(0.0, 1.0) * (frames - 1) as f64) as f32;
        let f0 = (fp as usize).min(frames - 1);
        let f1 = (f0 + 1).min(frames - 1);
        let t = fp - f0 as f32;
        for h in 0..SPEC_H {
            let a = data[f0 * SPEC_H + h];
            out[h] = a + (data[f1 * SPEC_H + h] - a) * t;
        }
    }

    /// Display data: kind 0 = min/max pairs across `out.len() / 2` columns,
    /// kind 1 = spectrogram, `SPEC_VIEW_COLS` columns of `SPEC_VIEW_ROWS` harmonic magnitudes.
    pub fn view(&self, bank: usize, kind: u32, out: &mut [f32]) {
        out.fill(0.0);
        let b = bank % self.samples.len();
        if kind == 1 {
            let frames = self.spec_frames[b];
            let data = &self.spec[b];
            for c in 0..SPEC_VIEW_COLS {
                let f = c * frames / SPEC_VIEW_COLS;
                for r in 0..SPEC_VIEW_ROWS {
                    if let Some(o) = out.get_mut(c * SPEC_VIEW_ROWS + r) {
                        *o = data[f * SPEC_H + r * SPEC_H / SPEC_VIEW_ROWS];
                    }
                }
            }
            return;
        }
        let buf = &self.samples[b];
        let cols = out.len() / 2;
        for c in 0..cols {
            let i0 = c * buf.len() / cols;
            let i1 = ((c + 1) * buf.len() / cols).max(i0 + 1).min(buf.len());
            let (mut lo, mut hi) = (0.0_f32, 0.0_f32);
            for v in &buf[i0..i1] {
                lo = lo.min(*v);
                hi = hi.max(*v);
            }
            out[c * 2] = lo;
            out[c * 2 + 1] = hi;
        }
    }
}

impl Default for SampleLibrary {
    fn default() -> Self {
        Self::new()
    }
}

/// A zone's playback region in frames: from its offset to its end (exclusive) inside the sample.
#[inline(always)]
fn ms_region(z: &multisample::Zone, frames: usize) -> (usize, usize) {
    let end = if z.end == 0 {
        frames
    } else {
        (z.end as usize).min(frames)
    };
    ((z.offset as usize).min(end), end)
}

/// The zone's loop inside its region, when it has one at least two frames long.
#[inline(always)]
fn ms_loop(z: &multisample::Zone, start: usize, end: usize) -> Option<(usize, usize)> {
    let (ls, le) = (z.loop_start as usize, (z.loop_end as usize).min(end));
    (matches!(z.loop_mode, LoopMode::Continuous | LoopMode::Sustain) && ls >= start && le >= ls + 2).then_some((ls, le))
}

/// Ordered playback region (start, end) in normalised sample position.
#[inline(always)]
fn sample_region(params: &OscParams) -> (f64, f64) {
    let start = (params.smp_start as f64).clamp(0.0, 1.0 - SAMPLE_MIN_REGION);
    let end = (params.smp_end as f64).clamp(start + SAMPLE_MIN_REGION, 1.0);
    (start, end)
}

/// The active loop: ordered bounds (the region itself for Scan / One-Shot, the second half for Tailed,
/// else the loop markers, moved with the start marker when Relative and kept at the knobs' length when
/// Linked) and whether the markers are crossed, which plays the loop the other way.
#[inline(always)]
fn loop_geom(params: &OscParams) -> (f64, f64, bool) {
    let (start, end) = sample_region(params);
    match params.smp_loop {
        SampleLoop::Scan | SampleLoop::OneShot => (start, end, false),
        SampleLoop::Tailed => (start + 0.5 * (end - start), end, false),
        _ => {
            let x = &params.sx;
            let shift = if x.relative { start } else { 0.0 };
            let a = params.smp_loop_start as f64 + shift;
            let b = if x.link {
                a + x.link_len as f64
            } else {
                params.smp_loop_end as f64 + shift
            };
            let crossed = b < a;
            let (lo, hi) = if crossed { (b, a) } else { (a, b) };
            let ls = lo.clamp(start, end - SAMPLE_MIN_REGION);
            let le = hi.clamp(ls + SAMPLE_MIN_REGION, end);
            (ls, le, crossed)
        }
    }
}

#[inline(always)]
fn loop_bounds(params: &OscParams) -> (f64, f64) {
    let (ls, le, _) = loop_geom(params);
    (ls, le)
}

/// Loop behaviour after crossed markers and Tailed are resolved.
#[inline(always)]
fn loop_kind(params: &OscParams, crossed: bool) -> SampleLoop {
    match (params.smp_loop, crossed) {
        (SampleLoop::Forward, true) => SampleLoop::Reverse,
        (SampleLoop::Reverse, true) => SampleLoop::Forward,
        (SampleLoop::Tailed, _) => SampleLoop::Forward,
        (m, _) => m,
    }
}

/// Crossfade of a wrapping loop `[ls, le)`: the zone `[le - len, le)` blends into the material before the
/// loop start (`pre`), or, without room before it, `[ls, ls + len)` blends from the material after the
/// loop end. Both make the loop's last read flow into its first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Xfade {
    ls: f64,
    le: f64,
    len: f64,
    pre: bool,
}

impl Xfade {
    /// `amount` 0..1 of half the loop; `room_after` is how far the buffer runs past `le` (normalised).
    fn new(ls: f64, le: f64, amount: f32, room_after: f64) -> Option<Xfade> {
        let want = amount.clamp(0.0, 1.0) as f64 * 0.5 * (le - ls);
        if want <= 0.0 {
            return None;
        }
        let (pre, len) = if ls >= want || ls >= room_after {
            (true, want.min(ls))
        } else {
            (false, want.min(room_after))
        };
        (len > 1e-9).then_some(Xfade { ls, le, len, pre })
    }

    /// Inside the fade zone: (gain of the read at `p`, the other position, its gain). `looped`: the
    /// voice has wrapped (the after-end form only blends then).
    #[inline(always)]
    fn blend(&self, p: f64, looped: bool) -> Option<(f32, f64, f32)> {
        let span = self.le - self.ls;
        if self.pre {
            if p >= self.le - self.len && p < self.le {
                let (go, gi) = sample_play::xfade_gains(((p - (self.le - self.len)) / self.len) as f32);
                return Some((go, p - span, gi));
            }
        } else if looped && p >= self.ls && p < self.ls + self.len {
            let (go, gi) = sample_play::xfade_gains(((p - self.ls) / self.len) as f32);
            return Some((gi, p + span, go));
        }
        None
    }

    /// The crossfaded read at `p`.
    #[inline(always)]
    fn read(&self, p: f64, looped: bool, read: impl Fn(f64) -> f32) -> f32 {
        match self.blend(p, looped) {
            Some((g, at, go)) => read(p) * g + read(at) * go,
            None => read(p),
        }
    }
}

/// Raised-cosine fade gain for `dist` samples from an edge over `len` samples.
#[inline(always)]
fn edge_gain(dist: f64, len: f64) -> f32 {
    if len <= 0.0 || dist >= len {
        1.0
    } else {
        let x = (dist.max(0.0) / len) as f32;
        0.5 - 0.5 * (PI * x).cos()
    }
}

/// Tempo lock factor: host tempo over the sample's tempo when SYNC is on and the tempo is known.
#[inline(always)]
fn tempo_factor(params: &OscParams) -> f32 {
    if params.smp_tempo_sync && params.smp_bpm > 1.0 {
        params.host_bpm / params.smp_bpm
    } else {
        1.0
    }
}

/// Playhead speed of Granular and Spectral (normalised positions per sample, unsigned): SCAN times its
/// range, tempo lock and key tracking, or the region over its length in beats when Length to BPM is on.
#[inline(always)]
fn scan_step(params: &OscParams, freq: f32, buf_len: f64, sample_rate: f32) -> f64 {
    let x = &params.sx;
    if x.len_to_bpm {
        let (start, end) = sample_region(params);
        let secs = sample_play::div_seconds(x.len_beats, params.host_bpm).max(1e-3);
        return (end - start) / (secs as f64 * sample_rate as f64);
    }
    let mut s = params.scan.abs() * x.scan_mult() * tempo_factor(params);
    if x.scan_keytrack {
        s *= freq / midi_to_hz(params.smp_root);
    }
    s as f64 / buf_len
}

const SUPER_SPACING: [f32; 7] = [
    -1.0,
    -0.571_559_5,
    -0.177_451_6,
    0.0,
    0.180_984_1,
    0.565_02,
    0.976_639_6,
];

#[inline(always)]
fn uni_offset(mode: u8, u: f32, rand: f32) -> f32 {
    match mode {
        1 => {
            let x = (u + 1.0) * 3.0;
            let i = (x as usize).min(5);
            let f = x - i as f32;
            SUPER_SPACING[i] + (SUPER_SPACING[i + 1] - SUPER_SPACING[i]) * f
        }
        2 => u * u.abs(),
        3 => u.signum() * u.abs().sqrt(),
        4 => rand,
        _ => u,
    }
}

#[derive(Clone, Copy, Default)]
struct UniVoice {
    u: f32,
    detune: f32,
    stack: f32,
    gain_l: f32,
    gain_r: f32,
    power: f32,
}

#[derive(Clone, Copy, Default)]
struct Unison {
    n: usize,
    center: (usize, usize),
    gains: (f32, f32),
    max_st: f32,
}

impl Unison {
    #[inline(always)]
    fn new(params: &OscParams) -> Self {
        let n = params.unison.clamp(1, MAX_UNISON);
        Self {
            n,
            center: ((n - 1) / 2, n / 2),
            gains: if n <= 2 { (1.0, 1.0) } else { blend_gains(params.blend) },
            max_st: params.detune * params.detune * params.uni_range,
        }
    }

    #[inline(always)]
    fn voice(&self, params: &OscParams, v: usize, rand: f32) -> UniVoice {
        let is_center = v == self.center.0 || v == self.center.1;
        let (u, pan) = if self.n == 1 {
            (0.0_f32, 0.0_f32)
        } else {
            let u = (v as f32) / ((self.n - 1) as f32) * 2.0 - 1.0;
            (u, u * params.spread)
        };
        let off = if self.n == 1 {
            0.0
        } else {
            uni_offset(params.uni_mode, u, rand)
        };
        let g = if is_center { self.gains.0 } else { self.gains.1 };
        UniVoice {
            u,
            detune: semitones_to_ratio(off * self.max_st),
            stack: if params.stack != 0 {
                stack_ratio(params.stack, v, is_center)
            } else {
                1.0
            },
            gain_l: g * (0.5 * (1.0 - pan)).sqrt(),
            gain_r: g * (0.5 * (1.0 + pan)).sqrt(),
            power: g * g,
        }
    }
}

#[inline(always)]
fn spread_amt(base: f32, u: f32, spread: f32) -> f32 {
    if spread <= 0.0 {
        base
    } else {
        (base + u * spread * 0.5).clamp(0.0, 1.0)
    }
}

#[inline(always)]
fn fm_mult(params: &OscParams, w1: f32, w2: f32, xm: [f32; 2], depth: f32) -> f32 {
    crate::osc_opts::fm_ratio(params, [w1, w2], xm, depth)
}

#[inline(always)]
fn pd_offset(params: &OscParams, w1: f32, w2: f32, xm: [f32; 2]) -> f32 {
    let mut pd = 0.0;
    if params.warp1_mode == WarpMode::PdFromOther {
        pd += xm[0] * w1;
    }
    if params.warp2_mode == WarpMode::PdFromOther {
        pd += xm[1] * w2;
    }
    pd
}

/// Source read speed (normalised positions per sample) for sample-based modes.
#[inline(always)]
fn sample_speed(params: &OscParams, freq: f32, base_freq: f32, lib: &SampleLibrary, sample_rate: f32) -> f32 {
    let root_hz = midi_to_hz(params.smp_root);
    let pitch_hz = if params.smp_keytrack {
        freq
    } else {
        root_hz * freq / base_freq.max(1.0)
    };
    let cycles = lib.cycles_of(params.bank) * root_hz / midi_to_hz(SAMPLE_ROOT_DEFAULT);
    pitch_hz / (cycles * sample_rate)
}

/// One set of warp modes as the wavetable oscillator renders them: filter states and, for the modes
/// that need it, the decimators back from the oversampled rate.
#[derive(Clone, Copy)]
struct WarpPath {
    modes: (WarpMode, WarpMode),
    os: bool,
    primed: bool,
    /// Each unison voice's warp amounts as this path last played them: a path fading out keeps them.
    held: [[f32; 2]; MAX_UNISON],
    filt: [[[f32; 2]; 2]; MAX_UNISON],
    shapers: [[Adaa; 2]; MAX_UNISON],
    dec: [Decimator4; 2],
    /// Each unison voice's table cursor and what it was taken from: retaken only when that changes.
    cur: [WtViewCursor; MAX_UNISON],
    cur_key: [(WtViewKey, [u32; 3]); MAX_UNISON],
}

impl WarpPath {
    fn new(modes: (WarpMode, WarpMode)) -> Self {
        Self {
            modes,
            os: modes.0.needs_oversampling() || modes.1.needs_oversampling(),
            primed: false,
            held: [[0.0; 2]; MAX_UNISON],
            filt: [[[0.0; 2]; 2]; MAX_UNISON],
            shapers: [[Adaa::NEW; 2]; MAX_UNISON],
            dec: [Decimator4::NEW; 2],
            cur: [WtViewCursor::SILENT; MAX_UNISON],
            cur_key: [((usize::MAX, 0, 0, 0), [0; 3]); MAX_UNISON],
        }
    }
}

/// What every warp path of a wavetable oscillator shares for one sample.
struct WarpRun<'a, 'b> {
    bank: &'a WtView<'b>,
    view: WtViewKey,
    smooth: f32,
    xm: [f32; 2],
    var: f32,
    sample_rate: f32,
    remap: &'a RemapShape,
}

impl WarpPath {
    /// Sum of `taps` through this path's warps, at four times the rate with the steps corrected and
    /// decimated back when the modes need it, in time with the plain rate. A path `fading` out
    /// plays on with the warp amounts it had.
    #[inline(always)]
    fn render(&mut self, taps: &[VoiceTap], r: &WarpRun, fading: bool) -> (f32, f32) {
        if !fading {
            for (h, t) in self.held.iter_mut().zip(taps) {
                *h = [t.w1, t.w2];
            }
        }
        if self.os && !self.primed {
            self.primed = true;
            for k in (1..=WARP_PRIME).rev() {
                self.run(taps, r, k as f32);
            }
        }
        self.run(taps, r, 0.0)
    }

    /// `run` with both warps Off: the table at each tap's phase, nothing in between.
    #[inline(always)]
    fn run_plain(&mut self, taps: &[VoiceTap], r: &WarpRun) -> (f32, f32) {
        let (mut l, mut rr) = (0.0_f32, 0.0_f32);
        for (v, t) in taps.iter().enumerate() {
            let read_inc = t.inc.abs();
            let key = (r.view, [t.wt.to_bits(), read_inc.to_bits(), r.smooth.to_bits()]);
            if self.cur_key[v] != key {
                self.cur_key[v] = key;
                self.cur[v] = r.bank.cursor_smooth(t.wt, read_inc, r.smooth);
            }
            let s = r.bank.read(&self.cur[v], t.p);
            l += s * t.gain_l;
            rr += s * t.gain_r;
        }
        (l, rr)
    }

    /// One output sample with the phases `back` samples behind the taps.
    #[inline(always)]
    fn run(&mut self, taps: &[VoiceTap], r: &WarpRun, back: f32) -> (f32, f32) {
        let (m1, m2) = self.modes;
        if m1 == WarpMode::Off && m2 == WarpMode::Off {
            return self.run_plain(taps, r);
        }
        let subs = if self.os { WARP_OS } else { 1 };
        let run_rate = r.sample_rate * subs as f32;
        let odd_even = m1 == WarpMode::OddEven || m2 == WarpMode::OddEven;
        let shaped = self.os && (m1.shapes() || m2.shapes());
        let mut acc = [[0.0_f32; 2]; WARP_OS];
        let filt = self.filt.iter_mut().zip(self.shapers.iter_mut());
        for (v, ((t, (f, sh)), &[w1, w2])) in taps.iter().zip(filt).zip(&self.held).enumerate() {
            let ws = WarpSet {
                remap: r.remap,
                m1,
                a1: w1,
                m2,
                a2: w2,
                xm: r.xm,
                var: r.var,
                odd_even,
            };
            let rate = read_rate(m1, w1, r.remap) * read_rate(m2, w2, r.remap);
            // a shaper hears the table band-limited to the output rate, so what it adds starts low
            let band = if shaped { 1 } else { subs };
            let read_inc = t.inc.abs() * rate / band as f32;
            let key = (r.view, [t.wt.to_bits(), read_inc.to_bits(), r.smooth.to_bits()]);
            if self.cur_key[v] != key {
                self.cur_key[v] = key;
                self.cur[v] = r.bank.cursor_smooth(t.wt, read_inc, r.smooth);
            }
            let cur = &self.cur[v];
            let dt = t.inc / subs as f32;
            let blep = self.os && dt > 0.0 && dt < 0.25;
            let flip = if blep { ws.flip_edge() } else { None };
            let corners = if blep { ws.corners() } else { Corners::default() };
            let p0 = if self.os {
                (t.p + t.inc * (WARP_LEAD - back)).rem_euclid(1.0)
            } else {
                t.p
            };
            for (j, out) in acc.iter_mut().enumerate().take(subs) {
                let ph = if j == 0 {
                    p0
                } else {
                    (p0 + dt * j as f32).rem_euclid(1.0)
                };
                let mut s = ws.read(r.bank, cur, ph);
                if blep {
                    s += ws.blep(r.bank, cur, ph, 0.0, dt);
                    if let Some(e) = flip {
                        s += ws.blep(r.bank, cur, ph, e, dt);
                    }
                    if let Some(e) = ws.quant_step(ph) {
                        s += ws.blep_across(r.bank, cur, ph, e, dt);
                    }
                    for &e in &corners.at[..corners.n] {
                        s += ws.blamp(r.bank, cur, ph, e, dt);
                    }
                }
                if self.os {
                    s = sh[0].shape(s, m1, w1, r.xm[0], &mut f[0], t.freq, run_rate);
                    s = sh[1].shape(s, m2, w2, r.xm[1], &mut f[1], t.freq, run_rate);
                } else {
                    s = apply_amp_warp(s, m1, w1, r.xm[0], &mut f[0], t.freq, run_rate);
                    s = apply_amp_warp(s, m2, w2, r.xm[1], &mut f[1], t.freq, run_rate);
                }
                out[0] += s * t.gain_l;
                out[1] += s * t.gain_r;
            }
        }
        if self.os {
            (
                self.dec[0].process(acc.map(|a| a[0])),
                self.dec[1].process(acc.map(|a| a[1])),
            )
        } else {
            (acc[0][0], acc[0][1])
        }
    }
}

/// What a wavetable unison voice reads this sample, whatever warp path renders it.
#[derive(Clone, Copy, Default)]
struct VoiceTap {
    p: f32,
    inc: f32,
    freq: f32,
    wt: f32,
    w1: f32,
    w2: f32,
    gain_l: f32,
    gain_r: f32,
}

/// Both warp slots of one unison voice, as one function of the oscillator phase.
#[derive(Clone, Copy)]
struct WarpSet<'a> {
    remap: &'a RemapShape,
    m1: WarpMode,
    a1: f32,
    m2: WarpMode,
    a2: f32,
    xm: [f32; 2],
    var: f32,
    odd_even: bool,
}

impl WarpSet<'_> {
    /// The table through both phase warps, Odd/Even, the flips and the sync window, at phase `p`.
    #[inline(always)]
    fn read(&self, bank: &WtView, cur: &WtViewCursor, p: f32) -> f32 {
        self.read_with(p, |q| bank.read(cur, q))
    }

    /// `read` from any table: `table` gives the unwarped table at a phase.
    #[inline(always)]
    fn read_with(&self, p: f32, table: impl Fn(f32) -> f32) -> f32 {
        let p1 = phase_warp(p, self.m1, self.a1, self.xm[0], self.remap);
        let p2 = phase_warp(p1, self.m2, self.a2, self.xm[1], self.remap);
        let mut s = table(p2);
        if self.odd_even {
            let opp = table((p2 + 0.5).fract());
            s = apply_odd_even_slots(s, opp, self.m1, self.a1, self.m2, self.a2);
        }
        s * slot_gain(p, self.m1, self.a1, self.var) * slot_gain(p1, self.m2, self.a2, self.var)
    }

    /// Where in the oscillator cycle Flip steps, when that is known without inverting a phase warp.
    #[inline(always)]
    fn flip_edge(&self) -> Option<f32> {
        if self.m1 == WarpMode::Flip && self.a1 > 1e-5 && self.a1 < 1.0 {
            Some(self.a1)
        } else if self.m2 == WarpMode::Flip && self.a2 > 1e-5 && self.a2 < 1.0 && !self.m1.moves_phase() {
            Some(self.a2)
        } else {
            None
        }
    }

    /// The Quantize step nearest phase `p` after the cycle start, when that is known without
    /// inverting a phase warp.
    #[inline(always)]
    fn quant_step(&self, p: f32) -> Option<f32> {
        let amt = if self.m1 == WarpMode::Quantize {
            self.a1
        } else if self.m2 == WarpMode::Quantize && !self.m1.moves_phase() {
            self.a2
        } else {
            return None;
        };
        if amt <= 1e-5 {
            return None;
        }
        let steps = quant_steps(amt);
        let k = (p * steps).round();
        (k >= 1.0 && k < steps).then(|| k / steps)
    }

    /// Where in the oscillator cycle the warped read changes slope, the cycle start included, when
    /// that is known without inverting a phase warp.
    #[inline(always)]
    fn corners(&self) -> Corners {
        let mut c = Corners::default();
        c.push(0.0);
        let (mode, amt) = if self.m1.moves_phase() || self.m2 == WarpMode::Off {
            (self.m1, self.a1)
        } else {
            (self.m2, self.a2)
        };
        match mode {
            WarpMode::AsymPlus if amt > 1e-5 => c.push(0.5 + amt * 0.42),
            WarpMode::AsymMinus if amt > 1e-5 => c.push(0.5 - amt * 0.42),
            WarpMode::AsymPlusMinus => c.push(0.5 + (amt * 2.0 - 1.0) * 0.42),
            WarpMode::Mirror => {
                let shift = mirror_shift(amt);
                c.push(0.5 * shift);
                c.push(0.5);
                c.push(1.0 - 0.5 * shift);
            }
            WarpMode::Pwm if amt > 1e-5 => {
                let w = pwm_width(amt);
                c.push(w * (1.0 - (0.5 * (1.0 - w)).min(1.0 / 32.0)));
            }
            _ => {}
        }
        c
    }

    /// PolyBLAMP correction at phase `p` (step `dt` per sample) for the change of slope at `edge`.
    #[inline(always)]
    fn blamp(&self, bank: &WtView, cur: &WtViewCursor, p: f32, edge: f32, dt: f32) -> f32 {
        let d = (p - edge).rem_euclid(1.0);
        let x = if d < dt {
            d / dt
        } else if d > 1.0 - dt {
            (1.0 - d) / dt
        } else {
            return 0.0;
        };
        const H: f32 = 1e-3;
        let at = |q: f32| self.read(bank, cur, q.rem_euclid(1.0));
        let after = (at(edge + H) - at(edge)) / H;
        let before = (at(edge - 1e-5) - at(edge - 1e-5 - H)) / H;
        let r = 1.0 - x;
        (after - before) * dt * r * r * r / 6.0
    }

    /// `blep` for a step whose height is read either side of `edge`.
    #[inline(always)]
    fn blep_across(&self, bank: &WtView, cur: &WtViewCursor, p: f32, edge: f32, dt: f32) -> f32 {
        let d = (p - edge).rem_euclid(1.0);
        if d >= dt && d <= 1.0 - dt {
            return 0.0;
        }
        let jump =
            self.read(bank, cur, (edge + 1e-5).rem_euclid(1.0)) - self.read(bank, cur, (edge - 1e-5).rem_euclid(1.0));
        0.5 * jump * poly_blep_at(d, dt)
    }

    /// PolyBLEP correction at phase `p` (step `dt` per sample) for the step the warped cycle makes at `edge`.
    #[inline(always)]
    fn blep(&self, bank: &WtView, cur: &WtViewCursor, p: f32, edge: f32, dt: f32) -> f32 {
        let d = (p - edge).rem_euclid(1.0);
        let pb = if d < dt {
            let x = d / dt;
            2.0 * x - x * x - 1.0
        } else if d > 1.0 - dt {
            let x = (d - 1.0) / dt;
            x * x + 2.0 * x + 1.0
        } else {
            return 0.0;
        };
        let jump = self.read(bank, cur, edge) - self.read(bank, cur, (edge - 1e-5).rem_euclid(1.0));
        0.5 * jump * pb
    }
}

/// The polyBLEP residual at distance `d` (cycles, wrapped) past a step, for phase step `dt`.
#[inline(always)]
fn poly_blep_at(d: f32, dt: f32) -> f32 {
    if d < dt {
        let x = d / dt;
        2.0 * x - x * x - 1.0
    } else if d > 1.0 - dt {
        let x = (d - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

/// Up to four slope corners of a warped cycle.
#[derive(Clone, Copy, Default)]
struct Corners {
    at: [f32; 4],
    n: usize,
}

impl Corners {
    #[inline(always)]
    fn push(&mut self, e: f32) {
        if self.n < self.at.len() {
            self.at[self.n] = e;
            self.n += 1;
        }
    }
}

#[derive(Clone)]
pub struct OscState {
    pan: PanGains,
    phases: [f32; MAX_UNISON],
    uni_rand: [f32; MAX_UNISON],
    uni_key: [u32; 8],
    uni_gen: u32,
    uni: Unison,
    uni_v: [UniVoice; MAX_UNISON],
    sample_pos: [f64; MAX_UNISON],
    region_pos: [f64; MAX_UNISON],
    region_dir: [f64; MAX_UNISON],
    region_done: [bool; MAX_UNISON],
    /// The voice has wrapped in its loop at least once.
    looped: [bool; MAX_UNISON],
    /// Play direction the knobs set (REVERSE xor a negative SCAN); a change turns every voice around.
    dir_sign: f64,
    /// Samples since note-on (for the edge fade).
    age: u32,
    warp_filt: [[[f32; 2]; 2]; MAX_UNISON],
    grains: [Grain; MAX_GRAINS],
    grain_timer: f32,
    /// Samples until each unison voice's spawn of the current period (spawn patterns); negative: none due.
    grain_pending: [f32; MAX_UNISON],
    spec_tab: Box<[[[f32; spectral::SPEC_TAB + 1]; 2]]>,
    spec_tick: u32,
    spec_fresh: bool,
    /// Frame weighting between stepped (0) and smooth (1), moving to the oscillator's WT POS
    /// smoothing switch; NaN until the first wavetable sample of a note.
    wt_smooth: f32,
    pub playhead: f32,
    /// Mono output before LEVEL and PAN: what a partner oscillator's FM / PD / AM / RM reads.
    pub last_mono: f32,
    /// Sidechain: keep rendering at LEVEL 0 and store the output before LEVEL in `key`.
    pub key_tap: bool,
    pub key: (f32, f32),
    /// A partner oscillator reads `last_mono`: keep rendering at LEVEL 0.
    pub mod_tap: bool,
    /// PHASE and RAND the running phases were set from, and each unison voice's RAND draw.
    phase_ref: (f32, f32),
    phase_draw: [f32; MAX_UNISON],
    /// Start placement of the note, and whether its first sample is still to come.
    placed: PlaceKey,
    fresh: bool,
    /// Multisample mode: which oscillator this is (the engine sets it), the note's zones and state.
    pub ms_slot: u8,
    pub ms: MsVoice,
    /// Right-channel warp filter state for stereo zones.
    ms_filt_r: [[[f32; 2]; 2]; MAX_UNISON],
    /// Wavetable warp paths: `path` renders the current modes, the other fades out over `xfade`.
    paths: [WarpPath; 2],
    path: usize,
    xfade: f32,
    /// Output gain ramping with the oscillator's on switch.
    on_gain: f32,
    /// Tests: render every warp at the plain rate, without band-limiting.
    #[cfg(test)]
    plain_warps: bool,
}

/// The knobs a note's start placement depends on.
type PlaceKey = (f32, f32, f32, f32, bool);

/// Which of OSC A / B / C a cross-mod warp reads (by default B reads A, A and C read B; see `osc_opts`).
/// A modulator still has to be switched on; its LEVEL, PAN and route do not matter.
pub fn cross_mod_taps(p: &[OscParams; 3]) -> [bool; 3] {
    let bits = crate::osc_opts::xmod_taps(p);
    core::array::from_fn(|o| bits & (1 << o) != 0)
}

fn place_key(params: &OscParams) -> PlaceKey {
    (
        params.smp_start,
        params.smp_end,
        params.uni_start,
        params.uni_span,
        params.scan < 0.0,
    )
}

impl OscState {
    pub fn new() -> Self {
        Self {
            pan: PanGains::default(),
            phases: [0.0; MAX_UNISON],
            uni_rand: [0.0; MAX_UNISON],
            uni_key: [u32::MAX; 8],
            uni_gen: 0,
            uni: Unison::default(),
            uni_v: [UniVoice::default(); MAX_UNISON],
            sample_pos: [0.0; MAX_UNISON],
            region_pos: [0.0; MAX_UNISON],
            region_dir: [1.0; MAX_UNISON],
            region_done: [false; MAX_UNISON],
            looped: [false; MAX_UNISON],
            dir_sign: 1.0,
            age: 0,
            warp_filt: [[[0.0; 2]; 2]; MAX_UNISON],
            grains: [Grain::default(); MAX_GRAINS],
            grain_timer: 0.0,
            grain_pending: [-1.0; MAX_UNISON],
            spec_tab: vec![[[0.0; spectral::SPEC_TAB + 1]; 2]; MAX_UNISON].into_boxed_slice(),
            spec_tick: 0,
            spec_fresh: true,
            wt_smooth: f32::NAN,
            playhead: -1.0,
            last_mono: 0.0,
            key_tap: false,
            key: (0.0, 0.0),
            mod_tap: false,
            phase_ref: (f32::NAN, f32::NAN),
            phase_draw: [0.0; MAX_UNISON],
            placed: (0.0, 1.0, 0.0, 0.0, false),
            fresh: false,
            ms_slot: 0,
            ms: MsVoice::default(),
            ms_filt_r: [[[0.0; 2]; 2]; MAX_UNISON],
            paths: [WarpPath::new((WarpMode::Off, WarpMode::Off)); 2],
            path: 0,
            xfade: 0.0,
            on_gain: 1.0,
            #[cfg(test)]
            plain_warps: false,
        }
    }

    /// Still sounding while its oscillator is switched off: the switch ramp is under way.
    pub fn fading_out(&self) -> bool {
        self.on_gain > 0.0
    }

    /// `keep_phase`: the voice was still sounding, so the wavetable phase carries on.
    pub fn note_on(&mut self, params: &OscParams, rng: &mut Rng, keep_phase: bool) {
        if !keep_phase {
            for (p, d) in self.phases.iter_mut().zip(&mut self.phase_draw) {
                *d = rng.next_f32();
                *p = (params.phase + *d * params.phase_rand).rem_euclid(1.0);
            }
            self.phase_ref = (params.phase, params.phase_rand);
            self.wt_smooth = f32::NAN;
            self.paths[0] = self.warp_path((params.warp1_mode, params.warp2_mode));
            self.path = 0;
            self.xfade = 0.0;
            self.on_gain = if params.enabled { 1.0 } else { 0.0 };
        }
        let n = params.unison.clamp(1, MAX_UNISON);
        if params.uni_mode == 4 {
            for r in self.uni_rand.iter_mut().take(n) {
                *r = rng.next_bipolar();
            }
            self.uni_gen = self.uni_gen.wrapping_add(1);
        }
        self.place(params, rng);
        self.placed = place_key(params);
        self.fresh = true;
        self.ms.fresh = true;
        self.warp_filt = [[[0.0; 2]; 2]; MAX_UNISON];
        self.ms_filt_r = [[[0.0; 2]; 2]; MAX_UNISON];
        self.grain_timer = 0.0;
        self.grain_pending = [-1.0; MAX_UNISON];
        self.age = 0;
        self.spec_tick = 0;
        self.spec_fresh = true;
        for g in &mut self.grains {
            g.active = false;
        }
    }

    /// Running phase of each unison voice.
    pub fn phases(&self) -> [f32; MAX_UNISON] {
        self.phases
    }

    /// Phase memory: starts the note's unison voices at `phases` instead of PHASE and RAND.
    pub fn set_phases(&mut self, phases: [f32; MAX_UNISON]) {
        self.phases = phases;
    }

    /// Where each unison voice starts in the sample region.
    /// Unison layout (detune ratios, pans, gains) rebuilt only when a setting it depends on changes.
    #[inline(always)]
    fn unison(&mut self, params: &OscParams) -> Unison {
        let key = [
            params.unison as u32,
            params.uni_mode as u32 | (params.stack as u32) << 8,
            params.detune.to_bits(),
            params.blend.to_bits(),
            params.spread.to_bits(),
            params.uni_range.to_bits(),
            self.uni_gen,
            0,
        ];
        if key != self.uni_key {
            self.uni_key = key;
            self.uni = Unison::new(params);
            for v in 0..self.uni.n {
                self.uni_v[v] = self.uni.voice(params, v, self.uni_rand[v]);
            }
        }
        self.uni
    }

    fn place(&mut self, params: &OscParams, rng: &mut Rng) {
        let n = params.unison.clamp(1, MAX_UNISON);
        let (start, end) = sample_region(params);
        let rev = params.smp_reverse ^ (params.scan < 0.0);
        self.dir_sign = if rev { -1.0 } else { 1.0 };
        for v in 0..MAX_UNISON {
            let mut off = 0.0_f32;
            if n > 1 && v < n {
                off = params.uni_span * v as f32 / (n - 1) as f32;
                if params.uni_start > 0.0 {
                    off += rng.next_f32() * params.uni_start;
                }
                off = off.rem_euclid(1.0);
            }
            let span = (end - start) * off as f64;
            self.region_dir[v] = if rev { -1.0 } else { 1.0 };
            self.region_pos[v] = if rev { end - span } else { start + span };
            self.region_done[v] = false;
            self.looped[v] = false;
            self.sample_pos[v] = (params.wt_pos * 0.5 + off) as f64;
        }
    }

    /// Catches up with PHASE, RAND and the start knobs as the matrix moved them: the phases shift by
    /// the change, and a note places itself again on its first sample when its start knobs differ.
    fn follow_knobs(&mut self, params: &OscParams, rng: &mut Rng) {
        let now = (params.phase, params.phase_rand);
        if now != self.phase_ref {
            // NaN: no note has set the phases yet, there is nothing to shift
            if !self.phase_ref.0.is_nan() {
                let (dp, dr) = (now.0 - self.phase_ref.0, now.1 - self.phase_ref.1);
                for (p, d) in self.phases.iter_mut().zip(&self.phase_draw) {
                    *p = (*p + dp + d * dr).rem_euclid(1.0);
                }
            }
            self.phase_ref = now;
        }
        if self.fresh {
            self.fresh = false;
            let key = place_key(params);
            if key != self.placed {
                self.place(params, rng);
                self.placed = key;
            }
        }
        // REVERSE and the sign of SCAN act live: the playhead turns around where it is
        let sign = if params.smp_reverse ^ (params.scan < 0.0) {
            -1.0
        } else {
            1.0
        };
        if sign != self.dir_sign {
            self.dir_sign = sign;
            for d in &mut self.region_dir {
                *d = -*d;
            }
        }
    }

    /// Process one stereo sample for this oscillator.
    /// `mod_osc_val` is what both warp slots' FM / PD / AM / RM read (see `process_sample_x`).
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
        self.process_sample_x(
            params,
            base_freq,
            pitch_mod_st,
            wt_pos_mod,
            warp1_mod,
            warp2_mod,
            level_mod,
            [mod_osc_val; 2],
            wt_lib,
            sample_lib,
            sample_rate,
            rng,
        )
    }

    /// As `process_sample`, with what WARP 1 and WARP 2 each read from their cross-mod source.
    #[allow(clippy::too_many_arguments)]
    pub fn process_sample_x(
        &mut self,
        params: &OscParams,
        base_freq: f32,
        pitch_mod_st: f32,
        wt_pos_mod: f32,
        warp1_mod: f32,
        warp2_mod: f32,
        level_mod: f32,
        xm: [f32; 2],
        wt_lib: &WavetableLibrary,
        sample_lib: &SampleLibrary,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        if params.enabled {
            self.on_gain = (self.on_gain + 1.0 / (OSC_SWITCH_S * sample_rate).max(1.0)).min(1.0);
        } else {
            self.on_gain = (self.on_gain - 1.0 / (OSC_SWITCH_S * sample_rate).max(1.0)).max(0.0);
            if self.on_gain <= 0.0 {
                self.last_mono = 0.0;
                self.key = (0.0, 0.0);
                return (0.0, 0.0);
            }
        }
        self.follow_knobs(params, rng);
        self.age = self.age.saturating_add(1);
        let level = (params.level + level_mod).clamp(0.0, 1.25);
        // A level held at zero by modulation keeps the phase running, so audio-rate level modulation stays AM
        if level <= 1e-5 && level_mod == 0.0 && params.route != OscRoute::None && !self.key_tap && !self.mod_tap {
            self.last_mono = 0.0;
            return (0.0, 0.0);
        }

        let total_st = (params.octave * 12 + params.semitone) as f32 + params.fine_cents * 0.01 + pitch_mod_st;
        let freq = (base_freq * semitones_to_ratio(total_st)).clamp(params.opts.min_hz(), sample_rate * 0.45);
        let wt_pos = (params.wt_pos + wt_pos_mod).clamp(0.0, 1.0);
        let w1 = (params.warp1_amt + warp1_mod).clamp(0.0, 1.0);
        let w2 = (params.warp2_amt + warp2_mod).clamp(0.0, 1.0);

        let (mut out_l, mut out_r) = match params.mode {
            OscMode::Wavetable => self.process_wavetable(params, freq, wt_pos, w1, w2, xm, wt_lib, sample_rate),
            OscMode::Sample => {
                self.process_sample_mode(params, freq, base_freq, wt_pos, w1, w2, xm, sample_lib, sample_rate)
            }
            OscMode::Multisample if sample_lib.multi.get(self.ms_slot as usize).is_some() => {
                let slot = self.ms_slot as usize;
                let gen = sample_lib.multi.generation(slot);
                match sample_lib.multi.get(slot) {
                    Some(inst) => {
                        self.process_multisample(params, freq, base_freq, w1, w2, xm, inst, gen, sample_rate, rng)
                    }
                    None => (0.0, 0.0),
                }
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
                self.process_sample_mode(&zoned, freq, base_freq, wt_pos, w1, w2, xm, sample_lib, sample_rate)
            }
            OscMode::Granular => self.process_granular(
                params,
                freq,
                base_freq,
                wt_pos,
                w1,
                w2,
                xm,
                sample_lib,
                sample_rate,
                rng,
            ),
            OscMode::Spectral => self.process_spectral(params, freq, wt_pos, w1, w2, xm, sample_lib, sample_rate),
        };

        out_l *= self.on_gain;
        out_r *= self.on_gain;

        // Constant-power pan
        let pan_angle = (params.pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * (PI * 0.5);
        let (c, s) = self.pan.at(pan_angle);
        let pan_l = c * std::f32::consts::SQRT_2;
        let pan_r = s * std::f32::consts::SQRT_2;

        self.last_mono = 0.5 * (out_l + out_r);
        if self.key_tap {
            self.key = (out_l * pan_l, out_r * pan_r);
        }
        out_l *= level * pan_l;
        out_r *= level * pan_r;

        // Route None is resolved by the mixer so bus sends still carry the signal.
        (out_l, out_r)
    }

    #[allow(clippy::too_many_arguments)]
    fn process_wavetable(
        &mut self,
        params: &OscParams,
        freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        xm: [f32; 2],
        wt_lib: &WavetableLibrary,
        sample_rate: f32,
    ) -> (f32, f32) {
        let goal = if params.wt_smooth { 1.0 } else { 0.0 };
        let step = 1.0 / (WT_SMOOTH_S * sample_rate).max(1.0);
        self.wt_smooth = if self.wt_smooth.is_nan() {
            goal
        } else if self.wt_smooth < goal {
            (self.wt_smooth + step).min(goal)
        } else {
            (self.wt_smooth - step).max(goal)
        };
        let smooth = self.wt_smooth;
        let uni = self.unison(params);
        // True FM modulates instantaneous frequency before phase integration
        let fm = fm_mult(params, w1, w2, xm, 3.5);

        let mut taps = [VoiceTap::default(); MAX_UNISON];
        let mut norm = 0.0_f32;
        for (v, tap) in taps.iter_mut().enumerate().take(uni.n) {
            let uv = self.uni_v[v];
            let mut voice_freq = freq * uv.detune * fm;
            if params.stack != 0 {
                voice_freq = (voice_freq * uv.stack).min(sample_rate * 0.45);
            }
            let inc = voice_freq / sample_rate;
            let raw_p = self.phases[v];
            let next = raw_p + inc;
            self.phases[v] = next - next.floor();
            *tap = VoiceTap {
                p: raw_p,
                inc,
                freq: voice_freq.abs(),
                wt: spread_amt(wt_pos, uv.u, params.uni_wt),
                w1: spread_amt(w1, uv.u, params.uni_warp1),
                w2: spread_amt(w2, uv.u, params.uni_warp2),
                gain_l: uv.gain_l,
                gain_r: uv.gain_r,
            };
            norm += uv.power;
        }
        let taps = &taps[..uni.n];

        let modes = (params.warp1_mode, params.warp2_mode);
        let fade_step = 1.0 / (WARP_XFADE_S * sample_rate).max(1.0);
        if modes != self.paths[self.path].modes {
            if self.xfade <= 0.0 {
                self.path ^= 1;
                self.paths[self.path] = self.warp_path(modes);
                self.xfade = 1.0;
            } else if modes == self.paths[self.path ^ 1].modes {
                // back to the modes still fading out: they fade in again from where they are
                self.path ^= 1;
                self.xfade = 1.0 - self.xfade;
            }
            // other modes wait for the running fade to finish: replacing the path fading out would cut it
        }
        let bank = wt_lib.view(params.bank);
        let r = WarpRun {
            bank: &bank,
            view: bank.key(),
            smooth,
            xm,
            var: params.sync_var,
            sample_rate,
            remap: &params.remap,
        };
        let (mut sum_l, mut sum_r) = self.paths[self.path].render(taps, &r, false);
        if self.xfade > 0.0 {
            let (old_l, old_r) = self.paths[self.path ^ 1].render(taps, &r, true);
            let x = self.xfade.min(1.0);
            sum_l += (old_l - sum_l) * x;
            sum_r += (old_r - sum_r) * x;
            self.xfade = (self.xfade - fade_step).max(0.0);
        }

        let inv = 1.0 / norm.sqrt().max(1.0);
        (sum_l * inv * 1.414, sum_r * inv * 1.414)
    }

    fn warp_path(&self, modes: (WarpMode, WarpMode)) -> WarpPath {
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut p = WarpPath::new(modes);
        #[cfg(test)]
        {
            p.os &= !self.plain_warps;
        }
        p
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
        xm: [f32; 2],
        sample_lib: &SampleLibrary,
        sample_rate: f32,
    ) -> (f32, f32) {
        let len = sample_lib.len_of(params.bank) as f32;
        let speed = if params.sx.len_to_bpm {
            // the region plays in the chosen division at the host tempo, whatever the key
            scan_step(params, freq, len as f64, sample_rate) as f32
        } else {
            sample_speed(params, freq, base_freq, sample_lib, sample_rate)
                * params.scan.abs()
                * params.sx.scan_mult()
                * tempo_factor(params)
        };
        let rate = speed * fm_mult(params, w1, w2, xm, 2.0).abs();
        let pd = pd_offset(params, w1, w2, xm) as f64 * 64.0 / len as f64;
        let legacy = params.smp_loop == SampleLoop::Scan && !params.smp_reverse && params.scan >= 0.0;
        let xfade = if legacy { None } else { self.xfade_of(params) };
        let uni = self.unison(params);
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        let mut norm = 0.0_f32;
        for v in 0..uni.n {
            let uv = self.uni_v[v];
            let vrate = rate * uv.detune * uv.stack;
            let w1v = spread_amt(w1, uv.u, params.uni_warp1);
            let w2v = spread_amt(w2, uv.u, params.uni_warp2);
            let (pos, lo, hi) = if legacy {
                // Loop start controlled by wt_pos
                let loop_start = (wt_pos * SCAN_LOOP_START_SPAN) as f64;
                let loop_len = (1.0 - loop_start).max(0.15);
                let mut sp = self.sample_pos[v] + vrate as f64;
                if sp >= 1.0 || sp < loop_start {
                    sp = loop_start + (sp - loop_start).rem_euclid(loop_len);
                }
                self.sample_pos[v] = sp;
                if v == 0 {
                    self.playhead = sp as f32;
                }
                (Some(sp), loop_start, loop_start + loop_len)
            } else {
                let (lo, hi) = loop_bounds(params);
                let pos = self.advance_region(v, params, vrate as f64);
                if v == 0 {
                    self.playhead = pos.map_or(-1.0, |p| p as f32);
                }
                (pos, lo, hi)
            };
            let ratio = vrate * len;
            let looped = self.fade_armed(v);
            let read = |pos: f64| {
                if legacy {
                    sample_lib.read_bl(params.bank, pos, ratio, true)
                } else {
                    let raw = |p: f64| sample_lib.read_bl(params.bank, p, ratio, false);
                    match &xfade {
                        Some(x) => x.read(pos, looped, raw),
                        None => raw(pos),
                    }
                }
            };
            let mut s = match pos {
                Some(pos) => {
                    let mut rp = warp_pos(pos, lo, hi, params.warp1_mode, w1v, xm[0], &params.remap);
                    rp = warp_pos(rp, lo, hi, params.warp2_mode, w2v, xm[1], &params.remap);
                    let dry = read(rp + pd);
                    let s = if params.warp1_mode == WarpMode::OddEven || params.warp2_mode == WarpMode::OddEven {
                        let opp = read(opposite_pos(rp, lo, hi) + pd);
                        apply_odd_even_slots(dry, opp, params.warp1_mode, w1v, params.warp2_mode, w2v)
                    } else {
                        dry
                    };
                    if legacy {
                        s
                    } else {
                        s * self.edge_fade(params, v, pos, vrate as f64, sample_rate)
                    }
                }
                None => 0.0,
            };
            let vf = freq * uv.detune * uv.stack;
            let f = &mut self.warp_filt[v];
            s = apply_amp_warp(s, params.warp1_mode, w1v, xm[0], &mut f[0], vf, sample_rate);
            s = apply_amp_warp(s, params.warp2_mode, w2v, xm[1], &mut f[1], vf, sample_rate);
            sum_l += s * uv.gain_l;
            sum_r += s * uv.gain_r;
            norm += uv.power;
        }
        let inv = 1.0 / norm.sqrt().max(1.0);
        (
            sum_l * inv * std::f32::consts::SQRT_2,
            sum_r * inv * std::f32::consts::SQRT_2,
        )
    }

    /// Picks the note's zones (key moved by TIMBRE, velocity) and places each unison voice in them.
    /// Zones whose sample has not fully arrived are left out: the note is silent there, never garbage.
    fn ms_start(&mut self, params: &OscParams, inst: &Instrument, gen: u32, rng: &mut Rng) {
        let ms = &params.ms;
        let key = if params.smp_keytrack { self.ms.key } else { 60 };
        let mut picked = [0u16; MAX_LAYERS];
        let found = inst.pick_note(
            multisample::lookup_key(key, ms.timbre),
            multisample::midi_vel(self.ms.vel),
            rng.next_f32(),
            &mut picked,
        );
        let n_uni = params.unison.clamp(1, MAX_UNISON);
        self.ms.n = 0;
        self.ms.gen = gen;
        self.ms.released = false;
        self.ms.fade = 1.0;
        self.ms.vel_gain = ms.vel_gain(self.ms.vel);
        self.ms.last_zone = if found > 0 { picked[0] as i32 } else { -1 };
        for &zi in &picked[..found] {
            let z = &inst.zones[zi as usize];
            let smp = &inst.samples[z.sample as usize];
            let (start, end) = ms_region(z, smp.frames);
            if !smp.ready() || end <= start + 1 {
                continue;
            }
            let layer = &mut self.ms.layers[self.ms.n];
            layer.zone = zi;
            layer.env = ms.envelope(&z.eg, params.host_bpm);
            layer.vel_gain = ms.zone_vel_gain(z, self.ms.vel);
            layer.eg.start();
            for v in 0..MAX_UNISON {
                let r = if v < n_uni && ms.rand > 0.0 {
                    rng.next_f32() * ms.rand
                } else {
                    0.0
                };
                layer.pos[v] = start as f64 + r as f64 * (end - start - 1) as f64;
                layer.done[v] = v >= n_uni;
            }
            self.ms.n += 1;
        }
    }

    /// Multisample mode with a loaded instrument: every zone the note picked, each unison voice reading
    /// it at the zone's pitch (root key, transpose, tune) with the band-limited read of Sample mode,
    /// looping per the zone's loop mode, shaped by the zone's envelope (or the override knobs).
    #[allow(clippy::too_many_arguments)]
    fn process_multisample(
        &mut self,
        params: &OscParams,
        freq: f32,
        base_freq: f32,
        w1: f32,
        w2: f32,
        xm: [f32; 2],
        inst: &Instrument,
        gen: u32,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        if self.ms.fresh {
            self.ms.fresh = false;
            self.ms_start(params, inst, gen, rng);
        }
        if self.ms.gen != gen {
            // The instrument was replaced under the note: fade what it last played out over 2 ms
            self.ms.n = 0;
            self.ms.fade = (self.ms.fade - 1.0 / (0.002 * sample_rate).max(1.0)).max(0.0);
            self.playhead = -1.0;
            return (self.ms.last_out.0 * self.ms.fade, self.ms.last_out.1 * self.ms.fade);
        }
        if !self.ms.held && !self.ms.released {
            self.ms.released = true;
            for l in &mut self.ms.layers[..self.ms.n] {
                if inst.zones[l.zone as usize].loop_mode != LoopMode::OneShot {
                    l.eg.release();
                }
            }
        }
        let n = self.ms.n;
        let dt = 1.0 / sample_rate.max(1.0);
        let pitch_hz = if params.smp_keytrack {
            freq
        } else {
            midi_to_hz(60.0) * freq / base_freq.max(1.0)
        };
        let fm = fm_mult(params, w1, w2, xm, 2.0).abs();
        // Per layer: envelope times gain, zone pan, read step and bounds
        let mut amp = [(0.0_f32, 0.0_f32); MAX_LAYERS];
        let mut step = [0.0_f64; MAX_LAYERS];
        for (li, l) in self.ms.layers[..n].iter_mut().enumerate() {
            let z = &inst.zones[l.zone as usize];
            let smp = &inst.samples[z.sample as usize];
            let g = l.eg.next(&l.env, dt) * z.gain * l.vel_gain;
            if l.eg.done() {
                l.done = [true; MAX_UNISON];
            }
            amp[li] = if smp.channels > 1 {
                (g * (1.0 - z.pan).min(1.0), g * (1.0 + z.pan).min(1.0))
            } else {
                let a = (z.pan + 1.0) * PI * 0.25;
                (
                    g * a.cos() * std::f32::consts::SQRT_2,
                    g * a.sin() * std::f32::consts::SQRT_2,
                )
            };
            step[li] = (pitch_hz / midi_to_hz(z.root_pitch()) * smp.rate * dt * fm) as f64;
        }
        let uni = self.unison(params);
        let (mut sum_l, mut sum_r, mut norm) = (0.0_f32, 0.0_f32, 0.0_f32);
        let mut sounding = false;
        let released = self.ms.released;
        for v in 0..uni.n {
            let uv = self.uni_v[v];
            norm += uv.power;
            let w1v = spread_amt(w1, uv.u, params.uni_warp1);
            let w2v = spread_amt(w2, uv.u, params.uni_warp2);
            let vstep = (uv.detune * uv.stack) as f64;
            let (mut l, mut r) = (0.0_f32, 0.0_f32);
            for li in 0..n {
                let layer = &mut self.ms.layers[li];
                if layer.done[v] {
                    continue;
                }
                sounding = true;
                let z = &inst.zones[layer.zone as usize];
                let smp = &inst.samples[z.sample as usize];
                let (start, end) = ms_region(z, smp.frames);
                let looping = ms_loop(z, start, end).filter(|_| match z.loop_mode {
                    LoopMode::Continuous => true,
                    LoopMode::Sustain => !released,
                    _ => false,
                });
                let (lo, hi) = looping.map_or((start as f64, end as f64), |(a, b)| (a as f64, b as f64));
                let pos = layer.pos[v];
                let mut rp = warp_pos(pos, lo, hi, params.warp1_mode, w1v, xm[0], &params.remap);
                rp = warp_pos(rp, lo, hi, params.warp2_mode, w2v, xm[1], &params.remap);
                let rp = rp.clamp(start as f64, (end - 1) as f64);
                let last = (end - 1) as i64;
                // Past the zone's end a loop reaching it continues from its start; otherwise the frames read on
                let wrap = looping
                    .filter(|&(_, le)| le >= end)
                    .map(|(ls, le)| (ls as i64, (le - ls) as i64));
                let (sl, sr) = smp.read(rp, (step[li] * vstep) as f32, |i| match wrap {
                    Some((ls, n)) if i > last => (ls + (i - last - 1) % n) as usize,
                    _ => i.clamp(0, last) as usize,
                });
                l += sl * amp[li].0;
                r += sr * amp[li].1;
                if v == 0 && li == 0 {
                    self.playhead = (pos / smp.frames.max(1) as f64) as f32;
                }
                let mut next = pos + step[li] * vstep;
                match looping {
                    Some((ls, le)) if next >= le as f64 => {
                        next = ls as f64 + (next - le as f64).rem_euclid((le - ls) as f64);
                    }
                    Some(_) => {}
                    None if next >= end as f64 => layer.done[v] = true,
                    None => {}
                }
                layer.pos[v] = next;
            }
            let vf = freq * uv.detune * uv.stack;
            let fl = &mut self.warp_filt[v];
            l = apply_amp_warp(l, params.warp1_mode, w1v, xm[0], &mut fl[0], vf, sample_rate);
            l = apply_amp_warp(l, params.warp2_mode, w2v, xm[1], &mut fl[1], vf, sample_rate);
            let fr = &mut self.ms_filt_r[v];
            r = apply_amp_warp(r, params.warp1_mode, w1v, xm[0], &mut fr[0], vf, sample_rate);
            r = apply_amp_warp(r, params.warp2_mode, w2v, xm[1], &mut fr[1], vf, sample_rate);
            sum_l += l * uv.gain_l;
            sum_r += r * uv.gain_r;
        }
        if !sounding {
            self.playhead = -1.0;
        }
        let inv = 1.0 / norm.sqrt().max(1.0) * std::f32::consts::SQRT_2;
        let out = (sum_l * inv, sum_r * inv);
        self.ms.last_out = out;
        out
    }

    /// Whether voice `v` now plays on to the region's end instead of looping (One-Shot, or a loop left on
    /// release).
    #[inline(always)]
    fn plays_out(&self, params: &OscParams) -> bool {
        params.smp_loop == SampleLoop::OneShot || (params.sx.exit_on_release && !self.ms.held)
    }

    /// Moves unison voice `v` through the playback region; returns the position read before the move.
    fn advance_region(&mut self, v: usize, params: &OscParams, step: f64) -> Option<f64> {
        if self.region_done[v] {
            return None;
        }
        let (start, end) = sample_region(params);
        let (ls, le, crossed) = loop_geom(params);
        let len = le - ls;
        let out = self.region_pos[v];
        let mut pos = out + step * self.region_dir[v];
        if self.plays_out(params) {
            if pos >= end || pos < start {
                self.region_done[v] = true;
            }
            self.region_pos[v] = pos;
            return Some(out);
        }
        let mut wrapped = false;
        match loop_kind(params, crossed) {
            SampleLoop::Reverse => {
                // Runs up to the loop end once, then the loop plays backwards.
                if self.region_dir[v] >= 0.0 {
                    if pos >= le {
                        self.region_dir[v] = -1.0;
                        pos = le - (pos - le).rem_euclid(len);
                    }
                } else if pos < ls {
                    pos = le - (ls - pos).rem_euclid(len);
                    wrapped = true;
                }
            }
            SampleLoop::PingPong => {
                if self.region_dir[v] >= 0.0 {
                    if pos >= le {
                        self.region_dir[v] = -1.0;
                        pos = le - (pos - le).rem_euclid(len);
                    }
                } else if pos < ls {
                    self.region_dir[v] = 1.0;
                    pos = ls + (ls - pos).rem_euclid(len);
                }
            }
            _ => {
                if self.region_dir[v] >= 0.0 {
                    if pos >= le {
                        pos = ls + (pos - le).rem_euclid(len);
                        wrapped = true;
                    }
                } else if pos < ls {
                    pos = le - (ls - pos).rem_euclid(len);
                    wrapped = true;
                }
            }
        }
        self.looped[v] |= wrapped;
        self.region_pos[v] = pos;
        Some(out)
    }

    /// Whether the after-end crossfade form blends for voice `v`: once it has wrapped, and always while it
    /// moves backwards (it leaves the loop start for the loop end, even on its first pass).
    #[inline(always)]
    fn fade_armed(&self, v: usize) -> bool {
        self.looped[v] || self.region_dir[v] < 0.0
    }

    /// The loop crossfade in force for the voices of `params` (none for One-Shot, ping-pong or a loop left
    /// on release).
    fn xfade_of(&self, params: &OscParams) -> Option<Xfade> {
        if self.plays_out(params) || matches!(params.smp_loop, SampleLoop::Scan | SampleLoop::PingPong) {
            return None;
        }
        let (ls, le, _) = loop_geom(params);
        let amount = if params.smp_loop == SampleLoop::Tailed {
            params.sx.xfade.max(0.5)
        } else {
            params.sx.xfade
        };
        Xfade::new(ls, le, amount, 1.0 - le)
    }

    /// Edge fade of voice `v` reading at `pos` moving `step` per sample: in from the note start, out
    /// before the point where a playing-out voice stops.
    #[inline(always)]
    fn edge_fade(&self, params: &OscParams, v: usize, pos: f64, step: f64, sample_rate: f32) -> f32 {
        let fade = (params.sx.edge_fade_ms * 0.001 * sample_rate) as f64;
        if fade <= 0.0 {
            return 1.0;
        }
        let mut g = edge_gain(self.age as f64 - 1.0, fade);
        if self.plays_out(params) && step > 0.0 {
            let (start, end) = sample_region(params);
            let left = if self.region_dir[v] >= 0.0 {
                end - pos
            } else {
                pos - start
            };
            g *= edge_gain(left / step - 1.0, fade);
        }
        g
    }

    /// Normalised source positions of the sounding grains (for the display).
    pub fn grain_positions(&self) -> impl Iterator<Item = f32> + '_ {
        self.grains.iter().filter(|g| g.active).map(|g| g.pos as f32)
    }

    /// Spawn period and base grain length in samples, from the DENSITY and LENGTH modes.
    fn grain_timing(params: &OscParams, sample_rate: f32) -> (f32, f32) {
        let x = &params.sx;
        let bpm = params.host_bpm;
        let free_len = params.gran_len_ms * 0.001 * sample_rate;
        let mut period = match x.density_mode {
            sample_play::DENSITY_SYNC => sample_play::div_seconds(x.density_div, bpm) * sample_rate,
            _ => sample_rate / params.gran_density.clamp(0.5, 500.0),
        };
        let len = match x.length_mode {
            sample_play::LENGTH_SYNC => sample_play::div_seconds(x.length_div, bpm) * sample_rate,
            // a percentage of the period has no meaning when the period follows the length
            sample_play::LENGTH_PERCENT if x.density_mode != sample_play::DENSITY_GRAINS => x.length_pct * period,
            _ => free_len,
        }
        .max(32.0);
        if x.density_mode == sample_play::DENSITY_GRAINS {
            period = len / x.density_grains.max(1.0);
        }
        (period.max(sample_rate / 1000.0), len)
    }

    /// Starts one grain of unison voice `v` at playhead `ph`, `age` samples old.
    #[allow(clippy::too_many_arguments)]
    fn spawn_grain(
        &mut self,
        params: &OscParams,
        uv: &UniVoice,
        ph: f64,
        speed: f64,
        len_base: f32,
        age: f32,
        rng: &mut Rng,
    ) {
        let x = &params.sx;
        if self.grains.iter().filter(|g| g.active).count() >= x.max_grains as usize {
            return;
        }
        let Some(slot) = self.grains.iter_mut().find(|g| !g.active) else {
            return;
        };
        let (start, end) = sample_region(params);
        let r = params.gran_rand;
        let mut pos = (ph + rng.next_bipolar() as f64 * r[0] as f64 * 0.5 * (end - start)).clamp(start, end);
        let mut dir = if rng.next_f32() < r[1] { -1.0 } else { 1.0 };
        if x.reverse_grains {
            dir = -dir;
        }
        let pitch = semitones_to_ratio(rng.next_bipolar() * r[2] * 12.0);
        let len = (len_base * (1.0 + rng.next_bipolar() * r[3] * 0.9)).max(32.0);
        let pan = (uv.u * params.spread + rng.next_bipolar() * r[4]).clamp(-1.0, 1.0);
        let gain = (uv.power.sqrt()) * (1.0 - rng.next_f32() * r[5]);
        // draws only for the knobs that are up, so the other grains keep their random sequence
        let amount = if x.win_amount_rand > 0.0 {
            x.win_amount * (1.0 - rng.next_f32() * x.win_amount_rand)
        } else {
            x.win_amount
        };
        let skew = if x.win_skew_rand > 0.0 {
            (x.win_skew + rng.next_bipolar() * x.win_skew_rand).clamp(-1.0, 1.0)
        } else {
            x.win_skew
        };
        let rate = speed * (uv.detune * uv.stack * pitch) as f64 * dir;
        if rate < 0.0 {
            // a backward grain plays the span a forward one would from its far end, so one spawned
            // at the region start does not leave the region on its first sample
            pos = (pos - rate * len as f64).min(end);
        }
        if age > 0.0 {
            pos += rate * age as f64;
        }
        if x.loop_grains {
            let (ls, le) = loop_bounds(params);
            pos = ls + (pos - ls).rem_euclid(le - ls);
        }
        *slot = Grain {
            active: true,
            pos,
            age: age.min(len - 1.0),
            len_samples: len,
            rate,
            gain_l: gain * (0.5 * (1.0 - pan)).sqrt(),
            gain_r: gain * (0.5 * (1.0 + pan)).sqrt(),
            u: uv.u,
            amount,
            skew,
        };
    }

    #[allow(clippy::too_many_arguments)]
    fn process_granular(
        &mut self,
        params: &OscParams,
        freq: f32,
        base_freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        xm: [f32; 2],
        sample_lib: &SampleLibrary,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        let (start, end) = sample_region(params);
        let buf_len = sample_lib.len_of(params.bank) as f64;
        let x = params.sx;
        // Loop mode 0 is Manual: the position knob sets the playhead.
        let playhead = if params.smp_loop == SampleLoop::Scan {
            Some(start + wt_pos as f64 * (end - start))
        } else {
            self.advance_region(0, params, scan_step(params, freq, buf_len, sample_rate))
        };
        self.playhead = playhead.map_or(-1.0, |p| p as f32);
        let (period, len_base) = Self::grain_timing(params, sample_rate);
        let uni = self.unison(params);
        // Grain pitch follows the note; the tempo lock moves the playhead only
        let speed = sample_speed(params, freq, base_freq, sample_lib, sample_rate) as f64;

        if let Some(ph) = playhead {
            if x.jump_start && self.age == 1 {
                // the grains one grain length of spawning would hold, already under way
                let mut age = period;
                while age < len_base {
                    for v in 0..uni.n {
                        let uv = self.uni_v[v];
                        self.spawn_grain(params, &uv, ph, speed, len_base, age, rng);
                    }
                    age += period;
                }
            }
        }
        self.grain_timer -= 1.0;
        if self.grain_timer <= 0.0 {
            self.grain_timer += period;
            if self.grain_timer <= 0.0 {
                self.grain_timer = period;
            }
            if playhead.is_some() {
                for v in 0..uni.n {
                    let rand = if x.spawn == sample_play::SPAWN_RANDOM {
                        rng.next_f32().min(0.999)
                    } else {
                        0.0
                    };
                    let off = sample_play::spawn_offset(x.spawn, v, uni.n, rand);
                    self.grain_pending[v] = off * period;
                }
            }
        }
        if let Some(ph) = playhead {
            for v in 0..uni.n {
                if self.grain_pending[v] < 0.0 {
                    continue;
                }
                if self.grain_pending[v] < 1.0 {
                    self.grain_pending[v] = -1.0;
                    let uv = self.uni_v[v];
                    self.spawn_grain(params, &uv, ph, speed, len_base, 0.0, rng);
                } else {
                    self.grain_pending[v] -= 1.0;
                }
            }
        }

        let fm = fm_mult(params, w1, w2, xm, 2.0).abs() as f64;
        let pd = pd_offset(params, w1, w2, xm) as f64 * 64.0 / buf_len;
        let odd_even = params.warp1_mode == WarpMode::OddEven || params.warp2_mode == WarpMode::OddEven;
        let looping = x.loop_grains.then(|| loop_bounds(params));
        let xfade = looping.and_then(|(ls, le)| Xfade::new(ls, le, x.xfade, 1.0 - le));
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        for g in &mut self.grains {
            if !g.active {
                continue;
            }
            let u = g.age / g.len_samples;
            if u >= 1.0 {
                g.active = false;
                continue;
            }
            let w1v = spread_amt(w1, g.u, params.uni_warp1);
            let w2v = spread_amt(w2, g.u, params.uni_warp2);
            let (lo, hi) = looping.unwrap_or((start, end));
            let mut rp = warp_pos(g.pos, lo, hi, params.warp1_mode, w1v, xm[0], &params.remap);
            rp = warp_pos(rp, lo, hi, params.warp2_mode, w2v, xm[1], &params.remap);
            let ratio = (g.rate * fm * buf_len) as f32;
            let raw = |p: f64| sample_lib.read_bl(params.bank, p, ratio, false);
            let read = |p: f64| match &xfade {
                Some(xf) => xf.read(p, true, raw),
                None => raw(p),
            };
            let mut s = read(rp + pd);
            if odd_even {
                let opp = read(opposite_pos(rp, lo, hi) + pd);
                s = apply_odd_even_slots(s, opp, params.warp1_mode, w1v, params.warp2_mode, w2v);
            }
            let s = s * sample_play::shape_window(|w| sample_lib.window(params.gran_window, w), u, g.amount, g.skew);
            g.pos += g.rate * fm;
            g.age += 1.0;
            match looping {
                Some((ls, le)) => {
                    if g.pos >= le || g.pos < ls {
                        g.pos = ls + (g.pos - ls).rem_euclid(le - ls);
                    }
                }
                None => {
                    if g.pos < start || g.pos > end {
                        g.active = false;
                    }
                }
            }
            sum_l += s * g.gain_l;
            sum_r += s * g.gain_r;
        }
        let overlap = (len_base / period * uni.n as f32).max(1.0);
        let norm = 1.4 / overlap.sqrt();
        let (mut l, mut r) = (sum_l * norm, sum_r * norm);
        let [fl, fr] = &mut self.warp_filt[0];
        l = apply_amp_warp(l, params.warp1_mode, w1, xm[0], fl, freq, sample_rate);
        r = apply_amp_warp(r, params.warp1_mode, w1, xm[0], fr, freq, sample_rate);
        let [fl2, fr2] = &mut self.warp_filt[1];
        l = apply_amp_warp(l, params.warp2_mode, w2, xm[1], fl2, freq, sample_rate);
        r = apply_amp_warp(r, params.warp2_mode, w2, xm[1], fr2, freq, sample_rate);
        (l, r)
    }

    #[allow(clippy::too_many_arguments)]
    fn process_spectral(
        &mut self,
        params: &OscParams,
        freq: f32,
        wt_pos: f32,
        w1: f32,
        w2: f32,
        xm: [f32; 2],
        sample_lib: &SampleLibrary,
        sample_rate: f32,
    ) -> (f32, f32) {
        let (start, end) = sample_region(params);
        let buf_len = sample_lib.len_of(params.bank) as f64;
        let manual = params.smp_loop == SampleLoop::Scan;
        let step = scan_step(params, freq, buf_len, sample_rate);
        let xfade = if manual { None } else { self.xfade_of(params) };
        let uni = self.unison(params);
        let fm = fm_mult(params, w1, w2, xm, 3.5).abs();
        let fc = 20.0 * 1000.0_f32.powf(params.spec_cut.clamp(0.0, 1.0));
        let mix = params.spec_mix.clamp(0.0, 1.0);
        let (odd_w, even_w) = odd_even_weights(params.warp1_mode, w1, params.warp2_mode, w2);

        let shared = params.uni_span <= 0.0 && params.uni_start <= 0.0 && (!manual || params.uni_wt <= 0.0);
        let mut uvs = [None; MAX_UNISON];
        let mut freqs = [0.0_f32; MAX_UNISON];
        let mut max_freq = 0.0_f32;
        let mut norm = 0.0_f32;
        for v in 0..uni.n {
            let uv = self.uni_v[v];
            norm += uv.power;
            let pos = if manual {
                let off = (self.region_pos[v] - if self.region_dir[v] < 0.0 { end } else { start }).abs();
                Some(start + (spread_amt(wt_pos, uv.u, params.uni_wt) as f64 * (end - start) + off).min(end - start))
            } else {
                self.advance_region(v, params, step)
            };
            if v == 0 {
                self.playhead = pos.map_or(-1.0, |p| p as f32);
            }
            let Some(pos) = pos else {
                continue;
            };
            let mut voice_freq = freq * uv.detune * fm;
            if params.stack != 0 {
                voice_freq = (voice_freq * uv.stack).min(sample_rate * 0.45);
            }
            freqs[v] = voice_freq;
            max_freq = max_freq.max(voice_freq);
            uvs[v] = Some((uv, pos));
        }

        let tick = self.spec_tick % SPEC_REFRESH;
        self.spec_tick = self.spec_tick.wrapping_add(1);
        if tick == 0 {
            let tables = if shared { 1 } else { uni.n };
            for v in 0..tables {
                let Some((_, pos)) = uvs[v] else {
                    continue;
                };
                let table_freq = if shared { max_freq } else { freqs[v] };
                let mut amps = [0.0_f32; SPEC_H];
                sample_lib.spec_frame(params.bank, pos, &mut amps);
                // the loop crossfade blends the analysis frames: harmonic magnitudes across the wrap
                if let Some((g, at, go)) = xfade.and_then(|xf| xf.blend(pos, self.fade_armed(v))) {
                    let mut other = [0.0_f32; SPEC_H];
                    sample_lib.spec_frame(params.bank, at, &mut other);
                    for (a, o) in amps.iter_mut().zip(&other) {
                        *a = *a * g + o * go;
                    }
                }
                let partials = ((sample_rate * 0.45 / table_freq.max(1.0)) as usize).clamp(1, SPEC_H);
                for (h, a) in amps.iter_mut().enumerate() {
                    if h >= partials {
                        *a = 0.0;
                        continue;
                    }
                    let hz = (h + 1) as f32 * table_freq;
                    let m = spectral::filter_mask(params.spec_filter, hz, fc);
                    let parity = if h % 2 == 0 { odd_w } else { even_w };
                    *a *= (1.0 - mix + mix * m) * parity * params.sx.spec_band(hz);
                }
                let tab = &mut self.spec_tab[v];
                tab[0] = tab[1];
                spectral::build_table(&amps, &mut tab[1]);
                if self.spec_fresh {
                    tab[0] = tab[1];
                }
            }
            self.spec_fresh = false;
        }
        let xf = tick as f32 / SPEC_REFRESH as f32;

        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        for v in 0..uni.n {
            let Some((uv, _)) = uvs[v] else {
                continue;
            };
            let raw_p = self.phases[v];
            self.phases[v] = (raw_p + freqs[v] / sample_rate).rem_euclid(1.0);
            let w1v = spread_amt(w1, uv.u, params.uni_warp1);
            let w2v = spread_amt(w2, uv.u, params.uni_warp2);
            let p1 = phase_warp(raw_p, params.warp1_mode, w1v, xm[0], &params.remap);
            let p2 = phase_warp(p1, params.warp2_mode, w2v, xm[1], &params.remap);
            let tab = &self.spec_tab[if shared { 0 } else { v }];
            let x = p2.clamp(0.0, 1.0) * spectral::SPEC_TAB as f32;
            let i = (x as usize).min(spectral::SPEC_TAB - 1);
            let f = x - i as f32;
            let a = tab[0][i] + (tab[0][i + 1] - tab[0][i]) * f;
            let b = tab[1][i] + (tab[1][i + 1] - tab[1][i]) * f;
            let mut s = (a + (b - a) * xf)
                * slot_gain(raw_p, params.warp1_mode, w1v, params.sync_var)
                * slot_gain(p1, params.warp2_mode, w2v, params.sync_var);
            let filt = &mut self.warp_filt[v];
            s = apply_amp_warp(s, params.warp1_mode, w1v, xm[0], &mut filt[0], freqs[v], sample_rate);
            s = apply_amp_warp(s, params.warp2_mode, w2v, xm[1], &mut filt[1], freqs[v], sample_rate);
            sum_l += s * uv.gain_l;
            sum_r += s * uv.gain_r;
        }
        let inv = 1.0 / norm.sqrt().max(1.0);
        (sum_l * inv * 1.414, sum_r * inv * 1.414)
    }
}

impl Default for OscState {
    fn default() -> Self {
        Self::new()
    }
}

/// One cycle of a wavetable oscillator at its WT POS through both warps, the partner oscillator at
/// rest, at `out.len()` evenly spaced phases: what the 2D display draws.
pub fn cycle_preview(params: &OscParams, wt_lib: &WavetableLibrary, out: &mut [f32]) {
    let n = out.len().max(1);
    let (m1, m2) = (params.warp1_mode, params.warp2_mode);
    let (a1, a2) = (params.warp1_amt, params.warp2_amt);
    let ws = WarpSet {
        remap: &params.remap,
        m1,
        a1,
        m2,
        a2,
        xm: [0.0; 2],
        var: params.sync_var,
        odd_even: m1 == WarpMode::OddEven || m2 == WarpMode::OddEven,
    };
    let bank = wt_lib.view(params.bank);
    let inc = 1.0 / n as f32;
    let rate = read_rate(m1, a1, &params.remap) * read_rate(m2, a2, &params.remap);
    let smooth = if params.wt_smooth { 1.0 } else { 0.0 };
    let cur = bank.cursor_smooth(params.wt_pos, inc * rate, smooth);
    // Until the audio thread has built the bank's levels (no block has run yet), its full-bandwidth frames
    let table = if bank.is_empty() {
        preview_table(wt_lib, params.bank, params.wt_pos, params.wt_smooth)
    } else {
        Vec::new()
    };
    let read = |p: f32| {
        if table.is_empty() {
            ws.read(&bank, &cur, p)
        } else {
            ws.read_with(p, |q| table_read(&table, q))
        }
    };
    let mut filt = [[0.0_f32; 2]; 2];
    // The warp filters run one cycle ahead so the shown one is settled
    for pass in 0..2 {
        for (i, slot) in out.iter_mut().enumerate() {
            let mut s = read(i as f32 * inc);
            s = apply_amp_warp(s, m1, a1, 0.0, &mut filt[0], 1.0, n as f32);
            s = apply_amp_warp(s, m2, a2, 0.0, &mut filt[1], 1.0, n as f32);
            if pass == 1 {
                *slot = s;
            }
        }
    }
}

/// Frame position `wt_pos` of bank `bank` at `WT_SIZE` phases, full bandwidth: neighbouring frames crossfade,
/// except in a table kept at its own frame count without WT POS smoothing, which shows the nearest frame.
fn preview_table(wt_lib: &WavetableLibrary, bank: usize, wt_pos: f32, smooth: bool) -> Vec<f32> {
    let frames = wt_lib.frames(bank).max(1);
    let fp = wt_pos.clamp(0.0, 1.0) * (frames - 1) as f32;
    let f = (fp as usize).min(frames - 1);
    let mut t = fp - f as f32;
    if frames != WT_FRAMES && !smooth {
        t = if t >= 0.5 { 1.0 } else { 0.0 };
    }
    let mut a = vec![0.0_f32; WT_SIZE];
    wt_lib.preview_frame(bank, f, &mut a);
    if t > 0.0 {
        let mut b = vec![0.0_f32; WT_SIZE];
        wt_lib.preview_frame(bank, (f + 1).min(frames - 1), &mut b);
        for (x, y) in a.iter_mut().zip(&b) {
            *x += (y - *x) * t;
        }
    }
    a
}

/// `table` (one cycle) at phase `p`, linearly interpolated.
fn table_read(table: &[f32], p: f32) -> f32 {
    let n = table.len();
    let x = (p - p.floor()) * n as f32;
    let i = (x as usize).min(n - 1);
    let t = x - i as f32;
    table[i] + (table[(i + 1) % n] - table[i]) * t
}

#[inline(always)]
fn warp_bend(p: f32, shift: f32) -> f32 {
    if p < shift {
        0.5 * (p / shift)
    } else {
        0.5 + 0.5 * ((p - shift) / (1.0 - shift))
    }
}

/// Steepest slope of `warp_bend` at split `shift`.
#[inline(always)]
fn warp_bend_rate(shift: f32) -> f32 {
    0.5 / shift.min(1.0 - shift)
}

/// One half-cycle `h` in [0, 1] bent by `k`: above 1 the start is held back and the end rushed,
/// below 1 the reverse. The steepest slope is `max(k, 1 / k)`.
#[inline(always)]
fn bend_half(h: f32, k: f32) -> f32 {
    if k >= 1.0 {
        h / (k - (k - 1.0) * h)
    } else {
        let k = 1.0 / k;
        k * h / (1.0 + (k - 1.0) * h)
    }
}

/// Both halves of the cycle bent toward the middle (`k > 1`) or the edges (`k < 1`), mirror
/// symmetric about half a cycle.
#[inline(always)]
fn warp_bend_halves(p: f32, k: f32) -> f32 {
    if p < 0.5 {
        0.5 * bend_half(2.0 * p, k)
    } else {
        1.0 - 0.5 * bend_half(2.0 - 2.0 * p, k)
    }
}

/// Bend factor of the Bend modes (1 is dry).
#[inline(always)]
fn bend_k(mode: WarpMode, amt: f32) -> f32 {
    match mode {
        WarpMode::BendPlus => 1.0 + amt * 4.0,
        WarpMode::BendMinus => 1.0 / (1.0 + amt * 4.0),
        WarpMode::BendPlusMinus => 2.0_f32.powf((amt * 2.0 - 1.0) * 2.2),
        _ => 1.0,
    }
}

/// Steps per cycle of Quantize.
#[inline(always)]
fn quant_steps(amt: f32) -> f32 {
    (32.0 - amt * 28.0).clamp(3.0, 32.0)
}

/// Share of the cycle PWM squeezes the whole wave into.
#[inline(always)]
fn pwm_width(amt: f32) -> f32 {
    1.0 - 0.88 * amt
}

/// Split of the Asym law each half of Mirror runs through.
#[inline(always)]
fn mirror_shift(amt: f32) -> f32 {
    0.5 + (amt * 2.0 - 1.0) * 0.42
}

/// Sync softness window at the sync slot's phase `p`: raised-cosine fades into and out of each reset,
/// each `var / 2` of the cycle long.
#[inline(always)]
fn sync_window(p: f32, var: f32) -> f32 {
    let t = 0.5 * var;
    let d = p.min(1.0 - p);
    if d >= t {
        1.0
    } else {
        0.5 - 0.5 * (PI * d / t).cos()
    }
}

/// Gain a slot puts on the read at its input phase `p`: Flip inverts the cycle before the knob's
/// point, soft Sync fades each slave cycle in and out.
#[inline(always)]
fn slot_gain(p: f32, mode: WarpMode, amt: f32, var: f32) -> f32 {
    match mode {
        WarpMode::Flip if amt > 1e-5 && p < amt => -1.0,
        WarpMode::Sync if amt > 1e-5 && var > 0.0 => sync_window(p, var),
        _ => 1.0,
    }
}

/// How many times faster than the oscillator phase a phase warp reads the table at its steepest.
#[inline(always)]
fn warp_read_rate(mode: WarpMode, amt: f32) -> f32 {
    match mode {
        WarpMode::BendPlusMinus => {
            let k = bend_k(mode, amt);
            k.max(1.0 / k)
        }
        WarpMode::AsymPlusMinus => warp_bend_rate(0.5 + (amt * 2.0 - 1.0) * 0.42),
        WarpMode::Mirror => 2.0 * warp_bend_rate(mirror_shift(amt)),
        _ if amt <= 1e-5 => 1.0,
        WarpMode::Sync => 1.0 + amt * 7.0,
        WarpMode::BendPlus | WarpMode::BendMinus => 1.0 + amt * 4.0,
        WarpMode::Pwm => 1.0 / pwm_width(amt),
        WarpMode::AsymPlus => warp_bend_rate(0.5 + amt * 0.42),
        WarpMode::AsymMinus => warp_bend_rate(0.5 - amt * 0.42),
        WarpMode::Remap3 => 1.0 + amt * (0.5 * PI - 1.0),
        _ => 1.0,
    }
}

/// `apply_phase_warp`, with the drawn remaps read through `remap`.
#[inline(always)]
fn phase_warp(p: f32, mode: WarpMode, amt: f32, mod_val: f32, remap: &RemapShape) -> f32 {
    match mode {
        WarpMode::Remap1 | WarpMode::Remap2 | WarpMode::Remap4 => remap.warp(p, mode, amt),
        _ => apply_phase_warp(p, mode, amt, mod_val),
    }
}

/// `warp_read_rate`, with the drawn remaps' steepest slope from `remap`.
#[inline(always)]
fn read_rate(mode: WarpMode, amt: f32, remap: &RemapShape) -> f32 {
    match mode {
        WarpMode::Remap1 | WarpMode::Remap2 | WarpMode::Remap4 => remap.read_rate(amt),
        _ => warp_read_rate(mode, amt),
    }
}

#[inline(always)]
fn apply_phase_warp(p: f32, mode: WarpMode, amt: f32, mod_val: f32) -> f32 {
    match mode {
        // Bipolar warps are neutral at 0.5: the knob sweeps from the minus extreme at 0 to the
        // plus extreme at 1, so they must not take the dry early-out meant for unipolar modes.
        WarpMode::BendPlusMinus => {
            let k = bend_k(mode, amt);
            if k == 1.0 {
                p
            } else {
                warp_bend_halves(p, k)
            }
        }
        WarpMode::AsymPlusMinus => warp_bend(p, 0.5 + (amt * 2.0 - 1.0) * 0.42),
        // The second half plays the first backwards, so Mirror is never dry; the knob bends each half like Asym +/-.
        WarpMode::Mirror => {
            let m = if p < 0.5 { 2.0 * p } else { 2.0 - 2.0 * p };
            warp_bend(m.min(1.0), mirror_shift(amt))
        }
        _ if amt <= 1e-5 => p,
        WarpMode::Sync => (p * (1.0 + amt * 7.0)).fract(),
        WarpMode::BendPlus | WarpMode::BendMinus => warp_bend_halves(p, bend_k(mode, amt)),
        // The wave squeezed toward the start; the rest of the cycle holds a point just short of its end.
        WarpMode::Pwm => {
            let c = pwm_width(amt);
            (p / c).min(1.0 - (0.5 * (1.0 - c)).min(1.0 / 32.0))
        }
        WarpMode::AsymPlus => warp_bend(p, 0.5 + amt * 0.42),
        WarpMode::AsymMinus => warp_bend(p, 0.5 - amt * 0.42),
        WarpMode::Quantize => {
            let steps = quant_steps(amt);
            (p * steps).floor() / steps
        }
        WarpMode::Remap3 => p + (0.5 - 0.5 * (PI * p).cos() - p) * amt,
        WarpMode::PdFromOther => (p + mod_val * amt * 0.75).rem_euclid(1.0),
        _ => p,
    }
}

/// Phase warp of a sample region read as one cycle. Flip and Mirror keep their region laws: Flip
/// plays the start of the region backwards, Mirror folds it back and forth.
#[inline(always)]
fn region_warp(u: f32, mode: WarpMode, amt: f32, mod_val: f32, remap: &RemapShape) -> f32 {
    match mode {
        WarpMode::Flip | WarpMode::Mirror if amt <= 1e-5 => u,
        WarpMode::Flip => {
            if u < amt {
                1.0 - u
            } else {
                u
            }
        }
        WarpMode::Mirror => {
            let s = u * (1.0 + amt * 3.0);
            let frac = s.fract();
            if (s.floor() as i32) & 1 == 1 {
                1.0 - frac
            } else {
                frac
            }
        }
        _ => phase_warp(u, mode, amt, mod_val, remap),
    }
}

/// Maps a source position through the phase-warp law inside `[lo, hi]`.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn warp_pos(pos: f64, lo: f64, hi: f64, mode: WarpMode, amt: f32, mod_val: f32, remap: &RemapShape) -> f64 {
    let len = hi - lo;
    // Outside the loop (the opening before LOOP START) plays as recorded.
    if len <= 0.0 || !mode.needs_cycle() || pos < lo || pos > hi {
        return pos;
    }
    let u = ((pos - lo) / len).clamp(0.0, 1.0) as f32;
    let w = region_warp(u, mode, amt, mod_val, remap);
    // Keep the position bit-exact when the warp is a no-op (the f32 round trip loses precision).
    if w == u {
        pos
    } else {
        lo + w as f64 * len
    }
}

/// Position half a cycle away from `pos` inside `[lo, hi]`, for the Odd/Even warp.
#[inline(always)]
fn opposite_pos(pos: f64, lo: f64, hi: f64) -> f64 {
    let len = hi - lo;
    if len <= 0.0 || pos < lo || pos > hi {
        pos
    } else {
        lo + (pos - lo + 0.5 * len).rem_euclid(len)
    }
}

/// Mix of the odd (`s - opp`) and even (`s + opp`) parts, `opp` being the value half a cycle later.
#[inline(always)]
fn apply_odd_even(s: f32, opp: f32, amt: f32) -> f32 {
    let odd = 0.5 * (s - opp);
    let even = 0.5 * (s + opp);
    if amt < 0.5 {
        odd + even * (amt * 2.0)
    } else {
        even + odd * (2.0 - amt * 2.0)
    }
}

/// Odd/Even for both warp slots, applied in order like the phase warps (`opp` follows along).
#[inline(always)]
fn apply_odd_even_slots(s: f32, opp: f32, m1: WarpMode, a1: f32, m2: WarpMode, a2: f32) -> f32 {
    let (mut cur, mut alt) = (s, opp);
    if m1 == WarpMode::OddEven {
        let next = apply_odd_even(cur, alt, a1);
        alt = apply_odd_even(alt, cur, a1);
        cur = next;
    }
    if m2 == WarpMode::OddEven {
        cur = apply_odd_even(cur, alt, a2);
    }
    cur
}

/// Per-parity harmonic weights for Odd/Even on both warp slots (the spectral form of the mix).
#[inline(always)]
fn odd_even_weights(m1: WarpMode, a1: f32, m2: WarpMode, a2: f32) -> (f32, f32) {
    let (mut odd, mut even) = (1.0_f32, 1.0_f32);
    for (m, a) in [(m1, a1), (m2, a2)] {
        if m == WarpMode::OddEven {
            if a < 0.5 {
                even *= a * 2.0;
            } else {
                odd *= 2.0 - a * 2.0;
            }
        }
    }
    (odd, even)
}

#[inline(always)]
fn warp_svf(x: f32, s: &mut [f32; 2], fc: f32, sample_rate: f32, high: bool) -> f32 {
    let g = (PI * (fc / sample_rate).min(0.49)).tan();
    let k = std::f32::consts::SQRT_2;
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    let a3 = g * a2;
    let v3 = x - s[1];
    let v1 = a1 * s[0] + a2 * v3;
    let v2 = s[1] + a2 * s[0] + a3 * v3;
    s[0] = 2.0 * v1 - s[0];
    s[1] = 2.0 * v2 - s[1];
    // after silence the states would decay into subnormals and stay there, each sample many times slower
    for v in s.iter_mut() {
        if v.abs() < 1e-20 {
            *v = 0.0;
        }
    }
    if high {
        x - k * v1 - v2
    } else {
        v2
    }
}

#[inline(always)]
fn apply_amp_warp(
    s: f32,
    mode: WarpMode,
    amt: f32,
    mod_val: f32,
    filt: &mut [f32; 2],
    freq: f32,
    sample_rate: f32,
) -> f32 {
    if amt <= 1e-5 {
        return s;
    }
    let d = 1.0 + amt * 15.0;
    match mode {
        WarpMode::AmFromOther => s * (1.0 - amt + amt * (0.5 + 0.5 * mod_val)),
        WarpMode::RmFromOther => s * (1.0 - amt) + (s * mod_val) * amt,
        WarpMode::Wavefold => {
            let gain = 1.0 + amt * 5.0;
            (s * gain * std::f32::consts::FRAC_PI_2).sin()
        }
        WarpMode::Lpf => warp_svf(s, filt, freq * (2.0_f32).powf((1.0 - amt) * 9.0), sample_rate, false),
        WarpMode::Hpf => warp_svf(s, filt, freq * (2.0_f32).powf(amt * 8.0 - 2.0), sample_rate, true),
        WarpMode::Tube => (d * s + 0.3 * amt).tanh() - (0.3 * amt).tanh(),
        WarpMode::SoftClip => (d * s).tanh(),
        WarpMode::HardClip => (d * s).clamp(-1.0, 1.0),
        WarpMode::Diode1 => {
            let z = d * s;
            if z >= 0.0 {
                1.0 - (-z).exp()
            } else {
                -0.8 * (1.0 - (0.5 * z).exp())
            }
        }
        WarpMode::Diode2 => (d * s)
            .clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2)
            .sin(),
        WarpMode::LinearFold => {
            let z = (1.0 + amt * 5.0) * s;
            1.0 - 4.0 * (((z + 1.0) * 0.25).rem_euclid(1.0) - 0.5).abs()
        }
        WarpMode::ZeroSquare => {
            let t = amt * 0.8;
            let m = ((s.abs() - t).max(0.0) / (1.0 - t)).powf(1.0 + amt);
            m.copysign(s)
        }
        WarpMode::AsymDist => {
            if s >= 0.0 {
                (d * s).tanh()
            } else {
                s * (1.0 - amt * 0.75)
            }
        }
        WarpMode::Rectify => s + (2.0 * s.abs() - 1.273_24 - s) * amt,
        WarpMode::SineShaper => (std::f32::consts::FRAC_PI_2 * (d * s).tanh()).sin(),
        WarpMode::StompBox => {
            let z = d * s * 1.5 + 0.2 * amt;
            0.5 * z.tanh() + 0.5 * z.clamp(-1.0, 1.0) - 0.2 * amt
        }
        WarpMode::TapeSat => {
            let z = (d * s * 0.5).clamp(-1.5, 1.5);
            z - z * z * z / 6.75
        }
        WarpMode::SoftSat => {
            let z = s * (1.0 + amt * 4.0);
            z / (1.0 + z.abs() * amt)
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

/// cos and sin of the last pan angle, recomputed only when the angle changes.
#[derive(Clone, Copy, Debug)]
struct PanGains {
    angle: u32,
    cs: (f32, f32),
}

impl Default for PanGains {
    fn default() -> Self {
        Self {
            angle: u32::MAX,
            cs: (0.0, 0.0),
        }
    }
}

impl PanGains {
    #[inline(always)]
    fn at(&mut self, a: f32) -> (f32, f32) {
        if a.to_bits() != self.angle {
            self.angle = a.to_bits();
            self.cs = (a.cos(), a.sin());
        }
        self.cs
    }
}

/// tanh(1.1): the softened sub saw's value at each end of its cycle.
const SUB_SAW_EDGE: f32 = 0.800_499;

/// Two-sample polynomial band-limited step residual at phase `p` moving `dt` per sample, for a unit
/// fall of 2 at phase 0 (Valimaki and Huovilainen, PolyBLEP).
#[inline(always)]
fn poly_blep(p: f32, dt: f32) -> f32 {
    if dt <= 0.0 {
        0.0
    } else if p < dt {
        let x = p / dt;
        2.0 * x - x * x - 1.0
    } else if p > 1.0 - dt {
        let x = (p - 1.0) / dt;
        x * x + 2.0 * x + 1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SubState {
    pan: PanGains,
    phase: f32,
    pub key_tap: bool,
    pub key: (f32, f32),
}

impl SubState {
    pub fn note_on(&mut self) {
        // Phase-locked at 0 on note-on just like the reference synth!
        self.phase = 0.0;
    }

    pub fn process_sample(
        &mut self,
        params: &SubParams,
        base_freq: f32,
        pitch_mod_st: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        if !params.enabled || (params.level <= 1e-5 && !self.key_tap) {
            self.key = (0.0, 0.0);
            return (0.0, 0.0);
        }
        let freq = (base_freq * semitones_to_ratio((params.octave * 12) as f32 + pitch_mod_st))
            .clamp(16.0, sample_rate * 0.45);
        let p = self.phase;
        let dt = freq / sample_rate;
        self.phase = (p + dt).rem_euclid(1.0);

        let raw = match params.shape {
            SubShape::Sine => (TAU * p).sin(),
            SubShape::Triangle => 1.0 - 4.0 * (p - 0.5).abs(),
            SubShape::Saw => {
                // Softened bass saw; PolyBLEP at the wrap, where it falls by 2 tanh(1.1)
                let s = 2.0 * p - 1.0;
                (s * 1.1).tanh() - SUB_SAW_EDGE * poly_blep(p, dt)
            }
            SubShape::Square => ((TAU * p).sin() * 4.5).tanh(),
            SubShape::Pulse => (((TAU * p).sin() + 0.45) * 5.0).tanh() - 0.35,
            SubShape::RoundRect => ((TAU * p).sin() * 2.2).tanh(),
        };

        let s = raw * params.level;
        let pan_a = (params.pan.clamp(-1.0, 1.0) * 0.5 + 0.5) * (PI * 0.5);
        let (c, sn) = self.pan.at(pan_a);
        if self.key_tap {
            self.key = (raw * c * 1.414, raw * sn * 1.414);
        }
        (s * c * 1.414, s * sn * 1.414)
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
    /// The loaded noise sample (`NoiseSample`).
    Sample = 4,
    /// -6 dB an octave above 20 Hz.
    Brown = 5,
}

impl NoiseType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Pink,
            2 => Self::Crackle,
            3 => Self::SubClick,
            4 => Self::Sample,
            5 => Self::Brown,
            _ => Self::White,
        }
    }
}

/// The audio the NOISE oscillator plays as its Sample type: one or two channels at their own rate.
#[derive(Clone, Debug, Default)]
pub struct NoiseSample {
    pub left: Vec<f32>,
    /// Empty for a mono sample.
    pub right: Vec<f32>,
    pub rate: f32,
}

impl NoiseSample {
    pub fn is_empty(&self) -> bool {
        self.left.len() < 4 || !(self.rate > 0.0)
    }
}

/// 4-point Hermite read at `pos`; `wrap` reads past the ends around the loop, else holds them.
fn hermite(buf: &[f32], pos: f64, wrap: bool) -> f32 {
    let n = buf.len() as i64;
    let i = pos.floor() as i64;
    let t = (pos - i as f64) as f32;
    let at = |k: i64| -> f32 {
        if wrap {
            buf[k.rem_euclid(n) as usize]
        } else {
            buf[k.clamp(0, n - 1) as usize]
        }
    };
    let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    let c1 = 0.5 * (p2 - p0);
    let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
    ((c3 * t + c2) * t + c1) * t + p1
}

#[derive(Clone, Copy, Debug)]
pub struct NoiseParams {
    pub enabled: bool,
    pub kind: NoiseType,
    pub level: f32,
    pub pitch: f32, // 0..1 tone/filter
    pub color: f32, // 0..1 tilt: 0 dark, 0.5 flat, 1 bright
    pub pan: f32,   // -1..+1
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
            color: 0.5,
            pan: 0.0,
            one_shot: true,
            route: OscRoute::Filter1,
        }
    }
}

const PINK_SECTIONS: usize = 7;
const PINK_LOW_HZ: f32 = 20.0;
/// Ratio between successive poles (a zero sits halfway between, in log frequency).
const PINK_SPACING: f32 = 3.0;
const PINK_GAIN: f32 = 30.9;
const BROWN_HZ: f32 = 20.0;
/// The pink noise's RMS at 48 kHz.
const BROWN_GAIN: f32 = 61.8;

/// Corner of the one-pole that splits the noise into the COLOR tilt's low and high bands.
const NOISE_COLOR_PIVOT_HZ: f32 = 1150.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct NoiseState {
    pan: PanGains,
    /// Pinking filter: the rate its sections were worked out for, each section's (gain, zero, pole)
    /// and (last input, last output).
    pink_sr: f32,
    pink_c: [[f32; 3]; PINK_SECTIONS],
    pink_s: [[f32; 2]; PINK_SECTIONS],
    /// Brown: the one-pole's state, and its coefficient with the rate it was worked out for.
    brown: f32,
    brown_c: (f32, f32),
    lp: f32,
    /// One-pole low band of the COLOR tilt.
    tone: f32,
    /// PITCH and sample rate the tone and COLOR coefficients were worked out for, and the coefficients.
    coef_key: (u32, u32),
    alpha: f32,
    tone_a: f32,
    age_samples: f32,
    pub key_tap: bool,
    pub key: (f32, f32),
    /// Sample type: read position in source frames, and whether the next sample starts a note.
    pos: f64,
    fresh: bool,
}

impl NoiseState {
    pub fn note_on(&mut self) {
        self.age_samples = 0.0;
        self.pos = 0.0;
        self.fresh = true;
    }

    /// White noise through a -3 dB/octave tilt: first-order sections whose poles and zeros alternate,
    /// spaced evenly in log frequency from 20 Hz (J.O. Smith, 1/f noise from exponentially spaced
    /// pole-zero pairs), placed in z by their analog frequencies so the slope holds at any rate.
    #[inline(always)]
    fn pink(&mut self, white: f32, sample_rate: f32) -> f32 {
        if self.pink_sr != sample_rate {
            self.pink_sr = sample_rate;
            let w = TAU / sample_rate.max(1.0);
            for (i, c) in self.pink_c.iter_mut().enumerate() {
                let fp = PINK_LOW_HZ * PINK_SPACING.powi(i as i32);
                let pole = (-w * fp).exp();
                let zero = (-w * fp * PINK_SPACING.sqrt()).exp();
                *c = [(1.0 - pole) / (1.0 - zero), zero, pole];
            }
        }
        let mut x = white;
        for (s, c) in self.pink_s.iter_mut().zip(&self.pink_c) {
            let y = c[2] * s[1] + c[0] * (x - c[1] * s[0]);
            s[0] = x;
            s[1] = y;
            x = y;
        }
        // the same loudness at 48 kHz as before; white noise spreads over more Hz at higher rates
        x * PINK_GAIN * (sample_rate / 48_000.0).sqrt()
    }

    /// White noise through a one-pole at 20 Hz: -6 dB an octave above it at any rate.
    #[inline(always)]
    fn brown(&mut self, white: f32, sample_rate: f32) -> f32 {
        if self.brown_c.0 != sample_rate {
            self.brown_c = (sample_rate, 1.0 - (-TAU * BROWN_HZ / sample_rate.max(1.0)).exp());
        }
        self.brown += self.brown_c.1 * (white - self.brown);
        self.brown * BROWN_GAIN * (sample_rate / 48_000.0).sqrt()
    }

    /// Sample type: looped from a random start (RAND), or once from the start when one-shot;
    /// PITCH 50 % plays at the recorded speed, +-2 octaves at the ends.
    fn sample_out(&mut self, params: &NoiseParams, smp: &NoiseSample, sample_rate: f32, rng: &mut Rng) -> (f32, f32) {
        if smp.is_empty() {
            self.key = (0.0, 0.0);
            return (0.0, 0.0);
        }
        let len = smp.left.len() as f64;
        let looped = !params.one_shot;
        if self.fresh {
            self.fresh = false;
            self.pos = if looped { rng.next_f32() as f64 * len } else { 0.0 };
        }
        if !looped && self.pos >= len - 1.0 {
            self.key = (0.0, 0.0);
            return (0.0, 0.0);
        }
        let l = hermite(&smp.left, self.pos, looped);
        let r = if smp.right.len() == smp.left.len() {
            hermite(&smp.right, self.pos, looped)
        } else {
            l
        };
        let step = smp.rate as f64 / sample_rate.max(1.0) as f64 * ((params.pitch as f64 - 0.5) * 4.0).exp2();
        self.pos += step;
        if looped && self.pos >= len {
            self.pos %= len;
        }
        if self.key_tap {
            self.key = (l, r);
        }
        let a = (params.pan.clamp(-1.0, 1.0) + 1.0) * PI * 0.25;
        let g = params.level * std::f32::consts::SQRT_2;
        let (c, sn) = self.pan.at(a);
        (l * g * c, r * g * sn)
    }

    pub fn process_sample(
        &mut self,
        params: &NoiseParams,
        smp: &NoiseSample,
        sample_rate: f32,
        rng: &mut Rng,
    ) -> (f32, f32) {
        if !params.enabled || (params.level <= 1e-5 && !self.key_tap) {
            self.key = (0.0, 0.0);
            return (0.0, 0.0);
        }
        if params.kind == NoiseType::Sample {
            return self.sample_out(params, smp, sample_rate, rng);
        }
        let t = self.age_samples / sample_rate;
        self.age_samples += 1.0;

        let white = rng.next_bipolar();
        let raw = match params.kind {
            NoiseType::White => white,
            NoiseType::Pink => self.pink(white, sample_rate),
            NoiseType::Brown => self.brown(white, sample_rate),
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
            NoiseType::Sample => 0.0,
        };

        let key = (params.pitch.to_bits(), sample_rate.to_bits());
        if key != self.coef_key {
            self.coef_key = key;
            // PITCH sets a one-pole whose coefficient reads as given at 48 kHz; its cutoff holds at any rate
            let a48 = (0.04 + params.pitch * 0.92).clamp(0.02, 0.99);
            self.alpha = 1.0 - (1.0 - a48).powf(48_000.0 / sample_rate.max(1.0));
            self.tone_a = 1.0 - (-TAU * NOISE_COLOR_PIVOT_HZ / sample_rate.max(1.0)).exp();
        }
        // Simple one-pole tone control via pitch
        self.lp += self.alpha * (raw - self.lp);

        // COLOR: tilt around the pivot; 0.5 is flat, below it darkens, above it brightens. Equal-power
        // band gains keep the level closer to flat across the tilt than a raw 2x boost on the emphasised band.
        self.tone += self.tone_a * (self.lp - self.tone);
        let color = params.color.clamp(0.0, 1.0);
        let (lo, hi) = ((2.0 * (1.0 - color)).sqrt(), (2.0 * color).sqrt());
        let tilted = self.tone * lo + (self.lp - self.tone) * hi;

        let env = if params.one_shot && params.kind != NoiseType::SubClick {
            (-t * 24.0).exp()
        } else {
            1.0
        };
        if self.key_tap {
            self.key = (self.lp * env, self.lp * env);
        }
        let out = tilted * params.level * env;
        let a = (params.pan.clamp(-1.0, 1.0) + 1.0) * PI * 0.25;
        let (c, sn) = self.pan.at(a);
        (out * c * 1.414, out * sn * 1.414)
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
            .map(|_| {
                osc.process_sample(
                    p,
                    midi_to_hz(midi),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    &wt,
                    &lib,
                    SR,
                    &mut rng,
                )
                .0
            })
            .collect()
    }

    #[test]
    fn a_position_warp_plays_the_opening_before_the_loop() {
        for mode in [
            WarpMode::BendPlus,
            WarpMode::Flip,
            WarpMode::Mirror,
            WarpMode::AsymMinus,
        ] {
            let p = OscParams {
                smp_loop_start: 0.5,
                smp_loop_end: 1.0,
                warp1_mode: mode,
                warp1_amt: 0.7,
                ..params(SampleLoop::Forward)
            };
            let out = render(&p, 36.0, 2000);
            let top = out[100..].iter().cloned().fold(f32::MIN, f32::max);
            assert!(
                top < 0.505,
                "{mode:?}: the opening read up to {top}, the loop starts at 0.5"
            );
        }
    }

    #[test]
    fn root_note_plays_at_recorded_speed() {
        let out = render(&params(SampleLoop::OneShot), 36.0, 2000);
        let step = out[1500] - out[500];
        assert!(
            (step - 1000.0 / LEN as f32).abs() < 2.0e-3,
            "one source sample per output sample, got {step}"
        );
    }

    #[test]
    fn one_shot_goes_silent_after_the_end() {
        let out = render(&params(SampleLoop::OneShot), 36.0, LEN * 2);
        assert!(out[LEN - 200] > 0.9);
        assert!(
            out[LEN + 8..].iter().all(|v| *v == 0.0),
            "one-shot must not retrigger or loop"
        );
    }

    #[test]
    fn one_shot_respects_start_and_end_markers() {
        let p = OscParams {
            smp_start: 0.25,
            smp_end: 0.5,
            ..params(SampleLoop::OneShot)
        };
        let out = render(&p, 36.0, LEN);
        assert!((out[0] - 0.25).abs() < 0.01);
        let sounding: Vec<f32> = out.iter().copied().filter(|v| *v != 0.0).collect();
        assert!(
            (sounding.len() as i32 - (LEN / 4) as i32).abs() < 8,
            "{}",
            sounding.len()
        );
        assert!(sounding.iter().all(|v| *v >= 0.249 && *v <= 0.501));
    }

    #[test]
    fn forward_loop_plays_the_onset_then_stays_in_the_loop() {
        let p = OscParams {
            smp_loop_start: 0.5,
            smp_loop_end: 0.75,
            ..params(SampleLoop::Forward)
        };
        let out = render(&p, 36.0, LEN * 4);
        assert!(out[100] < 0.1, "starts at the start marker");
        assert!(out[LEN..].iter().all(|v| *v >= 0.499 && *v <= 0.751));
        assert!(out[LEN..].iter().any(|v| *v > 0.7) && out[LEN..].iter().any(|v| *v < 0.55));
    }

    #[test]
    fn ping_pong_alternates_direction() {
        let p = OscParams {
            smp_loop_start: 0.5,
            smp_loop_end: 0.75,
            ..params(SampleLoop::PingPong)
        };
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
        let p = OscParams {
            smp_loop_start: 0.5,
            smp_loop_end: 0.75,
            ..params(SampleLoop::Reverse)
        };
        let out = render(&p, 36.0, LEN * 3);
        let tail = &out[LEN..];
        let downs = tail.windows(2).filter(|w| w[1] < w[0]).count();
        assert!(downs > tail.len() * 9 / 10);
    }

    #[test]
    fn reverse_switch_plays_from_the_end() {
        let p = OscParams {
            smp_reverse: true,
            ..params(SampleLoop::OneShot)
        };
        let out = render(&p, 36.0, LEN * 2);
        assert!(out[10] > 0.95 && out[LEN / 2] < 0.55 && out[LEN / 2] > 0.45);
        assert!(out[LEN + 8..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn key_tracking_can_be_switched_off() {
        let on = params(SampleLoop::OneShot);
        let off = OscParams {
            smp_keytrack: false,
            ..on
        };
        let hi_on = render(&on, 48.0, 1000);
        let hi_off = render(&off, 48.0, 1000);
        let lo_off = render(&off, 24.0, 1000);
        assert!(
            (hi_on[900] - 2.0 * 900.0 / LEN as f32).abs() < 3.0e-3,
            "octave up doubles the speed"
        );
        assert!((hi_off[900] - 900.0 / LEN as f32).abs() < 3.0e-3);
        assert!((hi_off[900] - lo_off[900]).abs() < 1.0e-4, "fixed speed on every key");
        let tuned = OscParams { semitone: 12, ..off };
        assert!(
            (render(&tuned, 24.0, 1000)[900] - 2.0 * 900.0 / LEN as f32).abs() < 3.0e-3,
            "pitch knobs still apply"
        );
    }

    #[test]
    fn root_note_retunes_the_sample() {
        let p = OscParams {
            smp_root: 48.0,
            ..params(SampleLoop::OneShot)
        };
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
        let p = OscParams {
            bank: 0,
            wt_pos: 0.4,
            ..params(SampleLoop::Scan)
        };
        let lib = SampleLibrary::new();
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(1);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        let mut pos = (p.wt_pos * 0.5) as f64;
        let rate = (midi_to_hz(36.0) / (16.0 * SR)) as f64;
        for _ in 0..20_000 {
            let got = osc
                .process_sample(
                    &p,
                    midi_to_hz(36.0),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    &wt,
                    &lib,
                    SR,
                    &mut rng,
                )
                .0;
            pos += rate;
            let ls = (p.wt_pos * 0.65) as f64;
            if pos >= 1.0 || pos < ls {
                pos = ls + (pos - ls).rem_euclid((1.0 - ls).max(0.15));
            }
            let want = lib.read_interp(0, pos as f32) * p.level;
            assert!((got - want).abs() < 1.0e-4, "{got} vs {want}");
        }
    }

    #[test]
    fn sample_and_content_params_survive_a_patch_round_trip() {
        let mut a = crate::BassSynthEngine::new(SR);
        let vals = [0.1, 0.9, 4.0, 0.2, 0.8, 1.0, 0.0, 43.0, 1.0, 140.0, 2017.0, 3012.0];
        for o in 0..3u32 {
            for (k, v) in vals.iter().enumerate() {
                a.set_param(
                    2200 + o * 12 + k as u32,
                    *v + if k == 10 || k == 11 { o as f32 } else { 0.0 },
                );
            }
        }
        let text = a.export_patch();
        let mut b = crate::BassSynthEngine::new(SR);
        assert!(b.import_patch(&text));
        for id in 2200..=2235u32 {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        assert_eq!(b.get_param(2200 + 12 + 10), 2018.0);
        assert_eq!(b.params.osc_params[2].smp_loop, SampleLoop::PingPong);
        b.apply_preset(0);
        assert_eq!(b.get_param(2210), 0.0, "a factory preset clears the content reference");
        assert_eq!(b.get_param(2202), 0.0);
        assert_eq!(b.get_param(2206), 1.0);
    }

    #[test]
    fn patches_without_the_new_ids_keep_the_original_sample_behaviour() {
        let mut e = crate::BassSynthEngine::new(SR);
        assert!(e.import_patch("BSP8\n101=1\n102=1\n"));
        let o = e.params.osc_params[0];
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

#[cfg(test)]
mod osc_panel_tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn run(p: &OscParams, lib: &SampleLibrary, midi: f32, n: usize) -> (Vec<f32>, Vec<f32>, OscState) {
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(7);
        let mut osc = OscState::new();
        osc.note_on(p, &mut rng, false);
        let mut l = Vec::with_capacity(n);
        let mut r = Vec::with_capacity(n);
        for _ in 0..n {
            let (a, b) = osc.process_sample(
                p,
                midi_to_hz(midi),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                &wt,
                lib,
                SR,
                &mut rng,
            );
            l.push(a);
            r.push(b);
        }
        (l, r, osc)
    }

    fn mono(p: &OscParams, midi: f32, n: usize) -> Vec<f32> {
        run(p, &SampleLibrary::new(), midi, n).0
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn rel_diff(a: &[f32], b: &[f32]) -> f32 {
        let d: f32 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
        (d / a.iter().map(|v| v * v).sum::<f32>().max(1e-12)).sqrt()
    }

    fn tone(x: &[f32], hz: f32) -> f32 {
        let (mut re, mut im) = (0.0_f64, 0.0_f64);
        for (i, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * hz as f64 * i as f64 / SR as f64;
            re += *v as f64 * a.cos();
            im += *v as f64 * a.sin();
        }
        ((re * re + im * im).sqrt() * 2.0 / x.len() as f64) as f32
    }

    fn sample(bank: usize) -> OscParams {
        OscParams {
            mode: OscMode::Sample,
            bank,
            level: 1.0,
            smp_loop: SampleLoop::Forward,
            ..Default::default()
        }
    }

    #[test]
    fn distortion_and_filter_warps_act_on_sample_sources() {
        let dry = mono(&sample(0), 48.0, 9600);
        for (mode, amt) in [
            (WarpMode::SoftClip, 0.8),
            (WarpMode::Rectify, 0.8),
            (WarpMode::HardClip, 0.8),
            (WarpMode::Lpf, 0.9),
        ] {
            let wet = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: amt,
                    ..sample(0)
                },
                48.0,
                9600,
            );
            assert!(rel_diff(&dry, &wet) > 0.05, "{mode:?} must change the sample");
            assert!(wet.iter().all(|v| v.abs() < 4.0));
        }
        let f0 = midi_to_hz(48.0);
        let lp = mono(
            &OscParams {
                warp2_mode: WarpMode::Lpf,
                warp2_amt: 0.9,
                ..sample(0)
            },
            48.0,
            9600,
        );
        assert!(
            tone(&lp[2400..], f0 * 4.0) < 0.5 * tone(&dry[2400..], f0 * 4.0),
            "warp 2 LPF darkens"
        );
    }

    #[test]
    fn manual_distortion_modes_are_audible_and_bounded_on_wavetables() {
        let base = OscParams {
            level: 1.0,
            phase_rand: 0.0,
            ..Default::default()
        };
        let dry = mono(&base, 48.0, 4800);
        for m in 16..NUM_WARP_MODES {
            let mode = WarpMode::from_u8(m);
            let wet = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: 0.7,
                    ..base
                },
                48.0,
                4800,
            );
            assert!(rel_diff(&dry, &wet) > 0.02, "{mode:?} has no effect");
            assert!(
                wet.iter().all(|v| v.is_finite() && v.abs() < 4.0),
                "{mode:?} out of range"
            );
        }
        assert_eq!(WarpMode::from_u8(200), WarpMode::Off);
    }

    #[test]
    fn odd_even_warp_keeps_odd_or_even_harmonics() {
        let base = OscParams {
            bank: 1,
            level: 1.0,
            phase_rand: 0.0,
            wt_pos: 0.0,
            warp1_mode: WarpMode::OddEven,
            ..Default::default()
        };
        let f0 = midi_to_hz(45.0);
        let odd = mono(&OscParams { warp1_amt: 0.0, ..base }, 45.0, 9600);
        let even = mono(&OscParams { warp1_amt: 1.0, ..base }, 45.0, 9600);
        let orig = mono(&OscParams { warp1_amt: 0.5, ..base }, 45.0, 9600);
        assert!(tone(&orig, f0 * 2.0) > 0.02, "source has a 2nd harmonic");
        assert!(tone(&odd, f0 * 2.0) < 0.05 * tone(&orig, f0 * 2.0));
        assert!(tone(&even, f0) < 0.05 * tone(&orig, f0));
    }

    #[test]
    fn bipolar_phase_warps_sweep_from_minus_to_plus_around_half() {
        // The bend factor is the reciprocal at the two ends: Bend - (k < 1) at 0, Bend + (k > 1) at 1.
        let k_minus = 2.0_f32.powf(-2.2);
        let k_plus = 2.0_f32.powf(2.2);
        for p in [0.0_f32, 0.05, 0.25, 0.5, 0.75, 0.95, 1.0] {
            // Neutral at the centre, where the bipolar knob is documented to be neutral.
            assert!((apply_phase_warp(p, WarpMode::BendPlusMinus, 0.5, 0.0) - p).abs() < 1e-6);
            assert!((apply_phase_warp(p, WarpMode::AsymPlusMinus, 0.5, 0.0) - p).abs() < 1e-6);
            // The end stops follow the code's own law instead of snapping to dry.
            let minus = apply_phase_warp(p, WarpMode::BendPlusMinus, 0.0, 0.0);
            let plus = apply_phase_warp(p, WarpMode::BendPlusMinus, 1.0, 0.0);
            assert!((minus - warp_bend_halves(p, k_minus)).abs() < 1e-6, "{p}");
            assert!((plus - warp_bend_halves(p, k_plus)).abs() < 1e-6, "{p}");
            // In the first half Bend + holds the read back and Bend - pushes it ahead; the second half mirrors that.
            let (lo, hi) = if p <= 0.5 { (plus, minus) } else { (minus, plus) };
            assert!(lo <= p + 1e-6 && hi >= p - 1e-6, "{p}: {minus} {plus}");
            // The plus end bends the same way as Bend + and the minus end as Bend -.
            let bp = apply_phase_warp(p, WarpMode::BendPlus, 1.0, 0.0);
            let bm = apply_phase_warp(p, WarpMode::BendMinus, 1.0, 0.0);
            assert!((bp - p) * (plus - p) >= 0.0 && (bm - p) * (minus - p) >= 0.0, "{p}");
            // No jump between the end stop and the first knob movement.
            let first = apply_phase_warp(p, WarpMode::BendPlusMinus, 1e-3, 0.0);
            assert!((first - minus).abs() < 5e-3, "{p}: {minus} -> {first}");
            assert!((apply_phase_warp(p, WarpMode::AsymPlusMinus, 0.0, 0.0) - warp_bend(p, 0.08)).abs() < 1e-6);
            assert!((apply_phase_warp(p, WarpMode::AsymPlusMinus, 1.0, 0.0) - warp_bend(p, 0.92)).abs() < 1e-6);
        }
        // Unipolar modes keep their dry zero point.
        for (m, a) in [
            (WarpMode::BendPlus, 0.8),
            (WarpMode::BendMinus, 0.8),
            (WarpMode::Pwm, 0.8),
            (WarpMode::Sync, 0.8),
        ] {
            assert_eq!(apply_phase_warp(0.3, m, 0.0, 0.0), 0.3, "{m:?}");
            assert_ne!(apply_phase_warp(0.3, m, a, 0.0), 0.3, "{m:?}");
        }
    }

    #[test]
    fn bend_plus_pinches_each_half_toward_the_middle_and_bend_minus_pulls_to_the_edges() {
        for p in [0.05_f32, 0.1, 0.2, 0.3, 0.45] {
            let plus = apply_phase_warp(p, WarpMode::BendPlus, 1.0, 0.0);
            let minus = apply_phase_warp(p, WarpMode::BendMinus, 1.0, 0.0);
            // Bend +: the read lags in the first half, so the wave's features arrive nearer the middle
            assert!(plus < p - 0.01, "{p}: {plus}");
            assert!(minus > p + 0.01, "{p}: {minus}");
            // Symmetric about half a cycle: the second half is the first turned round
            for m in [WarpMode::BendPlus, WarpMode::BendMinus, WarpMode::BendPlusMinus] {
                for a in [0.0, 0.3, 1.0] {
                    let w = apply_phase_warp(p, m, a, 0.0);
                    let back = apply_phase_warp(1.0 - p, m, a, 0.0);
                    assert!((w + back - 1.0).abs() < 1e-5, "{m:?} {a} at {p}");
                }
            }
            // The two are each other's inverse at the same amount
            let round = apply_phase_warp(plus, WarpMode::BendMinus, 1.0, 0.0);
            assert!((round - p).abs() < 1e-5, "{p}: {round}");
        }
        for m in [WarpMode::BendPlus, WarpMode::BendMinus] {
            for p in [0.0_f32, 0.5, 1.0] {
                assert!((apply_phase_warp(p, m, 0.7, 0.0) - p).abs() < 1e-6, "{m:?} keeps {p}");
            }
            // Both reach the same steepest slope, which the table read is told about
            let k = warp_read_rate(m, 1.0);
            let slope = (0..2000)
                .map(|i| {
                    let p = i as f32 / 2000.0;
                    (apply_phase_warp(p + 5e-4, m, 1.0, 0.0) - apply_phase_warp(p, m, 1.0, 0.0)) / 5e-4
                })
                .fold(0.0_f32, f32::max);
            assert!(slope <= k * 1.01 && slope > 0.9 * k, "{m:?}: slope {slope}, rate {k}");
        }
    }

    #[test]
    fn wavetable_stays_harmonic_under_eightfold_fm() {
        const N: usize = 32768;
        let p = OscParams {
            warp1_mode: WarpMode::FmFromOther,
            warp1_amt: 1.0,
            phase_rand: 0.0,
            ..Default::default()
        };
        let wt = WavetableLibrary::new();
        let lib = SampleLibrary::new();
        let mut rng = Rng::new(7);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        // 880 Hz carried to 7043 Hz: the table's fourth harmonic and up would fold back.
        let base = SR * 601.0 / N as f32;
        let x: Vec<f32> = (0..N)
            .map(|_| {
                osc.process_sample(&p, base, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, &wt, &lib, SR, &mut rng)
                    .0
            })
            .collect();
        assert!(rms(&x) > 0.1);
        let d = crate::wavetable::quality_tests::off_harmonic_db(&x, 8.0 * 601.0);
        assert!(d < -70.0, "{d:.1} dBc off the harmonics");
    }

    #[test]
    fn warps_that_read_the_table_faster_report_their_rate() {
        assert_eq!(warp_read_rate(WarpMode::Off, 1.0), 1.0);
        assert_eq!(warp_read_rate(WarpMode::Sync, 0.0), 1.0);
        assert_eq!(warp_read_rate(WarpMode::Sync, 1.0), 8.0);
        // Mirror plays the cycle twice; at the knob's ends each half bends like Asym +/-
        assert_eq!(warp_read_rate(WarpMode::Mirror, 0.5), 2.0);
        assert!((warp_read_rate(WarpMode::Mirror, 1.0) - 2.0 * 0.5 / 0.08).abs() < 1e-3);
        assert!((warp_read_rate(WarpMode::Pwm, 1.0) - 1.0 / 0.12).abs() < 1e-3);
        assert_eq!(warp_read_rate(WarpMode::BendPlus, 1.0), 5.0);
    }

    /// One oscillator at `hz`, rendered directly; `plain` renders every warp at the plain rate
    /// without band-limiting. `change` may edit the params at a sample index.
    fn render_hz_with(
        p: &OscParams,
        hz: f32,
        n: usize,
        plain: bool,
        change: impl Fn(usize, &mut OscParams),
    ) -> Vec<f32> {
        let wt = WavetableLibrary::new();
        let lib = SampleLibrary::new();
        let mut rng = Rng::new(7);
        let mut osc = OscState::new();
        osc.plain_warps = plain;
        osc.note_on(p, &mut rng, false);
        let mut cur = *p;
        (0..n)
            .map(|i| {
                change(i, &mut cur);
                osc.process_sample(&cur, hz, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &lib, SR, &mut rng)
                    .0
            })
            .collect()
    }

    fn render_hz(p: &OscParams, hz: f32, n: usize, plain: bool) -> Vec<f32> {
        render_hz_with(p, hz, n, plain, |_, _| {})
    }

    fn max_step(x: &[f32]) -> f32 {
        x.windows(2).fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()))
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
    }

    /// A clean one-voice oscillator at frame position `pos` of the basic shapes.
    fn shape(pos: f32) -> OscParams {
        OscParams {
            level: 1.0,
            phase: 0.0,
            phase_rand: 0.0,
            wt_pos: pos,
            ..Default::default()
        }
    }

    const SQUARE: f32 = 11.0 / 15.0;
    const SAW: f32 = 8.0 / 15.0;
    /// 100 Hz: 480 samples a cycle.
    const LOW_HZ: f32 = SR / 480.0;

    /// Warps that put steps or corners in the cycle, or harmonics past the table's limit, at a 3.5 kHz
    /// note: the power off the harmonics under 18 kHz, against the same render without the
    /// oversampling and step correction.
    #[test]
    fn warp_steps_corners_and_shapers_are_band_limited_at_high_notes() {
        use crate::wavetable::quality_tests::off_harmonic_db_below;
        const N: usize = 32768;
        let bin = 2389.0;
        let hz = SR * bin as f32 / N as f32;
        let top = (18_000.0 / SR * N as f32) as usize;
        for (mode, amt, pos, limit) in [
            (WarpMode::Sync, 0.3214, 0.0, -45.0),
            (WarpMode::Flip, 0.3, 0.0, -45.0),
            (WarpMode::Pwm, 0.5, SQUARE, -45.0),
            (WarpMode::AsymPlus, 0.8, SAW, -45.0),
            (WarpMode::SoftClip, 0.6, 0.0, -50.0),
        ] {
            let p = OscParams {
                warp1_mode: mode,
                warp1_amt: amt,
                ..shape(pos)
            };
            let before = off_harmonic_db_below(&render_hz(&p, hz, N, true), bin, top);
            let after = off_harmonic_db_below(&render_hz(&p, hz, N, false), bin, top);
            assert!(
                after < limit && after < before - 15.0,
                "{mode:?}: {before:.1} dBc off the harmonics unfiltered, {after:.1} band-limited"
            );
        }
    }

    /// Every shaper warp on a saw at a 1 kHz note, half and full drive: the power off the harmonics
    /// under 20 kHz stays 55 dB under the power on them, or under the dry note's power for a shaper
    /// that leaves little of the note.
    #[test]
    fn shaper_warps_on_a_saw_keep_aliasing_55_db_down_at_1_khz() {
        use crate::wavetable::quality_tests::off_harmonic_db_below;
        const N: usize = 32768;
        let bin = 683.0;
        let hz = SR * bin as f32 / N as f32;
        let top = (20_000.0 / SR * N as f32) as usize;
        let dry = rms(&render_hz(&shape(SAW), hz, N, false));
        let mut worst = Vec::new();
        for mode in WARP_ALL.into_iter().filter(|m| m.shapes()) {
            for amt in [0.5, 1.0] {
                let p = OscParams {
                    warp1_mode: mode,
                    warp1_amt: amt,
                    ..shape(SAW)
                };
                let wet = render_hz(&p, hz, N, false);
                let db = off_harmonic_db_below(&wet, bin, top) + 20.0 * (rms(&wet) / dry).min(1.0).log10() as f64;
                if db > -55.0 {
                    worst.push(format!("{mode:?} {amt}: {db:.1} dBc"));
                }
            }
        }
        assert!(worst.is_empty(), "{worst:?}");
    }

    /// Quantize's steps at a 1 kHz note: the power off the harmonics under 20 kHz stays 62 dB under
    /// the power on them.
    #[test]
    fn quantize_steps_keep_aliasing_62_db_down_at_1_khz() {
        use crate::wavetable::quality_tests::off_harmonic_db_below;
        const N: usize = 32768;
        let bin = 683.0;
        let hz = SR * bin as f32 / N as f32;
        let top = (20_000.0 / SR * N as f32) as usize;
        let mut worst = Vec::new();
        for pos in [0.0, SAW, SQUARE, 1.0] {
            for amt in [0.3, 0.5, 1.0] {
                let p = OscParams {
                    warp1_mode: WarpMode::Quantize,
                    warp1_amt: amt,
                    ..shape(pos)
                };
                let db = off_harmonic_db_below(&render_hz(&p, hz, N, false), bin, top);
                if db > -62.0 {
                    worst.push(format!("pos {pos} amt {amt}: {db:.1} dBc"));
                }
            }
        }
        assert!(worst.is_empty(), "{worst:?}");
    }

    /// Spectral mode playing a 40-harmonic saw sample with `p`'s knobs, its fundamental on bin `bin`
    /// of a 32768-sample render.
    fn spectral_saw(p: &OscParams, bin: usize) -> Vec<f32> {
        const N: usize = 32768;
        let len = 4096;
        let saw: Vec<f32> = (0..len)
            .map(|i| {
                let t = std::f64::consts::TAU * 16.0 * i as f64 / len as f64;
                (1..=40).map(|h| (h as f64 * t).sin() / h as f64).sum::<f64>() as f32 * 0.5
            })
            .collect();
        let mut lib = SampleLibrary::new();
        lib.set_user(0, &saw, 16.0);
        let p = OscParams {
            mode: OscMode::Spectral,
            bank: NUM_BUILTIN_SAMPLES,
            wt_pos: 0.5,
            ..*p
        };
        let wt = WavetableLibrary::new();
        let hz = SR * bin as f32 / N as f32;
        let mut rng = Rng::new(7);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        let all: Vec<f32> = (0..N + 4096)
            .map(|_| {
                osc.process_sample(&p, hz, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &lib, SR, &mut rng)
                    .0
            })
            .collect();
        all[4096..].to_vec()
    }

    /// Spectral mode resynthesizing a 40-harmonic saw: at 130 Hz each harmonic keeps its level
    /// within 0.3 dB, at 1 kHz the power off the harmonics under 20 kHz stays 65 dB down.
    #[test]
    fn spectral_mode_keeps_the_harmonic_levels_and_no_images() {
        use crate::wavetable::quality_tests::{amplitudes, off_harmonic_db_below};
        let low = amplitudes(&spectral_saw(&shape(0.0), 89));
        for h in [2, 8, 16, 24, 32, 40] {
            let db = 20.0 * (low[89 * h] * h as f64 / low[89]).log10();
            assert!(db.abs() < 0.3, "harmonic {h}: {db:.2} dB");
        }
        let top = (20_000.0 / SR * 32768.0) as usize;
        let db = off_harmonic_db_below(&spectral_saw(&shape(0.0), 683), 683.0, top);
        assert!(db < -65.0, "{db:.1} dBc off the harmonics");
    }

    /// The low and high frequency markers keep the harmonics between them: a brick wall, or with
    /// Smooth fourth-order Butterworth edges (-3 dB at a marker, -24 dB an octave past it).
    #[test]
    fn spectral_freq_lo_and_hi_band_the_resynthesis() {
        use crate::sample_play::spec_hz;
        use crate::wavetable::quality_tests::amplitudes;
        let bin = 89;
        let f0 = (SR * bin as f32 / 32768.0) as f64;
        let x = |hz: f32| (hz / 20.0).log10() / 3.0;
        let mut p = shape(0.0);
        p.sx.spec_lo = x(520.0);
        p.sx.spec_hi = x(2100.0);
        let dry = amplitudes(&spectral_saw(&shape(0.0), bin));
        let band = amplitudes(&spectral_saw(&p, bin));
        let db = |h: usize, a: &[f64]| 20.0 * (a[bin * h] / dry[bin * h]).log10();
        for h in 1..=40 {
            let hz = h as f64 * f0;
            let d = db(h, &band);
            if hz > 540.0 && hz < 2050.0 {
                assert!(d.abs() < 0.1, "harmonic {h} at {hz:.0} Hz inside: {d:.1} dB");
            } else if hz < 500.0 || hz > 2150.0 {
                assert!(d < -60.0, "harmonic {h} at {hz:.0} Hz outside: {d:.1} dB");
            }
        }
        p.sx.spec_smooth = true;
        p.sx.spec_lo = x(4.0 * f0 as f32);
        p.sx.spec_hi = x(16.0 * f0 as f32);
        assert!((spec_hz(p.sx.spec_lo) as f64 / f0 - 4.0).abs() < 1e-3);
        let soft = amplitudes(&spectral_saw(&p, bin));
        for (h, want) in [(2, -24.1), (4, -3.0), (8, -0.0), (16, -3.0), (32, -24.1)] {
            let d = db(h, &soft);
            assert!((d - want).abs() < 0.3, "harmonic {h}: {d:.2} dB, want {want}");
        }
    }

    #[test]
    fn sync_var_fades_the_reset_step_from_hard_to_none() {
        let p = OscParams {
            warp1_mode: WarpMode::Sync,
            warp1_amt: 0.3214,
            ..shape(0.0)
        };
        let dry = render_hz(&shape(0.0), LOW_HZ, 4800, true);
        let amp = peak(&dry);
        let step = |var: f32| max_step(&render_hz(&OscParams { sync_var: var, ..p }, LOW_HZ, 4800, true)[480..]);
        // Hard: the slave sine is near its peak (3.25 cycles in) when the reset drops it to zero
        let hard = step(0.0);
        assert!(hard > 0.8 * amp, "hard sync steps {hard} of {amp}");
        for p in [0.0_f32, 0.1, 0.5, 0.9, 0.999] {
            assert_eq!(slot_gain(p, WarpMode::Sync, 0.3, 0.0), 1.0, "Var 0 is plain hard sync");
        }
        let half = step(0.5);
        let soft = step(1.0);
        assert!(half < 0.5 * hard, "half soft {half} against hard {hard}");
        assert!(soft < 0.1 * amp, "full soft sync still steps {soft}");
    }

    #[test]
    fn pwm_on_square_changes_duty_cycle_linearly() {
        for a in [0.0_f32, 0.2, 0.4, 0.6, 0.8, 1.0] {
            let out = render_hz(
                &OscParams {
                    warp1_mode: WarpMode::Pwm,
                    warp1_amt: a,
                    ..shape(SQUARE)
                },
                LOW_HZ,
                480 * 12,
                true,
            );
            let tail = &out[480 * 2..];
            let duty = tail.iter().filter(|&&v| v > 0.0).count() as f32 / tail.len() as f32;
            let want = 0.5 - 0.44 * a;
            assert!((duty - want).abs() < 0.01, "PWM {a}: duty {duty}, want {want}");
            // The rest of the cycle holds low rather than drifting back toward zero
            let lows: Vec<f32> = tail.iter().copied().filter(|&v| v < 0.0).collect();
            assert!(peak(&lows) > 0.8 * peak(tail), "PWM {a}");
        }
    }

    #[test]
    fn flip_inverts_polarity_before_the_knob_point() {
        let dry = render_hz(&shape(SAW), LOW_HZ, 4800, true);
        for a in [0.3_f32, 0.7] {
            let wet = render_hz(
                &OscParams {
                    warp1_mode: WarpMode::Flip,
                    warp1_amt: a,
                    ..shape(SAW)
                },
                LOW_HZ,
                4800,
                true,
            );
            let mut p = 0.0_f32;
            let inc = LOW_HZ / SR;
            for (i, (&d, &w)) in dry.iter().zip(&wet).enumerate() {
                let near_edge = (p - a).abs() < 0.01 || !(0.01..=0.99).contains(&p);
                if !near_edge {
                    let want = if p < a { -d } else { d };
                    assert!(
                        (w - want).abs() < 1e-5,
                        "Flip {a} at sample {i}, phase {p}: {w} against {want}"
                    );
                }
                p = (p + inc).rem_euclid(1.0);
            }
        }
        // At the top of the knob the whole cycle is inverted, at zero none of it
        assert_eq!(slot_gain(0.99, WarpMode::Flip, 1.0, 0.0), -1.0);
        assert_eq!(slot_gain(0.0, WarpMode::Flip, 0.0, 0.0), 1.0);
        // A flip is a polarity change, not a time reversal: the read position is untouched
        assert_eq!(apply_phase_warp(0.2, WarpMode::Flip, 0.5, 0.0), 0.2);
    }

    #[test]
    fn mirror_is_symmetric_at_any_amount_and_audible_at_zero() {
        for a in [0.0_f32, 0.25, 0.5, 0.8, 1.0] {
            for i in 1..100 {
                let p = i as f32 / 200.0;
                let w = apply_phase_warp(p, WarpMode::Mirror, a, 0.0);
                let back = apply_phase_warp(1.0 - p, WarpMode::Mirror, a, 0.0);
                assert!((w - back).abs() < 1e-5, "Mirror {a} at {p}: {w} / {back}");
            }
        }
        // At 12 o'clock each half plays the whole cycle once, forwards then backwards
        for p in [0.1_f32, 0.3, 0.45] {
            assert!((apply_phase_warp(p, WarpMode::Mirror, 0.5, 0.0) - 2.0 * p).abs() < 1e-6);
        }
        // Either side of it the halves bend like Asym +/-
        let q = 0.2;
        assert!((apply_phase_warp(q / 2.0, WarpMode::Mirror, 1.0, 0.0) - warp_bend(q, 0.92)).abs() < 1e-6);
        let dry = render_hz(&shape(SAW), LOW_HZ, 4800, true);
        let zero = render_hz(
            &OscParams {
                warp1_mode: WarpMode::Mirror,
                warp1_amt: 0.0,
                ..shape(SAW)
            },
            LOW_HZ,
            4800,
            true,
        );
        assert!(rel_diff(&dry, &zero) > 0.3, "Mirror at zero is audible");
    }

    #[test]
    fn warp_mode_switch_mid_note_crossfades_without_a_click() {
        // A sine switched to Flip 0.5 at its peak: unfaded, the output jumps from +peak to -peak
        let base = shape(0.0);
        let flipped = OscParams {
            warp1_mode: WarpMode::Flip,
            warp1_amt: 0.5,
            ..base
        };
        let at = 480 * 5 + 120;
        let out = render_hz_with(&base, LOW_HZ, 4800, false, |i, p| {
            if i == at {
                *p = flipped;
            }
        });
        let amp = peak(&out[..at]);
        let step = max_step(&out[at - 1..at + 960]);
        let own = max_step(&out[..at]);
        assert!(
            step < own + 0.02 * amp,
            "the switch steps {step}; the sine alone {own}, peak {amp}"
        );
        // Once the fade is over it plays the new mode
        let fresh = render_hz(&flipped, LOW_HZ, 4800, false);
        assert!(rel_diff(&fresh[at + 960..], &out[at + 960..]) < 1e-4);
        // Back to Off with the amount at 0: the fading Flip keeps the amount it had
        let back = render_hz_with(&flipped, LOW_HZ, 4800, false, |i, p| {
            if i == at {
                *p = base;
            }
        });
        let step = max_step(&back[at - 1..at + 960]);
        assert!(step < own + 0.02 * amp, "switching back steps {step}");
    }

    #[test]
    fn warp_mode_changed_again_mid_fade_crossfades_without_a_click() {
        let base = shape(0.0);
        let flipped = OscParams {
            warp1_mode: WarpMode::Flip,
            warp1_amt: 0.5,
            ..base
        };
        let bent = OscParams {
            warp1_mode: WarpMode::BendPlus,
            warp1_amt: 0.5,
            ..base
        };
        let at = 480 * 5 + 120;
        let again = at + 24;
        let own = max_step(&render_hz(&base, LOW_HZ, at, false));
        let amp = peak(&render_hz(&base, LOW_HZ, at, false));
        // Back to the modes still fading out, and on to a third set of modes
        for (name, last) in [("back", base), ("on", bent)] {
            let out = render_hz_with(&base, LOW_HZ, 4800, false, |i, p| {
                if i == at {
                    *p = flipped;
                } else if i == again {
                    *p = last;
                }
            });
            let fresh = render_hz(&last, LOW_HZ, 4800, false);
            let own = own.max(max_step(&fresh[at..]));
            let step = max_step(&out[at - 1..at + 1440]);
            assert!(
                step < own + 0.02 * amp,
                "{name}: the second switch steps {step}; either mode alone {own}, peak {amp}"
            );
            assert!(
                rel_diff(&fresh[at + 1500..], &out[at + 1500..]) < 1e-4,
                "{name}: lands on the last modes"
            );
        }
    }

    #[test]
    fn warp_filters_settle_to_zero_after_silence_without_subnormals() {
        for (fc, high) in [(30.0, false), (440.0, false), (8000.0, true)] {
            let mut s = [0.0_f32; 2];
            for i in 0..200_000 {
                let x = if i < 4800 { (i as f32 * 0.05).sin() } else { 0.0 };
                warp_svf(x, &mut s, fc, SR, high);
                assert!(
                    !s.iter().any(|v| v.is_subnormal()),
                    "{fc} Hz: subnormal state {s:?} at {i}"
                );
            }
            assert_eq!(s, [0.0; 2], "{fc} Hz");
        }
    }

    #[test]
    fn switching_an_oscillator_off_and_on_ramps_without_a_click() {
        let base = shape(0.0);
        let (off, on) = (480 * 4 + 120, 480 * 7 + 120);
        let out = render_hz_with(&base, LOW_HZ, 4800, false, |i, p| {
            if i == off {
                p.enabled = false;
            } else if i == on {
                p.enabled = true;
            }
        });
        let amp = peak(&out[..off]);
        let own = max_step(&out[..off]);
        for at in [off, on] {
            let step = max_step(&out[at - 1..at + 480]);
            assert!(
                step < own + 0.01 * amp,
                "switch at {at} steps {step}; the sine alone {own}"
            );
        }
        let ramp = (OSC_SWITCH_S * SR) as usize + 2;
        assert!(out[off + ramp..on].iter().all(|&v| v == 0.0), "off after the ramp");
        assert!(peak(&out[on + ramp..]) > 0.95 * amp, "back on after the ramp");
    }

    #[test]
    fn odd_even_uses_both_warp_slots() {
        let base = OscParams {
            bank: 1,
            level: 1.0,
            phase_rand: 0.0,
            wt_pos: 0.0,
            warp1_mode: WarpMode::OddEven,
            warp1_amt: 0.2,
            ..Default::default()
        };
        let single = mono(&base, 45.0, 9600);
        let second_neutral = mono(
            &OscParams {
                warp2_mode: WarpMode::OddEven,
                warp2_amt: 0.5,
                ..base
            },
            45.0,
            9600,
        );
        let second_even = mono(
            &OscParams {
                warp2_mode: WarpMode::OddEven,
                warp2_amt: 1.0,
                ..base
            },
            45.0,
            9600,
        );
        assert!(rel_diff(&single, &second_neutral) < 1e-4, "0.5 is neutral");
        assert!(
            rel_diff(&single, &second_even) > 0.05,
            "warp 2's amount is ignored when warp 1 is also Odd/Even"
        );
        // One Odd/Even slot sounds the same whichever slot it sits in.
        let only1 = mono(&OscParams { warp1_amt: 0.8, ..base }, 45.0, 9600);
        let only2 = mono(
            &OscParams {
                warp1_mode: WarpMode::Off,
                warp2_mode: WarpMode::OddEven,
                warp2_amt: 0.8,
                ..base
            },
            45.0,
            9600,
        );
        assert!(rel_diff(&only1, &only2) < 1e-4);
    }

    #[test]
    fn phase_warps_act_on_sample_sources() {
        let dry = mono(&sample(0), 48.0, 9600);
        for mode in [WarpMode::Sync, WarpMode::BendPlus, WarpMode::Pwm, WarpMode::Mirror] {
            let wet = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: 0.7,
                    ..sample(0)
                },
                48.0,
                9600,
            );
            assert!(rel_diff(&dry, &wet) > 0.02, "{mode:?} is inert on Sample");
            let zero = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: 0.0,
                    ..sample(0)
                },
                48.0,
                9600,
            );
            assert!(rel_diff(&dry, &zero) < 1e-6, "{mode:?} at zero must be dry");
        }
        // Odd/Even mixes in the read half a cycle away.
        let odd = mono(
            &OscParams {
                warp1_mode: WarpMode::OddEven,
                warp1_amt: 0.0,
                ..sample(0)
            },
            48.0,
            9600,
        );
        let orig = mono(
            &OscParams {
                warp1_mode: WarpMode::OddEven,
                warp1_amt: 0.5,
                ..sample(0)
            },
            48.0,
            9600,
        );
        let even = mono(
            &OscParams {
                warp1_mode: WarpMode::OddEven,
                warp1_amt: 1.0,
                ..sample(0)
            },
            48.0,
            9600,
        );
        assert!(rel_diff(&dry, &odd) > 0.02 && rel_diff(&dry, &even) > 0.02);
        assert!(rel_diff(&dry, &orig) < 1e-4, "Odd/Even is neutral at 0.5");
    }

    #[test]
    fn phase_warps_act_on_granular_sources() {
        let dry = mono(&granular(3), 48.0, 9600);
        for mode in [WarpMode::Sync, WarpMode::BendPlus, WarpMode::Pwm, WarpMode::OddEven] {
            let wet = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: 0.8,
                    ..granular(3)
                },
                48.0,
                9600,
            );
            assert!(rel_diff(&dry, &wet) > 0.02, "{mode:?} is inert on Granular");
            if mode != WarpMode::OddEven {
                let zero = mono(
                    &OscParams {
                        warp1_mode: mode,
                        warp1_amt: 0.0,
                        ..granular(3)
                    },
                    48.0,
                    9600,
                );
                assert!(rel_diff(&dry, &zero) < 1e-6, "{mode:?} at zero must be dry");
            }
        }
        // Grains carry their voice's unison position, so the warp spread still applies.
        let warped = OscParams {
            unison: 3,
            spread: 1.0,
            warp1_mode: WarpMode::BendPlus,
            warp1_amt: 0.6,
            ..granular(3)
        };
        let flat = mono(
            &OscParams {
                uni_warp1: 0.0,
                ..warped
            },
            48.0,
            9600,
        );
        let spread = mono(
            &OscParams {
                uni_warp1: 1.0,
                ..warped
            },
            48.0,
            9600,
        );
        assert!(rel_diff(&flat, &spread) > 0.02);
    }

    #[test]
    fn sample_unison_detunes_spreads_and_blends() {
        let one = run(&sample(0), &SampleLibrary::new(), 48.0, 9600);
        assert!(rms(&one.0.iter().zip(&one.1).map(|(a, b)| a - b).collect::<Vec<_>>()) < 1e-6);
        let p = OscParams {
            unison: 5,
            detune: 0.6,
            spread: 1.0,
            ..sample(0)
        };
        let (l, r, _) = run(&p, &SampleLibrary::new(), 48.0, 9600);
        let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| a - b).collect();
        assert!(rms(&side) > 0.1 * rms(&l), "unison voices spread in stereo");
        let narrow = run(&OscParams { spread: 0.0, ..p }, &SampleLibrary::new(), 48.0, 9600);
        assert!(rel_diff(&narrow.0, &narrow.1) < 1e-6);
        let center = run(&OscParams { blend: 0.0, ..p }, &SampleLibrary::new(), 48.0, 9600);
        assert!(
            rel_diff(&center.0, &one.0) < 1e-3,
            "blend 0 leaves only the centre voice"
        );
    }

    #[test]
    fn unison_detune_modes_and_range_shape_the_spread() {
        let base = OscParams {
            level: 1.0,
            unison: 7,
            detune: 0.5,
            phase_rand: 0.0,
            ..Default::default()
        };
        let outs: Vec<Vec<f32>> = (0..NUM_UNISON_MODES)
            .map(|m| {
                // rustc 1.94.1 ICEs ("broken MIR" in borrowck) on struct-update syntax here
                // (`OscParams { uni_mode: m, ..base }`), so build a mutable copy instead.
                let mut p = base;
                p.uni_mode = m;
                mono(&p, 48.0, 9600)
            })
            .collect();
        for a in 0..outs.len() {
            for b in a + 1..outs.len() {
                assert!(rel_diff(&outs[a], &outs[b]) > 0.05, "modes {a} and {b} sound the same");
            }
        }
        let no_range = mono(&OscParams { uni_range: 0.0, ..base }, 48.0, 4800);
        let no_detune = mono(&OscParams { detune: 0.0, ..base }, 48.0, 4800);
        assert!(rel_diff(&no_range, &no_detune) < 1e-6);
    }

    #[test]
    fn default_unison_keeps_a_steady_fundamental_from_note_to_note() {
        let p = OscParams {
            unison: 16,
            level: 1.0,
            ..Default::default()
        };
        let lib = SampleLibrary::new();
        let wt = WavetableLibrary::new();
        let fund = |p: &OscParams, seed: u32| {
            let mut rng = Rng::new(seed);
            let mut osc = OscState::new();
            osc.note_on(p, &mut rng, false);
            let out: Vec<f32> = (0..48_000)
                .map(|_| {
                    osc.process_sample(p, 55.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &lib, SR, &mut rng)
                        .0
                })
                .collect();
            20.0 * tone(&out[4_800..], 55.0).log10()
        };
        let aligned = fund(&OscParams { phase_rand: 0.0, ..p }, 1);
        for seed in 1..33 {
            let f = fund(&p, seed);
            assert!(
                f > aligned - 3.0,
                "note {seed}: fundamental {f} dB, {aligned} dB with the voices aligned"
            );
        }
    }

    #[test]
    fn unison_wt_pos_and_warp_spread_change_the_voices() {
        let base = OscParams {
            level: 1.0,
            unison: 4,
            detune: 0.0,
            phase_rand: 0.0,
            warp1_mode: WarpMode::BendPlus,
            warp1_amt: 0.5,
            ..Default::default()
        };
        let plain = mono(&base, 48.0, 4800);
        assert!(rel_diff(&plain, &mono(&OscParams { uni_wt: 1.0, ..base }, 48.0, 4800)) > 0.05);
        assert!(rel_diff(&plain, &mono(&OscParams { uni_warp1: 1.0, ..base }, 48.0, 4800)) > 0.05);
    }

    fn ramp_lib() -> SampleLibrary {
        let mut lib = SampleLibrary::new();
        let ramp: Vec<f32> = (0..4800).map(|i| i as f32 / 4800.0).collect();
        lib.set_user(0, &ramp, midi_to_hz(SAMPLE_ROOT_DEFAULT) * 0.1);
        lib
    }

    #[test]
    fn scan_sets_sample_speed_and_direction() {
        let lib = ramp_lib();
        let p = OscParams {
            bank: NUM_BUILTIN_SAMPLES,
            smp_loop: SampleLoop::OneShot,
            ..sample(0)
        };
        let fast = run(&OscParams { scan: 2.0, ..p }, &lib, 36.0, 1000).0;
        assert!((fast[900] - 2.0 * 900.0 / 4800.0).abs() < 3e-3, "{}", fast[900]);
        let back = run(&OscParams { scan: -1.0, ..p }, &lib, 36.0, 1000).0;
        assert!(
            back[10] > 0.99 && (back[900] - (1.0 - 900.0 / 4800.0)).abs() < 3e-3,
            "{}",
            back[900]
        );
    }

    #[test]
    fn unison_span_offsets_voice_start_positions() {
        let lib = ramp_lib();
        let p = OscParams {
            bank: NUM_BUILTIN_SAMPLES,
            smp_loop: SampleLoop::OneShot,
            unison: 2,
            detune: 0.0,
            spread: 1.0,
            uni_span: 0.5,
            ..sample(0)
        };
        let (l, r, _) = run(&p, &lib, 36.0, 10);
        assert!(
            l[0] < 0.01 && r[0] > 0.2,
            "second voice starts half-way: {} {}",
            l[0],
            r[0]
        );
    }

    fn granular(lib_bank: usize) -> OscParams {
        OscParams {
            mode: OscMode::Granular,
            bank: lib_bank,
            level: 1.0,
            smp_loop: SampleLoop::Forward,
            ..Default::default()
        }
    }

    #[test]
    fn granular_density_and_length_set_the_grain_cloud() {
        let lib = SampleLibrary::new();
        let count = |p: &OscParams| run(p, &lib, 48.0, 24_000).2.grain_positions().count();
        let dense = count(&OscParams {
            gran_density: 100.0,
            gran_len_ms: 100.0,
            ..granular(0)
        });
        let sparse = count(&OscParams {
            gran_density: 10.0,
            gran_len_ms: 20.0,
            ..granular(0)
        });
        assert!((8..=11).contains(&dense), "{dense}");
        assert!(sparse <= 1, "{sparse}");
    }

    #[test]
    fn granular_grains_stay_in_the_sample_region() {
        let lib = ramp_lib();
        let p = OscParams {
            bank: NUM_BUILTIN_SAMPLES,
            smp_start: 0.5,
            smp_end: 0.6,
            gran_rand: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
            gran_density: 200.0,
            ..granular(0)
        };
        let wt = WavetableLibrary::new();
        let mut rng = Rng::new(3);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        let mut seen = 0;
        for _ in 0..24_000 {
            osc.process_sample(
                &p,
                midi_to_hz(48.0),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                &wt,
                &lib,
                SR,
                &mut rng,
            );
            for g in osc.grain_positions() {
                assert!((0.5..=0.6 + 1e-3).contains(&g), "{g}");
                seen += 1;
            }
            assert!((0.5..=0.6).contains(&osc.playhead));
        }
        assert!(seen > 1000);
    }

    #[test]
    fn granular_randomisation_and_window_shape() {
        let lib = SampleLibrary::new();
        let base = OscParams {
            gran_density: 80.0,
            ..granular(3)
        };
        let dry = run(&base, &lib, 48.0, 9600).0;
        for k in 0..NUM_GRAIN_RAND {
            let mut r = [0.0; NUM_GRAIN_RAND];
            r[k] = 1.0;
            let wet = run(&OscParams { gran_rand: r, ..base }, &lib, 48.0, 9600).0;
            assert!(rel_diff(&dry, &wet) > 0.05, "rand {k} has no effect");
        }
        let exp = run(&OscParams { gran_window: 8, ..base }, &lib, 48.0, 9600).0;
        assert!(rel_diff(&dry, &exp) > 0.05);
        let pan = run(
            &OscParams {
                gran_rand: [0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                ..base
            },
            &lib,
            48.0,
            9600,
        );
        assert!(rel_diff(&pan.0, &pan.1) > 0.05);
    }

    #[test]
    fn granular_manual_mode_follows_the_position_knob() {
        let lib = ramp_lib();
        let p = OscParams {
            bank: NUM_BUILTIN_SAMPLES,
            smp_loop: SampleLoop::Scan,
            wt_pos: 0.7,
            ..granular(0)
        };
        let (_, _, osc) = run(&p, &lib, 48.0, 4800);
        assert!((osc.playhead - 0.7).abs() < 1e-6);
        assert!(osc.grain_positions().all(|g| (0.69..0.75).contains(&g)));
    }

    fn spectral(bank: usize) -> OscParams {
        OscParams {
            mode: OscMode::Spectral,
            bank,
            level: 1.0,
            phase_rand: 0.0,
            ..Default::default()
        }
    }

    #[test]
    fn spectral_resynthesis_plays_at_the_note_pitch() {
        let out = mono(&spectral(3), 48.0, 9600);
        let f0 = midi_to_hz(48.0);
        assert!(tone(&out[4800..], f0) > 0.1, "fundamental {}", tone(&out[4800..], f0));
        assert!(tone(&out[4800..], f0 * 1.5) < 0.1 * tone(&out[4800..], f0));
        assert!(out.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    }

    #[test]
    fn spectral_cut_filters_and_mix_blends() {
        let f0 = midi_to_hz(48.0);
        let open = mono(&spectral(3), 48.0, 9600);
        let lp = OscParams {
            spec_cut: 0.3,
            ..spectral(3)
        };
        let cut = mono(&lp, 48.0, 9600);
        assert!(tone(&cut[4800..], f0 * 6.0) < 0.1 * tone(&open[4800..], f0 * 6.0));
        let dry = mono(&OscParams { spec_mix: 0.0, ..lp }, 48.0, 9600);
        assert!(rel_diff(&dry, &open) < 1e-5);
        let hp = mono(
            &OscParams {
                spec_filter: 1,
                spec_cut: 0.5,
                ..spectral(3)
            },
            48.0,
            9600,
        );
        assert!(tone(&hp[4800..], f0) < 0.1 * tone(&open[4800..], f0));
    }

    #[test]
    fn spectral_scan_moves_through_the_sample() {
        let mut lib = SampleLibrary::new();
        let len = 48_000;
        let data: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / len as f32;
                let h = if i < len / 2 { 1.0 } else { 3.0 };
                0.8 * (TAU * 100.0 * h * t).sin()
            })
            .collect();
        lib.set_user(0, &data, 100.0);
        let f0 = midi_to_hz(48.0);
        let p = OscParams {
            bank: NUM_BUILTIN_SAMPLES,
            smp_loop: SampleLoop::OneShot,
            ..spectral(0)
        };
        let out = run(&p, &lib, 48.0, 40_000).0;
        let early = &out[2400..9600];
        let late = &out[30_000..37_200];
        assert!(tone(early, f0) > 5.0 * tone(early, f0 * 3.0));
        assert!(tone(late, f0 * 3.0) > 5.0 * tone(late, f0));
        let manual = OscParams {
            smp_loop: SampleLoop::Scan,
            wt_pos: 0.9,
            ..p
        };
        let m = run(&manual, &lib, 48.0, 9600).0;
        assert!(tone(&m[2400..], f0 * 3.0) > 5.0 * tone(&m[2400..], f0));
        let slow = run(&OscParams { scan: 0.25, ..p }, &lib, 48.0, 40_000).0;
        assert!(tone(&slow[30_000..37_200], f0) > 5.0 * tone(&slow[30_000..37_200], f0 * 3.0));
    }

    #[test]
    fn spectral_unison_and_warps() {
        let p = OscParams {
            unison: 3,
            detune: 0.5,
            spread: 1.0,
            ..spectral(0)
        };
        let (l, r, _) = run(&p, &SampleLibrary::new(), 48.0, 9600);
        assert!(rel_diff(&l, &r) > 0.05);
        let dry = mono(&spectral(0), 48.0, 9600);
        for mode in [
            WarpMode::BendPlus,
            WarpMode::SoftClip,
            WarpMode::Sync,
            WarpMode::OddEven,
        ] {
            let wet = mono(
                &OscParams {
                    warp1_mode: mode,
                    warp1_amt: 0.8,
                    ..spectral(0)
                },
                48.0,
                9600,
            );
            assert!(rel_diff(&dry, &wet) > 0.05, "{mode:?}");
        }
    }

    #[test]
    fn telemetry_reports_playhead_and_grains_of_the_newest_voice() {
        let mut e = crate::BassSynthEngine::new(SR);
        e.set_param(101, 2.0);
        e.set_param(2202, 2.0);
        e.set_param(2508, 120.0);
        e.note_on(48, 1.0);
        let (mut l, mut r) = (vec![0.0; 2048], vec![0.0; 2048]);
        e.process_block(&mut l, &mut r);
        e.process_block(&mut l, &mut r);
        let mut t = vec![0.0; crate::TELEMETRY_LEN];
        e.write_telemetry(&mut t);
        let b = crate::OSC_TELE_BASE;
        assert!(t[b] > 0.0 && t[b] < 1.0, "{}", t[b]);
        assert_eq!(t[b + 1], -1.0, "OSC B is off");
        assert!(
            t[b + 3..b + 3 + crate::OSC_TELE_GRAINS]
                .iter()
                .filter(|g| **g >= 0.0)
                .count()
                >= 2
        );
    }

    #[test]
    fn source_view_has_waveform_and_spectrogram() {
        let lib = SampleLibrary::new();
        let mut w = vec![0.0; 256];
        lib.view(1, 0, &mut w);
        assert!(w.chunks(2).all(|p| p[0] <= p[1]) && w.iter().any(|v| *v > 0.5));
        let mut sp = vec![0.0; SPEC_VIEW_COLS * SPEC_VIEW_ROWS];
        lib.view(3, 1, &mut sp);
        assert!(sp.iter().any(|v| *v > 0.1));
        assert!(sp[0] > sp[(SPEC_VIEW_COLS - 1) * SPEC_VIEW_ROWS], "the pluck decays");
    }

    #[test]
    fn oscillator_panel_params_round_trip_and_default_for_old_patches() {
        let mut a = crate::BassSynthEngine::new(SR);
        for o in 0..3u32 {
            let b = 2500 + o * 20;
            let vals = [
                -1.5, 2.0, 7.0, 0.3, 0.4, 0.5, 0.6, 0.7, 55.0, 250.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 4.0, 0.25, 3.0, 0.5,
            ];
            for (k, v) in vals.iter().enumerate() {
                a.set_param(b + k as u32, *v);
            }
        }
        let text = a.export_patch();
        let mut b = crate::BassSynthEngine::new(SR);
        assert!(b.import_patch(&text));
        for id in 2500..2560u32 {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        assert_eq!(b.params.osc_params[1].gran_rand[5], 0.6);
        let mut old = crate::BassSynthEngine::new(SR);
        assert!(old.import_patch("BSP8\n101=2\n"));
        let o = old.params.osc_params[0];
        assert_eq!(
            (o.scan, o.uni_mode, o.uni_range, o.spec_mix, o.gran_window),
            (1.0, 0, 2.0, 1.0, 0)
        );
        assert_eq!(WarpMode::from_u8(15), WarpMode::Wavefold);
    }

    #[test]
    fn cycle_preview_matches_the_rendered_cycle_through_sync_and_hard_clip() {
        let lib = WavetableLibrary::new();
        for (m1, a1, m2, a2, pos) in [
            (WarpMode::Sync, 0.4, WarpMode::HardClip, 0.3, SAW),
            (WarpMode::Mirror, 0.7, WarpMode::Off, 0.0, SQUARE),
            (WarpMode::Flip, 0.4, WarpMode::Pwm, 0.5, 0.0),
            (WarpMode::Off, 0.0, WarpMode::Off, 0.0, 0.3),
        ] {
            let p = OscParams {
                warp1_mode: m1,
                warp1_amt: a1,
                warp2_mode: m2,
                warp2_amt: a2,
                ..shape(pos)
            };
            let mut view = vec![0.0_f32; 480];
            cycle_preview(&p, &lib, &mut view);
            let out = render_hz(&p, LOW_HZ, 480 * 4, true);
            // One centred voice at full level comes out at the cycle's own level
            let cycle = &out[480 * 3..];
            assert!(
                rel_diff(&view, cycle) < 1e-2,
                "{m1:?} / {m2:?}: {}",
                rel_diff(&view, cycle)
            );
        }
        // Not the raw frame: the warps show
        let mut raw = vec![0.0_f32; 480];
        let mut warped = vec![0.0_f32; 480];
        cycle_preview(&shape(SAW), &lib, &mut raw);
        cycle_preview(
            &OscParams {
                warp1_mode: WarpMode::Sync,
                warp1_amt: 0.5,
                ..shape(SAW)
            },
            &lib,
            &mut warped,
        );
        assert!(rel_diff(&raw, &warped) > 0.2);
    }

    #[test]
    fn warp_var_reaches_each_oscillator_and_old_patches_play_hard_sync() {
        let mut a = crate::BassSynthEngine::new(SR);
        for o in 0..3u32 {
            a.set_param(1816 + o, 0.2 + 0.3 * o as f32);
        }
        assert_eq!(a.params.osc_params[2].sync_var, 0.8);
        a.set_param(1816, 3.0);
        assert_eq!(a.get_param(1816), 1.0, "clamped to its range");
        let text = a.export_patch();
        let mut b = crate::BassSynthEngine::new(SR);
        assert!(b.import_patch(&text));
        for id in 1816..=1818u32 {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        assert!(b.import_patch("BSP8\n101=0\n"));
        assert!(b.params.osc_params.iter().all(|o| o.sync_var == 0.0));
    }
}

#[cfg(test)]
mod sub_tests {
    use super::*;
    use crate::wavetable::quality_tests::off_harmonic_db_below;

    #[test]
    fn sub_saw_is_band_limited() {
        const N: usize = 32_768;
        let p = SubParams {
            shape: SubShape::Saw,
            octave: 0,
            level: 1.0,
            ..Default::default()
        };
        for hz in [220.0_f32, 880.0] {
            let mut st = SubState::default();
            st.note_on();
            let out: Vec<f32> = (0..N).map(|_| st.process_sample(&p, hz, 0.0, 48_000.0).0).collect();
            let off = off_harmonic_db_below(&out, hz as f64 * N as f64 / 48_000.0, N * 18 / 48);
            assert!(off < -36.0, "{hz} Hz: aliases at {off} dB");
        }
    }
}

#[cfg(test)]
mod noise_tests {
    use super::*;

    fn noise(color: f32, pan: f32, n: usize) -> Vec<(f32, f32)> {
        let p = NoiseParams {
            enabled: true,
            kind: NoiseType::White,
            level: 1.0,
            pitch: 0.5,
            color,
            pan,
            one_shot: false,
            route: OscRoute::MainFx,
        };
        let mut st = NoiseState::default();
        let mut rng = Rng::new(3);
        let none = NoiseSample::default();
        (0..n)
            .map(|_| st.process_sample(&p, &none, 48_000.0, &mut rng))
            .collect()
    }

    fn sample_params(one_shot: bool, pitch: f32) -> NoiseParams {
        NoiseParams {
            enabled: true,
            kind: NoiseType::from_u8(4),
            level: 1.0,
            pitch,
            color: 0.5,
            pan: 0.0,
            one_shot,
            route: OscRoute::MainFx,
        }
    }

    #[test]
    fn sample_noise_plays_its_audio_at_the_recorded_speed() {
        let ramp: Vec<f32> = (0..100).map(|i| i as f32 / 100.0).collect();
        let smp = NoiseSample {
            left: ramp.clone(),
            right: ramp.iter().map(|v| -v).collect(),
            rate: 48_000.0,
        };
        let mut st = NoiseState::default();
        let mut rng = Rng::new(1);
        st.note_on();
        let p = sample_params(true, 0.5);
        let out: Vec<(f32, f32)> = (0..120)
            .map(|_| st.process_sample(&p, &smp, 48_000.0, &mut rng))
            .collect();
        for i in 1..98 {
            assert!((out[i].0 - ramp[i]).abs() < 1e-5, "{} {}", i, out[i].0);
            assert!((out[i].1 + ramp[i]).abs() < 1e-5);
        }
        assert!(out[110] == (0.0, 0.0), "one-shot stops at the end");
        // double speed at 75 %
        st.note_on();
        let fast = sample_params(true, 0.75);
        let out: Vec<(f32, f32)> = (0..10)
            .map(|_| st.process_sample(&fast, &smp, 48_000.0, &mut rng))
            .collect();
        assert!((out[5].0 - ramp[10]).abs() < 1e-5);
    }

    #[test]
    fn looped_sample_noise_wraps_and_empty_is_silent() {
        let smp = NoiseSample {
            left: vec![0.5; 64],
            right: Vec::new(),
            rate: 44_100.0,
        };
        let mut st = NoiseState::default();
        let mut rng = Rng::new(9);
        st.note_on();
        let p = sample_params(false, 0.5);
        for _ in 0..1000 {
            let (l, r) = st.process_sample(&p, &smp, 48_000.0, &mut rng);
            assert!((l - 0.5).abs() < 1e-5 && (r - 0.5).abs() < 1e-5);
        }
        let mut st = NoiseState::default();
        st.note_on();
        assert_eq!(
            st.process_sample(&p, &NoiseSample::default(), 48_000.0, &mut rng),
            (0.0, 0.0)
        );
    }

    fn crossings(v: &[(f32, f32)]) -> usize {
        v.windows(2).filter(|w| w[0].0.signum() != w[1].0.signum()).count()
    }

    fn energy(v: &[(f32, f32)], ch: usize) -> f32 {
        v.iter().map(|x| if ch == 0 { x.0.abs() } else { x.1.abs() }).sum()
    }

    #[test]
    fn color_tilts_dark_through_flat_to_bright() {
        let dark = noise(0.0, 0.0, 20_000);
        let flat = noise(0.5, 0.0, 20_000);
        let bright = noise(1.0, 0.0, 20_000);
        assert!(
            crossings(&bright) > crossings(&flat) && crossings(&flat) > crossings(&dark),
            "{} {} {}",
            crossings(&dark),
            crossings(&flat),
            crossings(&bright)
        );
    }

    /// `n` samples of `kind` noise at `sample_rate`, left channel.
    fn noise_at(kind: NoiseType, color: f32, sample_rate: f32, n: usize) -> Vec<f32> {
        let p = NoiseParams {
            enabled: true,
            kind,
            level: 1.0,
            pitch: 1.0,
            color,
            pan: 0.0,
            one_shot: false,
            route: OscRoute::MainFx,
        };
        let mut st = NoiseState::default();
        let mut rng = Rng::new(3);
        let none = NoiseSample::default();
        (0..n)
            .map(|_| st.process_sample(&p, &none, sample_rate, &mut rng).0)
            .collect()
    }

    /// Averaged Hann-windowed power at `hz` over 4096-sample segments, in dB.
    fn band_db(x: &[f32], sample_rate: f32, hz: f32) -> f64 {
        const SEG: usize = 4096;
        let mut acc = 0.0_f64;
        for c in x.chunks_exact(SEG) {
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (i, v) in c.iter().enumerate() {
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / SEG as f64).cos();
                let a = std::f64::consts::TAU * hz as f64 * i as f64 / sample_rate as f64;
                re += *v as f64 * w * a.cos();
                im += *v as f64 * w * a.sin();
            }
            acc += re * re + im * im;
        }
        10.0 * (acc / (x.len() / SEG) as f64).log10()
    }

    #[test]
    fn color_pivot_holds_at_any_sample_rate() {
        for color in [0.0, 1.0] {
            let tilt: Vec<f64> = [44_100.0, 48_000.0, 96_000.0]
                .iter()
                .map(|&sr| {
                    let x = noise_at(NoiseType::White, color, sr, 1 << 19);
                    band_db(&x, sr, 300.0) - band_db(&x, sr, 4800.0)
                })
                .collect();
            let lo = tilt.iter().cloned().fold(f64::MAX, f64::min);
            let hi = tilt.iter().cloned().fold(f64::MIN, f64::max);
            assert!(hi - lo < 2.5, "color {color}: 300 Hz against 4.8 kHz {tilt:?} dB");
        }
    }

    #[test]
    fn pink_noise_falls_three_db_an_octave() {
        for sr in [48_000.0, 96_000.0] {
            let x = noise_at(NoiseType::Pink, 0.5, sr, 1 << 19);
            let b: Vec<f64> = [100.0, 400.0, 1600.0, 6400.0]
                .iter()
                .map(|&f| band_db(&x, sr, f))
                .collect();
            let overall = (b[3] - b[0]) / 6.0;
            assert!(
                (-3.4..-2.6).contains(&overall),
                "{sr}: {overall} dB/octave, bands {b:?}"
            );
            for w in b.windows(2) {
                let slope = (w[1] - w[0]) / 2.0;
                assert!((-3.8..-2.2).contains(&slope), "{sr}: {slope} dB/octave, bands {b:?}");
            }
        }
    }

    #[test]
    fn brown_noise_falls_six_db_an_octave_at_the_pink_level() {
        for sr in [48_000.0, 96_000.0] {
            let x = noise_at(NoiseType::Brown, 0.5, sr, 1 << 19);
            let b: Vec<f64> = [100.0, 400.0, 1600.0].iter().map(|&f| band_db(&x, sr, f)).collect();
            for w in b.windows(2) {
                let slope = (w[1] - w[0]) / 2.0;
                assert!((-6.6..-5.4).contains(&slope), "{sr}: {slope} dB/octave, bands {b:?}");
            }
            let rms = |v: &[f32]| (v.iter().map(|s| s * s).sum::<f32>() / v.len() as f32).sqrt();
            let pink = noise_at(NoiseType::Pink, 0.5, sr, 1 << 19);
            let db = 20.0 * (rms(&x) / rms(&pink)).log10();
            assert!(db.abs() < 1.5, "{sr}: brown sits {db} dB from pink");
        }
        assert_eq!(NoiseType::from_u8(5), NoiseType::Brown);
    }

    #[test]
    fn pan_places_the_noise_across_the_stereo_field() {
        let left = noise(0.5, -1.0, 2_000);
        let centre = noise(0.5, 0.0, 2_000);
        let right = noise(0.5, 1.0, 2_000);
        assert!(
            energy(&left, 1) < energy(&left, 0) * 1e-4 && energy(&left, 0) > 0.0,
            "hard left"
        );
        assert!(
            energy(&right, 0) < energy(&right, 1) * 1e-4 && energy(&right, 1) > 0.0,
            "hard right"
        );
        let (cl, cr) = (energy(&centre, 0), energy(&centre, 1));
        assert!((cl - cr).abs() <= cl.max(cr) * 1e-4, "centre is even: {cl} {cr}");
    }
}

#[cfg(test)]
mod cross_mod_tests {
    use crate::BassSynthEngine;

    /// OSC A with WARP 1 FM from B at full depth, OSC B set by `b`, one held note.
    fn fm_a_from_b(b: &[(u32, f32)]) -> Vec<f32> {
        let mut e = BassSynthEngine::new(48_000.0);
        e.init_patch();
        for &(id, v) in [(113, 11.0), (114, 1.0), (120, 1.0)].iter().chain(b) {
            e.set_param(id, v);
        }
        e.note_on(40, 1.0);
        let (mut l, mut r) = ([0.0_f32; 256], [0.0_f32; 256]);
        let mut out = Vec::new();
        for _ in 0..24 {
            e.process_block(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        out
    }

    fn diff(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
    }

    #[test]
    fn a_silent_partner_still_modulates() {
        let heard_off = fm_a_from_b(&[(138, 1.0), (139, 5.0)]);
        let level_zero = fm_a_from_b(&[(138, 0.0)]);
        let disabled = fm_a_from_b(&[(120, 0.0)]);
        assert!(level_zero.iter().any(|x| x.abs() > 1e-3));
        assert!(
            diff(&level_zero, &heard_off) < 1e-6,
            "B's LEVEL does not change what A reads: {}",
            diff(&level_zero, &heard_off)
        );
        assert!(diff(&level_zero, &disabled) > 1e-2, "B at LEVEL 0 still drives A's FM");
    }

    #[test]
    fn the_partner_tap_is_before_pan() {
        let left = fm_a_from_b(&[(137, -1.0), (139, 5.0)]);
        let right = fm_a_from_b(&[(137, 1.0), (139, 5.0)]);
        assert!(diff(&left, &right) < 1e-6, "B's PAN does not change what A reads");
    }

    #[test]
    fn b_is_tapped_for_a_and_c_and_a_for_b() {
        let mut p = BassSynthEngine::new(48_000.0).params.osc_params;
        for o in &mut p {
            o.enabled = true;
        }
        assert_eq!(super::cross_mod_taps(&p), [false; 3]);
        p[2].warp2_mode = super::WarpMode::RmFromOther;
        assert_eq!(super::cross_mod_taps(&p), [false, true, false]);
        p[1].warp1_mode = super::WarpMode::PdFromOther;
        assert_eq!(super::cross_mod_taps(&p), [true, true, false]);
        p[1].enabled = false;
        assert_eq!(super::cross_mod_taps(&p), [false, true, false]);
    }
}

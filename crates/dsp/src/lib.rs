//! Pure-Rust Bass Synthesizer + Dynamic EQ.
//! Zero unsafe code, zero heap allocations inside `process_block`.

#![forbid(unsafe_code)]

pub mod arp;
pub mod arp_graph;
pub mod audition;
pub mod clip;
pub mod clip_rec;
pub mod keyboard;
pub mod miditools;
#[rustfmt::skip]
pub mod factory_arps;
#[rustfmt::skip]
pub mod factory_clips;
pub mod dynamic_eq;
pub mod envelope;
#[rustfmt::skip]
pub mod factory_filter;
#[rustfmt::skip]
pub mod factory_fx;
pub mod filter;
pub mod fx;
pub mod fx_rack;
#[rustfmt::skip]
pub mod factory_lfo;
pub mod asset_ref;
pub mod curve_edit;
pub mod key_curves;
pub mod knob;
pub mod layout;
pub mod lfo_edit;
pub mod math;
pub mod matrix;
pub mod mix_route;
pub mod mixer;
pub mod mod_dest;
pub mod mod_link;
pub mod modulation;
pub mod multisample;
pub mod notice;
pub mod osc;
pub mod osc_opts;
pub mod osc_panel;
pub mod osc_source;
pub mod osc_view;
pub mod param_meta;
pub mod params;
pub mod patch;
pub mod phone_nav;
pub mod transfer;
#[rustfmt::skip]
pub mod presets;
pub mod capture;
pub mod conv_host;
pub mod history;
pub mod preview;
pub mod resample;
pub mod roll;
pub mod sample_play;
pub mod sample_read;
pub mod seq_rack;
pub mod seqapply;
pub mod seqbank;
pub mod seqlog;
pub mod sidechain;
pub mod smooth;
pub mod spectral;
pub mod telemetry;
pub mod tool_table;
pub mod tuning;
pub mod ui_law;
pub mod wavetable;
pub mod wt_doc;
#[rustfmt::skip]
pub mod dest_groups;
#[rustfmt::skip]
pub mod labels;
#[rustfmt::skip]
pub mod param_ids;

pub mod live_state;
pub mod midi_map;

#[cfg(test)]
mod audit_engine_tests;
#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod eq_mod_tests;
#[cfg(test)]
mod fx_mod_tests;
#[cfg(test)]
mod lfo_mode_tests;
#[cfg(test)]
mod matrix_tests;
#[cfg(test)]
mod measure;
#[cfg(test)]
mod mod_audit_tests;
#[cfg(test)]
mod multisample_tests;
#[cfg(test)]
mod proof_osc_tests;
#[cfg(test)]
mod proof_param_tests;
#[cfg(test)]
mod proof_rig;
#[cfg(test)]
mod proof_source_tests;
#[cfg(test)]
mod quality_tests;
#[cfg(test)]
mod sample_quality_tests;
#[cfg(test)]
mod seq_engine_tests;
#[cfg(test)]
mod sidechain_tests;

use crate::arp::{Arp, ArpOut, ArpParams};
use crate::clip::{Clip, ClipNote, ClipOut, ClipParams};
use crate::dynamic_eq::auto_eq::SPEC_BINS;
use crate::dynamic_eq::detector::{DetectorMode, TransferShape};
use crate::dynamic_eq::filters::EqFilterType;
use crate::dynamic_eq::{eq_mod_spec, EqModSpec, EQ_MOD_SOURCES};
use crate::dynamic_eq::{BandChannel, DynamicEq, EqModMode, EqModTarget, NUM_EQ_BANDS, NUM_EQ_MODS};
use crate::filter::{FilterExtra, StereoSynthFilter, SynthFilterParams, SynthFilterType};
#[cfg(test)]
use crate::fx::FX_MODULES;
use crate::fx::{fx_mod_spec, fx_switch_spec, FxModSpec, FxParams, FxRack, FxSwitch};
use crate::math::{flush_denormal, midi_to_hz, sanitize, Rng};
use crate::matrix::{ModCurve, RowRt, SlotCurves};
use crate::modulation::{
    is_mod_dest, EnvParams, EnvState, LfoGraph, LfoMode, LfoParams, LfoState, LfoTrig, ModSlot, ModSource, ModTargets,
    SourceKind, LFO_CUSTOM_POINTS, NUM_ENVS, NUM_FOLLOW_SOURCES, NUM_LFOS, NUM_MACROS, NUM_MOD_SLOTS,
};
use crate::osc::{
    NoiseParams, NoiseSample, NoiseState, NoiseType, OscMode, OscParams, OscRoute, OscState, SampleLibrary, SubParams,
    SubShape, SubState, WarpMode,
};
use crate::presets::load_preset;
use crate::smooth::{Ramp, Smoother};
use crate::wavetable::WavetableLibrary;
#[cfg(test)]
use std::f32::consts::TAU;

pub const MAX_VOICES: usize = 16;
pub const DEFAULT_POLY: usize = 8;
/// Velocity sensitivity of the amp for presets and patches that do not set one.
pub const LEGACY_VELO_AMP: f32 = 0.55;
pub const SCOPE_LEN: usize = 128;
pub const TELEMETRY_LEN: usize = 904;
/// Oscillator playheads (3) then up to `OSC_TELE_GRAINS` grain positions per oscillator.
pub const OSC_TELE_BASE: usize = 832;
pub const OSC_TELE_GRAINS: usize = 8;
pub const CLIP_STEPS: usize = 32;
/// Pattern index that plays the editable clip instead of a factory pattern.
pub const CLIP_PATTERN_INDEX: usize = 4;
/// Time constant smoothing matrix values into FX params (voice handoffs, stepped sources).
const FX_MOD_SMOOTH_S: f32 = 0.002;
/// Time constant of the macro, mod wheel, aftertouch and pitch bend sources.
const CTL_SMOOTH_S: f32 = 0.005;
pub const DEFAULT_MASTER_GAIN: f32 = 0.78;
pub const MAX_GLIDE_MS: f32 = 1500.0;
/// Ramp a moved knob takes to its new value: it spans a few audio blocks, so automation stepped once
/// per block comes out as one slope, and is still short enough to feel immediate.
pub const KNOB_SMOOTH_S: f32 = 0.010;
/// Fastest full-scale move of a voice's amp gain. 0.5 ms is the longest ramp that leaves the 1 ms Init
/// attack as it is (its squared law peaks at 2 / ms), so only near-instant segments are reshaped.
pub const ANTI_CLICK_S: f32 = 0.0005;
/// Amp gain under which a voice whose envelope has ended is dropped (-100 dB).
const AMP_SLEW_END: f32 = 1e-5;
/// Fade of a stolen voice under the note that takes its slot.
pub const STEAL_FADE_S: f32 = 0.004;
const STEAL_TAILS: usize = 8;
/// Fade of the sounding state under the sound that replaces it.
pub const SWITCH_FADE_S: f32 = 0.005;
const SWITCH_TAIL_MAX: usize = 1024;
/// DC servo round the output stage: crossover of its integrator, and the three poles smoothing what it
/// reads. Together they null DC within about a second while 20 Hz passes within 0.2 % and 0.1 degree.
const DC_SERVO_HZ: f64 = 1.5;
const DC_SERVO_POLE_HZ: f64 = 6.0;

/// Smoothed knobs, as indices into the engine's smoother bank.
const KS_MASTER: usize = 0;
/// Per oscillator: level, pan, wavetable position, warp 1 and 2 amounts, detune, blend, fine.
const KS_OSC: usize = 1;
const OSC_KS: usize = 8;
/// Level, pan.
const KS_SUB: usize = KS_OSC + 3 * OSC_KS;
const KS_NOISE: usize = KS_SUB + 2;
/// Per filter: cutoff, resonance, drive, mix, VAR, pan.
const KS_FILT: usize = KS_NOISE + 2;
const FILT_KS: usize = 6;
const KS_SUSTAIN: usize = KS_FILT + 2 * FILT_KS;
const KS_MIX: usize = KS_SUSTAIN + NUM_ENVS;
const KS_FX: usize = KS_MIX + mixer::MIX_GAIN_COUNT;
/// FX knobs by param id (`fx::SMOOTHED_KNOBS`); the module levels follow them.
const FX_KNOBS: &[u32] = &fx::SMOOTHED_KNOBS;
const KS_FX_N: usize = FX_KNOBS.len() + fx::FX_MODULES;
const KS_COUNT: usize = KS_FX + KS_FX_N;

fn fx_knob_id(i: usize) -> u32 {
    if i < FX_KNOBS.len() {
        FX_KNOBS[i]
    } else {
        2000 + (fx::X2_LEVEL + i - FX_KNOBS.len()) as u32
    }
}

/// Writes the smoothed knob values over the per-block copies the voices read.
#[allow(clippy::too_many_arguments)]
#[inline]
fn spread_knobs(
    k: &[f32; KS_COUNT],
    osc: &mut [OscParams; 3],
    sub: &mut SubParams,
    noise: &mut NoiseParams,
    f1: &mut SynthFilterParams,
    f2: &mut SynthFilterParams,
    f_ex: &mut [FilterExtra; 2],
    env: &mut [EnvParams; NUM_ENVS],
    mix: &mut mixer::MixGains,
) {
    for (i, o) in osc.iter_mut().enumerate() {
        let k = &k[KS_OSC + OSC_KS * i..][..OSC_KS];
        o.level = k[0];
        o.pan = k[1];
        o.wt_pos = k[2];
        o.warp1_amt = k[3];
        o.warp2_amt = k[4];
        o.detune = k[5];
        o.blend = k[6];
        o.fine_cents = k[7];
    }
    sub.level = k[KS_SUB];
    sub.pan = k[KS_SUB + 1];
    noise.level = k[KS_NOISE];
    noise.pan = k[KS_NOISE + 1];
    for (i, (f, ex)) in [f1, f2].into_iter().zip(f_ex.iter_mut()).enumerate() {
        let k = &k[KS_FILT + FILT_KS * i..][..FILT_KS];
        f.cutoff_hz = k[0];
        f.resonance = k[1];
        f.drive = k[2];
        f.mix = k[3];
        f.fat = k[4];
        ex.pan = k[5];
    }
    for (i, e) in env.iter_mut().enumerate() {
        e.sustain = k[KS_SUSTAIN + i];
    }
    *mix = mixer::MixGains::from_slice(&k[KS_MIX..KS_MIX + mixer::MIX_GAIN_COUNT]);
}

/// One sample of the DC servo: `c` is taken off the input of the output stage and integrates the
/// smoothed output `y`, so the output mean is driven to zero whatever made it, the stage included.
#[inline(always)]
fn dc_servo(lp: &mut [f64; 3], c: &mut f64, y: f32, a: f64, k: f64) {
    let mut x = y as f64;
    for s in lp.iter_mut() {
        let n = *s + a * (x - *s);
        *s = if n.abs() < 1e-30 { 0.0 } else { n };
        x = *s;
    }
    let n = *c + k * x;
    *c = if n.abs() < 1e-20 { 0.0 } else { n.clamp(-4.0, 4.0) };
}

/// Everything a matrix slot can read, all in 0..1 (pitch bend centred on 0.5).
#[derive(Clone, Copy)]
struct SourceCtx<'a> {
    envs: &'a [f32; NUM_ENVS],
    lfos: &'a [f32; NUM_LFOS],
    lfos_y: &'a [f32; NUM_LFOS],
    macros: &'a [f32; NUM_MACROS],
    velocity: f32,
    note_norm: f32,
    mod_wheel: f32,
    aftertouch: f32,
    pitch_bend: f32,
    note_rand: [f32; 2],
    rand_seed: u32,
    note_alt: f32,
    release_velocity: f32,
    active_voices: f32,
    eq: &'a [f32; EQ_MOD_SOURCES],
    poly_at: f32,
    note_expr: [f32; 2],
    voice_index: f32,
    follow: [f32; NUM_FOLLOW_SOURCES],
    /// Seconds since this voice's note-on (slot DELAY), and seconds per beat for a BPM-synced delay.
    since_on: f32,
    beat_s: f32,
}

#[inline(always)]
fn hash_unit(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / 16_777_216.0
}

#[inline(always)]
fn source_value(src: ModSource, c: &SourceCtx, key: u8) -> f32 {
    match src.kind() {
        SourceKind::None => 0.0,
        SourceKind::Env(i) => c.envs[i],
        SourceKind::Lfo(i) => c.lfos[i],
        SourceKind::LfoY(i) => c.lfos_y[i],
        SourceKind::Macro(i) => c.macros[i],
        SourceKind::Velocity => c.velocity,
        SourceKind::NotePitch => c.note_norm,
        SourceKind::ModWheel => c.mod_wheel,
        SourceKind::Aftertouch => c.aftertouch,
        SourceKind::PitchBend => c.pitch_bend,
        SourceKind::NoteOnRand(i) => c.note_rand[i],
        SourceKind::NoteOnRandDiscrete => hash_unit(c.rand_seed.wrapping_add(key as u32 * 7919 + 3)),
        SourceKind::NoteOnAlt(i) => {
            if i == 0 {
                c.note_alt
            } else {
                1.0 - c.note_alt
            }
        }
        SourceKind::ReleaseVelocity => c.release_velocity,
        SourceKind::Fixed => 1.0,
        SourceKind::ActiveVoices => c.active_voices,
        SourceKind::Eq(i) => c.eq[i],
        SourceKind::PolyAftertouch => c.poly_at,
        SourceKind::NoteExpr(i) => c.note_expr[i],
        SourceKind::VoiceIndex => c.voice_index,
        SourceKind::Follow(i) => c.follow[i],
    }
}

/// Macros after macro-to-macro slots. Each pass reads the previous one, starting from `base`, so a
/// chain resolves whatever the slot order and a loop is cut after NUM_MACROS passes.
#[allow(clippy::too_many_arguments)]
fn resolve_macros(
    slots: &[ModSlot; NUM_MOD_SLOTS],
    mac: &[u8],
    base: &[f32; NUM_MACROS],
    c: &SourceCtx,
    curves: &[SlotCurves; NUM_MOD_SLOTS],
    rts: &[RowRt; NUM_MOD_SLOTS],
    slew: &mut [[f32; 2]; NUM_MOD_SLOTS],
    dt: f32,
    live: Option<&mut [f32; NUM_MOD_SLOTS]>,
) -> [f32; NUM_MACROS] {
    let mut cur = *base;
    let mut st = [[0.0_f32; 2]; NUM_MOD_SLOTS];
    let mut vals = [0.0_f32; NUM_MOD_SLOTS];
    for _ in 0..NUM_MACROS {
        let pass = SourceCtx { macros: &cur, ..*c };
        let mut next = *base;
        for (k, &si) in mac.iter().enumerate() {
            let si = si as usize;
            let slot = &slots[si];
            st[k] = slew[si];
            vals[k] = slot_value(slot, &rts[si], &pass, &curves[si], &mut st[k], dt);
            next[(slot.dest - 10) as usize] += vals[k];
        }
        for m in &mut next {
            *m = m.clamp(0.0, 1.0);
        }
        if next == cur {
            break;
        }
        cur = next;
    }
    for (k, &si) in mac.iter().enumerate() {
        slew[si as usize] = st[k];
    }
    if let Some(live) = live {
        for (k, &si) in mac.iter().enumerate() {
            live[si as usize] = vals[k];
        }
    }
    cur
}

/// Sources with one value for the whole engine, readable with no voice sounding.
fn global_source(src: ModSource, lfos: &[LfoParams; NUM_LFOS], macro_glob: &[bool; NUM_MACROS]) -> bool {
    match src.kind() {
        SourceKind::None
        | SourceKind::ModWheel
        | SourceKind::Aftertouch
        | SourceKind::PitchBend
        | SourceKind::Fixed
        | SourceKind::Eq(_) => true,
        SourceKind::Macro(i) => macro_glob[i],
        SourceKind::Lfo(i) | SourceKind::LfoY(i) => lfos[i].mono,
        _ => false,
    }
}

impl BassSynthEngine {
    /// Per slot: it reads only engine-wide sources, so it has a value with no voice sounding.
    pub(crate) fn global_slots(&self) -> [bool; NUM_MOD_SLOTS] {
        let mut macro_glob = [true; NUM_MACROS];
        for _ in 0..NUM_MACROS {
            let mut changed = false;
            let mac = self
                .mod_slots
                .iter()
                .filter(|s| !s.bypass && (10..=17).contains(&s.dest) && s.source != ModSource::None);
            for slot in mac {
                let d = (slot.dest - 10) as usize;
                if macro_glob[d]
                    && !(global_source(slot.source, &self.lfo_params, &macro_glob)
                        && global_source(slot.aux, &self.lfo_params, &macro_glob))
                {
                    macro_glob[d] = false;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        core::array::from_fn(|i| {
            let slot = &self.mod_slots[i];
            global_source(slot.source, &self.lfo_params, &macro_glob)
                && global_source(slot.aux, &self.lfo_params, &macro_glob)
        })
    }
}

/// Dynamic EQ destinations applied through the per-sample shift / band offsets.
fn is_eq_voice_dest(id: u32) -> bool {
    id == 402 || (500..=709).contains(&id) && matches!((id - 500) % 30, 2 | 3 | 8)
}

fn eq_voice_mod(mt: &mut ModTargets, id: u32, val: f32) {
    if id == 402 {
        mt.eq_shift_st += val * 48.0;
        return;
    }
    let bi = ((id - 500) / 30) as usize;
    match (id - 500) % 30 {
        2 => mt.eq_band_freq_st[bi] += val * modulation::mod_span(502),
        3 => mt.eq_band_gain_db[bi] += val * 48.0,
        _ => mt.eq_band_dyn_db[bi] += val * 48.0,
    }
}

#[inline(always)]
fn follow(x: &mut f32, target: f32, c: f32) {
    let d = target - *x;
    *x = if d.abs() < 1e-7 { target } else { *x + c * d };
}

/// Copy-on-first-write for a per-voice parameter copy: `base` is copied only when `slot` is empty,
/// i.e. when a matrix row actually moves one of its knobs.
#[inline]
fn lazy_copy<'a, T: Copy>(slot: &'a mut Option<T>, base: &T) -> &'a mut T {
    match slot {
        Some(v) => v,
        None => slot.insert(*base),
    }
}

/// Linear gain of a dB offset; exactly 1 at 0 dB.
#[cfg(test)]
fn db_gain(db: f32) -> f32 {
    if db == 0.0 {
        1.0
    } else {
        // 10^(db/20), clamped to the span a single level knob can reach
        crate::math::db_to_lin(db.clamp(-48.0, 48.0))
    }
}

#[inline(always)]
fn slot_value(slot: &ModSlot, rt: &RowRt, c: &SourceCtx, curves: &SlotCurves, slew: &mut [f32; 2], dt: f32) -> f32 {
    if c.since_on < curves[0].delay_secs(c.beat_s) {
        return 0.0;
    }
    let aux = if slot.aux != ModSource::None {
        Some(source_value(slot.aux, c, rt.key))
    } else {
        None
    };
    matrix::slot_output(slot, rt, source_value(slot.source, c, rt.key), aux, curves, slew, dt)
}

/// Glide progress 0..1 -> pitch progress; curve > 0 leaves fast and settles, < 0 the reverse.
#[inline(always)]
fn porta_shape(p: f32, curve: f32) -> f32 {
    let a = curve.abs() * 6.0;
    if a < 1e-3 {
        return p;
    }
    let norm = 1.0 / (1.0 - (-a).exp());
    if curve > 0.0 {
        (1.0 - (-a * p).exp()) * norm
    } else {
        1.0 - (1.0 - (-a * (1.0 - p)).exp()) * norm
    }
}

#[derive(Clone, Copy)]
enum FxDest {
    Cont(FxModSpec),
    Switch(FxSwitch),
}

/// Field groups of `ModTargets` a matrix row can write.
const MT_OSC_WT: u8 = 0;
const MT_OSC_W1: u8 = 1;
const MT_OSC_W2: u8 = 2;
const MT_OSC_LEVEL: u8 = 3;
const MT_OSC_PITCH: u8 = 4;
const MT_OSC_COARSE: u8 = 5;
const MT_F1_CUTOFF: u8 = 6;
const MT_F1_RES: u8 = 7;
const MT_F2_CUTOFF: u8 = 8;
const MT_F2_RES: u8 = 9;
const MT_PITCH: u8 = 10;
const MT_LFO_RATE: u8 = 11;
const MT_EQ_SHIFT: u8 = 12;
const MT_EQ_FREQ: u8 = 13;
const MT_EQ_GAIN: u8 = 14;
const MT_EQ_DYN: u8 = 15;
const MT_F_LEVEL: u8 = 16;
const MT_ARP_RATE: u8 = 17;
const MT_ARP_GATE: u8 = 18;
const MT_ARP_EXTRA: u8 = 19;
const MT_GROUPS: u8 = 20;

/// The `ModTargets` group a destination id writes, if any.
fn mt_group(id: u32) -> Option<u8> {
    Some(match id {
        4 => MT_PITCH,
        3700..=3702 => MT_OSC_COARSE,
        100..=159 => match (id - 100) % 20 {
            3..=5 => MT_OSC_PITCH,
            6 => MT_OSC_WT,
            14 => MT_OSC_W1,
            16 => MT_OSC_W2,
            18 => MT_OSC_LEVEL,
            _ => return None,
        },
        182 => MT_F1_CUTOFF,
        183 => MT_F1_RES,
        192 => MT_F2_CUTOFF,
        193 => MT_F2_RES,
        230..=269 | 1100..=1159 if id % 10 == 3 => MT_LFO_RATE,
        1502 | 1902 => MT_ARP_RATE,
        1504 => MT_ARP_GATE,
        1505 | 1903 | 1912 | 1921 | 1922 | 5017 => MT_ARP_EXTRA,
        2330 | 2331 => MT_F_LEVEL,
        402 => MT_EQ_SHIFT,
        500..=709 => match (id - 500) % 30 {
            2 => MT_EQ_FREQ,
            3 => MT_EQ_GAIN,
            8 => MT_EQ_DYN,
            _ => return None,
        },
        _ => return None,
    })
}

/// Clear one `ModTargets` group, leaving the fields no row drives untouched.
fn mt_clear(mt: &mut ModTargets, group: u8) {
    match group {
        MT_OSC_WT => mt.osc_wt = [0.0; 3],
        MT_OSC_W1 => mt.osc_w1 = [0.0; 3],
        MT_OSC_W2 => mt.osc_w2 = [0.0; 3],
        MT_OSC_LEVEL => mt.osc_level = [0.0; 3],
        MT_OSC_PITCH => {
            mt.osc_pitch_st = [0.0; 3];
            mt.osc_oct = [0.0; 3];
            mt.osc_semi = [0.0; 3];
        }
        MT_OSC_COARSE => mt.osc_coarse_st = [0.0; 3],
        MT_F1_CUTOFF => mt.f1_cutoff_oct = 0.0,
        MT_F1_RES => mt.f1_res = 0.0,
        MT_F2_CUTOFF => mt.f2_cutoff_oct = 0.0,
        MT_F2_RES => mt.f2_res = 0.0,
        MT_PITCH => mt.pitch_st = 0.0,
        MT_LFO_RATE => mt.lfo_rate_knob = [0.0; NUM_LFOS],
        MT_EQ_SHIFT => mt.eq_shift_st = 0.0,
        MT_EQ_FREQ => mt.eq_band_freq_st = [0.0; NUM_EQ_BANDS],
        MT_EQ_GAIN => mt.eq_band_gain_db = [0.0; NUM_EQ_BANDS],
        MT_EQ_DYN => mt.eq_band_dyn_db = [0.0; NUM_EQ_BANDS],
        MT_F_LEVEL => mt.f_level_db = [0.0; 2],
        MT_ARP_RATE => mt.arp_rate = 0.0,
        MT_ARP_GATE => mt.arp_gate = 0.0,
        MT_ARP_EXTRA => mt.arp_extra = [0.0; modulation::ARP_EXTRA],
        _ => {}
    }
}

/// (lfo index, field) for an LFO parameter id.
const LFO_BUS_PARAM_END: u32 = modulation::LFO_BUS_PARAM_BASE + (NUM_LFOS * 8) as u32 - 1;

fn lfo_field(id: u32) -> (usize, u32) {
    if id < 1100 {
        (((id - 230) / 10) as usize, id % 10)
    } else {
        ((4 + (id - 1100) / 10) as usize, id % 10)
    }
}

const ENV_MOD_FIELDS: usize = envelope::ENV_MOD_FIELDS;
const LFO_MOD_FIELDS: usize = modulation::LFO_MOD_FIELDS;

/// Where a FREE LFO sits on the shared clock: clock + its own offset + PHASE, and whether that is a backward ping-pong pass.
fn free_pos(clock: f64, odd: bool, off: f64, phase: f32) -> (f64, bool) {
    let p = clock + off + phase as f64;
    let k = p.floor();
    (p - k, odd != (k as i64 & 1 == 1))
}

/// Envelope params with matrix offsets (fractions of each knob: attack, hold, decay, sustain, release, delay, curve).
fn env_with_mod(p: &EnvParams, m: &[f32; ENV_MOD_FIELDS]) -> EnvParams {
    p.with_mod(m)
}

/// Built-in bassline audition patterns (MIDI note, velocity, gate fraction) per 16th-note step.
const PATTERNS: [[(i8, f32); 16]; 4] = [
    // 0: Club Rolling Bass (F1)
    [
        (29, 1.0),
        (-1, 0.0),
        (29, 0.85),
        (41, 0.75),
        (29, 1.0),
        (29, 0.7),
        (32, 0.9),
        (-1, 0.0),
        (29, 1.0),
        (-1, 0.0),
        (34, 0.85),
        (36, 0.8),
        (29, 0.95),
        (41, 0.7),
        (34, 0.85),
        (32, 0.75),
    ],
    // 1: DnB Neuro Reese (D1 -> F1 -> G1 -> C1)
    [
        (26, 1.0),
        (26, 0.0),
        (26, 0.0),
        (26, 0.0),
        (26, 0.0),
        (26, 0.0),
        (29, 0.95),
        (29, 0.0),
        (31, 0.95),
        (31, 0.0),
        (31, 0.0),
        (29, 0.9),
        (24, 1.0),
        (24, 0.0),
        (26, 0.85),
        (29, 0.85),
    ],
    // 2: Dubstep Wobble (E1)
    [
        (28, 1.0),
        (28, 0.0),
        (28, 0.0),
        (28, 0.0),
        (31, 0.95),
        (31, 0.0),
        (28, 1.0),
        (28, 0.0),
        (35, 0.95),
        (35, 0.0),
        (33, 0.9),
        (33, 0.0),
        (28, 1.0),
        (40, 0.9),
        (31, 0.95),
        (27, 0.9),
    ],
    // 3: Acid 303 Line (G1)
    [
        (31, 1.0),
        (43, 0.8),
        (31, 0.9),
        (34, 0.85),
        (38, 0.95),
        (31, 0.75),
        (43, 1.0),
        (36, 0.85),
        (31, 1.0),
        (31, 0.7),
        (41, 0.95),
        (38, 0.85),
        (34, 0.9),
        (43, 0.9),
        (36, 0.85),
        (31, 0.8),
    ],
];

struct Voice {
    active: bool,
    held: bool,
    note: u8,
    current_midi: f32,
    target_midi: f32,
    velocity: f32,
    /// VELO legato: the velocity the VELO source glides from (equal to `velocity` when not gliding).
    velo_from: f32,
    age: u64,
    oscs: [OscState; 3],
    sub: SubState,
    noise: NoiseState,
    filter1: StereoSynthFilter,
    filter2: StereoSynthFilter,
    envs: [EnvState; NUM_ENVS],
    lfos: [LfoState; NUM_LFOS],
    lfo_rate_knob: [f32; NUM_LFOS],
    /// FREE LFOs: phase gained on the free clock while the rate is modulated.
    lfo_free_off: [f64; NUM_LFOS],
    /// Matrix offsets on envelope times/levels and LFO smooth/phase/delay/rise, applied the next sample.
    env_mod: [[f32; ENV_MOD_FIELDS]; NUM_ENVS],
    /// Envelopes (re)triggered since the last sample: their first sample is run again once this
    /// sample's matrix offsets are known, so DELAY / HOLD modulation counts from note-on.
    env_fresh: bool,
    lfo_mod: [[f32; LFO_MOD_FIELDS]; NUM_LFOS],
    lfo_phase_off: [f32; NUM_LFOS],
    glide_from: f32,
    glide_pos: f32,
    glide_inc: f32,
    glide: mod_dest::Glide,
    release_velocity: f32,
    note_rand: [f32; 2],
    rand_seed: u32,
    note_alt: f32,
    poly_at: f32,
    note_expr: [f32; 2],
    /// Last output sample (OSC A/B/C, SUB, NOISE, FILTER 1/2) as the matrix reads it: 0.5 + x / 2.
    follow: [f32; NUM_FOLLOW_SOURCES],
    /// Voice Index source, set at note-on.
    voice_index: f32,
    since_on: f32,
    /// Slew-limited source and aux values per matrix slot (NaN until the first sample of a note).
    mod_slew: [[f32; 2]; NUM_MOD_SLOTS],
    /// Amp gain actually applied: the envelope, slew-limited so an instant segment cannot click.
    amp_slew: f32,
    /// Steal crossfade, 1 outside one: falls to 0 on a stolen voice, rises from 0 on the note that
    /// carries its envelopes on.
    fade: f32,
    fade_step: f32,
    /// FILTER 1 / 2 output of the last sample, mono: what a cross-mod warp reads from a filter.
    xmod_filt: [f32; 2],
}

impl Voice {
    fn new(index: usize) -> Self {
        Self {
            active: false,
            held: false,
            note: 36,
            current_midi: 36.0,
            target_midi: 36.0,
            velocity: 1.0,
            velo_from: 1.0,
            age: 0,
            oscs: [OscState::new(), OscState::new(), OscState::new()],
            sub: SubState::default(),
            noise: NoiseState::default(),
            filter1: StereoSynthFilter::new(),
            filter2: StereoSynthFilter::new(),
            envs: [EnvState::default(); NUM_ENVS],
            lfos: core::array::from_fn(|l| LfoState::with_seed((index * NUM_LFOS + l) as u32)),
            lfo_rate_knob: [0.0; NUM_LFOS],
            lfo_free_off: [0.0; NUM_LFOS],
            env_mod: [[0.0; ENV_MOD_FIELDS]; NUM_ENVS],
            env_fresh: false,
            lfo_mod: [[0.0; LFO_MOD_FIELDS]; NUM_LFOS],
            lfo_phase_off: [0.0; NUM_LFOS],
            glide_from: 36.0,
            glide_pos: 1.0,
            glide_inc: 0.0,
            glide: mod_dest::Glide::default(),
            release_velocity: 0.0,
            note_rand: [0.0; 2],
            rand_seed: 0,
            note_alt: 0.0,
            poly_at: 0.0,
            note_expr: [0.5, 0.0],
            follow: [0.5; NUM_FOLLOW_SOURCES],
            voice_index: 0.0,
            since_on: 0.0,
            mod_slew: [[f32::NAN; 2]; NUM_MOD_SLOTS],
            amp_slew: 0.0,
            fade: 1.0,
            fade_step: 0.0,
            xmod_filt: [0.0; 2],
        }
    }

    /// Last output of every cross-mod source, in `osc_opts` source order, before LEVEL and PAN.
    fn xmod_bus(&self) -> [f32; osc_opts::NUM_XSRC] {
        let mono = |k: (f32, f32)| 0.5 * (k.0 + k.1);
        [
            self.oscs[0].last_mono,
            self.oscs[1].last_mono,
            self.oscs[2].last_mono,
            mono(self.noise.key),
            mono(self.sub.key),
            self.xmod_filt[0],
            self.xmod_filt[1],
        ]
    }

    /// Start a fixed-time glide from `from` to `to`; jumps when the time is zero.
    fn begin_glide(&mut self, from: f32, to: f32, glide_ms: f32, scaled: bool, sample_rate: f32) {
        self.target_midi = to;
        let ms = if scaled {
            glide_ms * (to - from).abs() / 12.0
        } else {
            glide_ms
        };
        self.glide.scaled = scaled;
        self.glide.interval = (to - from).abs();
        self.glide.fresh = true;
        self.glide_from = from;
        if ms <= 0.5 || from == to {
            self.current_midi = to;
            self.glide_pos = 1.0;
        } else {
            self.current_midi = from;
            self.glide_from = from;
            self.glide_pos = 0.0;
            self.glide_inc = 1.0 / (ms * 0.001 * sample_rate);
        }
    }

    /// Per-note matrix sources at note-on. A legato note (MONO + LEGATO, a key still held) keeps the row DELAY
    /// and RISE / FALL running, as the envelopes keep going.
    /// `y_rest`: MPE Y before the controller sends one (0.5 with "MPE Expr Y acts bi-directional").
    fn stamp_note_on(&mut self, counter: u64, alt: f32, voice_index: f32, y_rest: f32, legato: bool) {
        let seed = (counter as u32).wrapping_mul(0x9E37_79B9);
        self.rand_seed = seed;
        self.note_rand = [hash_unit(seed ^ 0x1111_1111), hash_unit(seed ^ 0x2222_2222)];
        self.note_alt = alt;
        self.release_velocity = 0.0;
        self.poly_at = 0.0;
        self.note_expr = [0.5, y_rest];
        self.voice_index = voice_index;
        if !legato {
            self.since_on = 0.0;
            self.mod_slew = [[f32::NAN; 2]; NUM_MOD_SLOTS];
        }
    }
}

/// Complete real-time Bass Synthesizer + Dynamic EQ engine.
pub struct BassSynthEngine {
    pub sample_rate: f32,
    pub bpm: f32,
    pub master_gain: f32,
    pub mono_mode: bool,
    pub legato: bool,
    pub porta_always: bool,
    last_note_midi: Option<f32>,
    lfo_free_phase: [f64; NUM_LFOS],
    /// Swing division of the global SWING (index into `SWING_DIV_BEATS`), param 3711.
    pub swing_div: u8,
    lfo_free_sh: [f32; NUM_LFOS],
    /// Per matrix slot driving an FX param: value from the newest voice (held while silent) and its smoothed copy.
    fx_mod_raw: [f32; NUM_MOD_SLOTS],
    fx_mod_smooth: [f32; NUM_MOD_SLOTS],
    /// Disable Smoothing: FX modulation follows the matrix sample by sample, gliding only across a note hand-over.
    pub fx_mod_exact: bool,
    fx_mod_note: u64,
    fx_mod_hand: [f32; NUM_MOD_SLOTS],
    /// Modulated FX buttons and selectors: (param id, value applied, value wanted).
    fx_sw: [(u32, f32, f32); NUM_MOD_SLOTS],
    fx_sw_n: usize,
    /// Matrix-driven dynamic EQ switches: (param id, state).
    eq_sw: [(u32, bool); NUM_MOD_SLOTS],
    eq_sw_n: usize,
    /// Free-running sample counter for work done every 16th sample, independent of block size.
    ctl_tick: u32,
    #[cfg(test)]
    fx_eff: FxParams,
    /// Odd cycle of the free clock: the backward pass of a ping-pong LFO.
    lfo_free_odd: [bool; NUM_LFOS],
    mono_lfos: [LfoState; NUM_LFOS],
    mono_lfo_rate_knob: [f32; NUM_LFOS],
    mono_lfo_free_off: [f64; NUM_LFOS],
    /// FREE LFOs shown while no voice sounds; never routed.
    idle_lfos: [LfoState; NUM_LFOS],
    mono_lfo_mod: [[f32; LFO_MOD_FIELDS]; NUM_LFOS],
    mono_lfo_phase_off: [f32; NUM_LFOS],
    song_beats: f64,
    song_secs: f64,
    pub glide_ms: f32,
    pub pitch_bend_st: f32,
    /// Continuous coarse pitch of OSC A/B/C in semitones (-64..64), params 3700-3702.
    pub osc_coarse_st: [f32; 3],
    pub porta_curve: f32,
    pub porta_scaled: bool,
    pub note_follows_porta: bool,
    pub env_legato_inv: [bool; NUM_ENVS],
    pub velo_amp: f32,
    pub poly: usize,
    pub limit_same_note: bool,
    pub steal_priority: u8,
    pub sub_route: OscRoute,
    /// Param values the audio path reads from the one store (`params::HELD`: mod wheel, aftertouch).
    pub params: params::Params,
    /// Pitch wheel position -1..1 the Pitch Bend source reads, whatever the bend range (1512, or param 4 over 24 st).
    pub(crate) pitch_wheel: f32,
    /// Per matrix row: gliding gain, CRV exponents, signed flags and the key that moves with the row.
    pub(crate) mod_rt: [RowRt; NUM_MOD_SLOTS],
    /// Lock Matrix (not part of a patch).
    pub(crate) mod_locked: bool,
    /// Preferences: "MPE Expr Y acts bi-directional", "Limit Mod depth on drop (based on knob value)".
    pub expr_y_bipolar: bool,
    pub limit_drop_depth: bool,
    /// Note-ons counted for Voice Index (stands in for the Voice panel's step).
    voice_steps: u32,
    /// Macros, mod wheel, aftertouch and pitch wheel as the matrix reads them, gliding to the set values.
    ctl_macros: [f32; NUM_MACROS],
    ctl_wheel: f32,
    ctl_aftertouch: f32,
    ctl_bend: f32,
    /// Per matrix slot driving the dynamic EQ: value from the newest voice, held while none sounds.
    eq_mod_hold: [f32; NUM_MOD_SLOTS],
    /// Per matrix slot driving an engine-wide table destination (`mod_dest`): value from the newest voice.
    td_hold: [f32; NUM_MOD_SLOTS],
    /// RISE / FALL state of slots evaluated with no voice sounding.
    glob_slew: [[f32; 2]; NUM_MOD_SLOTS],
    note_alt: bool,

    pub osc_params: [OscParams; 3],
    pub sub_params: SubParams,
    pub noise_params: NoiseParams,
    /// Audio of the NOISE oscillator's Sample type.
    pub noise_sample: NoiseSample,
    /// Tuning-file offsets (patches embed them, see `asset_ref`).
    pub tuning: tuning::Tuning,
    /// Imported assets a patch names (`asset_ref`).
    pub assets: asset_ref::AssetTable,
    /// The wavetable editor's table (`wt_doc`).
    pub wt_doc: wt_doc::WtDoc,
    pub filter1_params: SynthFilterParams,
    pub filter2_params: SynthFilterParams,
    pub filter_extra: [FilterExtra; 2],
    pub filter_series: bool,
    pub mix: mixer::MixParams,
    pub env_params: [EnvParams; NUM_ENVS],
    pub lfo_params: [LfoParams; NUM_LFOS],
    /// LFO editor point selection, one bit per point.
    pub lfo_sel: [u64; NUM_LFOS],
    pub macros: [f32; NUM_MACROS],
    pub mod_slots: [ModSlot; NUM_MOD_SLOTS],
    /// Editable source and aux curves of each matrix slot.
    pub mod_curves: [SlotCurves; NUM_MOD_SLOTS],
    /// Each slot's value for the newest voice, for the knob rings.
    pub(crate) mod_live: [f32; NUM_MOD_SLOTS],
    pub(crate) osc_clip: matrix::OscClipboard,
    pub fx_params: FxParams,
    pub arp_params: ArpParams,
    arp: Arp,
    arp_last_note: i32,
    arp_slot: u8,
    /// Matrix offsets on the arp rate index and gate from the newest voice, applied on the next tick.
    arp_rate_mod: f32,
    arp_gate_mod: f32,
    /// Matrix offsets of SWING, RATE Hz, CHANCE, velocity DECAY / TARGET and ACCENT from the newest voice.
    arp_extra_mod: [f32; modulation::ARP_EXTRA],
    pub kb: keyboard::Keyboard,
    /// VELO and NOTE response curves, and the gestures of the curve editors.
    pub key_curves: key_curves::KeyCurves,
    curve_edit: curve_edit::CurveEdit,
    arp_graph: arp_graph::ArpGraph,
    auditions: audition::Auditions,
    pub clip_params: ClipParams,
    pub clip: Clip,
    /// Recording into the selected clip slot.
    pub clip_rec: clip_rec::ClipRec,
    /// Clip slot the clip parameters (1925.., 1940..) edit and `clip` plays.
    clip_slot: u8,
    /// TRIGGER MODE: 0 Mono (one clip plays at a time), 1 Poly.
    clip_trigger: u8,
    /// Players of the other clip slots, with the slot settings they play by; entry `clip_slot` is idle.
    clip_rack: Box<[Clip; seqbank::SLOTS]>,
    clip_rack_params: [ClipParams; seqbank::SLOTS],
    /// The rack entry holds the slot's notes (written by the host or kept from the selected slot).
    clip_rack_ok: [bool; seqbank::SLOTS],
    /// Clip players holding each note, so one slot's note off does not end another slot's note.
    clip_held: [u8; 128],
    /// MIDI Input Trigger Octave of the clip and the arp: 0 Off, k the octave from MIDI note 12 (k - 1).
    clip_trig_oct: u8,
    arp_trig_oct: u8,
    /// Settings of the other arp slots, for trigger notes; entry `arp_slot` is unused.
    arp_rack: [ArpParams; seqbank::SLOTS],
    arp_rack_ok: [bool; seqbank::SLOTS],
    /// Arp slot a trigger note picked to play instead of the selected one.
    arp_play_slot: Option<usize>,
    /// `process_block` holds that slot's settings in `arp_params` (the selected slot's wait in the rack).
    arp_swapped: bool,
    pub clip_notes: [i8; CLIP_STEPS],
    pub clip_vels: [f32; CLIP_STEPS],
    pub clip_len: usize,

    pub eq: DynamicEq,
    pub fx: FxRack,
    pub wt_lib: WavetableLibrary,
    pub sample_lib: SampleLibrary,

    voices: Vec<Voice>,
    /// Stolen voices fading out under the notes that took their slots.
    steal_tails: Vec<Voice>,
    /// Smoothed knobs in `KS_*` order.
    knobs: [Smoother; KS_COUNT],
    /// The knobs jump to their set values at the next block: preset load, reset, a note from silence.
    knob_snap: bool,
    /// The last block came out silent.
    out_quiet: bool,
    /// Faded-out end of the state a preset load replaced, played under the new one.
    switch_tail: Vec<[f32; 2]>,
    switch_len: usize,
    switch_pos: usize,
    /// `process_block` is rendering that tail: the sequencers stand still.
    tail_render: bool,
    /// DC servo round the output stage (on unless a measurement needs the bare stage).
    pub dc_block: bool,
    dc_lp: [[f64; 3]; 2],
    dc_c: [f64; 2],
    /// Voices with `active` set, kept in step with note on/off and envelope end so the hot path never scans.
    voices_active: usize,
    /// Slot of the newest active voice (highest age), `usize::MAX` when silent.
    newest_voice: usize,
    /// The newest voice ended: `newest_voice` is rescanned before its next use (a voice hand-off, not per sample).
    newest_dirty: bool,
    mono_stack: [u8; 16],
    mono_stack_len: usize,
    note_counter: u64,
    rng: Rng,
    last_pitch_hz: f32,

    pub pattern_playing: bool,
    pub pattern_index: usize,

    // Live UI telemetry
    pub scope: [f32; SCOPE_LEN],
    scope_idx: usize,
    pub lfo_vis_x: [f32; NUM_LFOS],
    pub lfo_vis_y: [f32; NUM_LFOS],
    /// The display's recent LFO positions, recorded on the audio clock.
    pub lfo_tails: [modulation::LfoTail; NUM_LFOS],
    pub env_vis: [f32; NUM_ENVS],
    pub active_preset: usize,
    pub current_step: usize,
    pub preview: preview::Preview,
    pub notices: notice::ParamNotices,
    /// Notes the clip player and the arp sent to the voices, for the MIDI OUT display.
    pub seq_log: seqlog::SeqLog,
    /// Input notes sent past the arp because they fell outside its key or velocity range.
    arp_bypass: [u64; 2],
    /// The CONVOLVE module's impulse: requests, preparation, the patch's reference to an import.
    pub conv: conv_host::ConvHost,
}

impl BassSynthEngine {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let mut engine = Self {
            sample_rate: sr,
            bpm: 128.0,
            master_gain: DEFAULT_MASTER_GAIN,
            mono_mode: true,
            legato: false,
            porta_always: true,
            last_note_midi: None,
            lfo_free_phase: [0.0; NUM_LFOS],
            swing_div: modulation::DEFAULT_SWING_DIV,
            lfo_free_sh: [-1.0; NUM_LFOS],
            fx_mod_raw: [0.0; NUM_MOD_SLOTS],
            fx_mod_smooth: [0.0; NUM_MOD_SLOTS],
            fx_mod_exact: false,
            fx_mod_note: 0,
            fx_mod_hand: [0.0; NUM_MOD_SLOTS],
            fx_sw: [(0, 0.0, 0.0); NUM_MOD_SLOTS],
            fx_sw_n: 0,
            eq_sw: [(0, false); NUM_MOD_SLOTS],
            eq_sw_n: 0,
            ctl_tick: 0,
            #[cfg(test)]
            fx_eff: FxParams::default(),
            lfo_free_odd: [false; NUM_LFOS],
            mono_lfos: core::array::from_fn(|l| LfoState::with_seed(0x1000 + l as u32)),
            idle_lfos: [LfoState::default(); NUM_LFOS],
            mono_lfo_rate_knob: [0.0; NUM_LFOS],
            mono_lfo_free_off: [0.0; NUM_LFOS],
            mono_lfo_mod: [[0.0; LFO_MOD_FIELDS]; NUM_LFOS],
            mono_lfo_phase_off: [0.0; NUM_LFOS],
            song_beats: 0.0,
            song_secs: 0.0,
            glide_ms: 105.0,
            pitch_bend_st: 0.0,
            osc_coarse_st: [0.0; 3],
            porta_curve: 0.5,
            porta_scaled: false,
            note_follows_porta: false,
            env_legato_inv: [false; NUM_ENVS],
            velo_amp: LEGACY_VELO_AMP,
            poly: DEFAULT_POLY,
            limit_same_note: true,
            steal_priority: 0,
            sub_route: OscRoute::DirectOut,
            params: params::Params::new(),
            pitch_wheel: 0.0,
            mod_rt: core::array::from_fn(RowRt::new),
            mod_locked: false,
            expr_y_bipolar: false,
            limit_drop_depth: false,
            voice_steps: 0,
            ctl_macros: [0.0; NUM_MACROS],
            ctl_wheel: 0.0,
            ctl_aftertouch: 0.0,
            ctl_bend: 0.0,
            eq_mod_hold: [0.0; NUM_MOD_SLOTS],
            td_hold: [0.0; NUM_MOD_SLOTS],
            glob_slew: [[f32::NAN; 2]; NUM_MOD_SLOTS],
            note_alt: true,
            osc_params: osc_opts::default_osc_params(),
            sub_params: SubParams::default(),
            noise_params: NoiseParams::default(),
            noise_sample: NoiseSample::default(),
            tuning: tuning::Tuning::default(),
            assets: asset_ref::AssetTable::default(),
            wt_doc: wt_doc::WtDoc::default(),
            filter1_params: SynthFilterParams::default(),
            filter2_params: SynthFilterParams::default(),
            filter_extra: [FilterExtra::default(); 2],
            filter_series: true,
            mix: mixer::MixParams::default(),
            env_params: [EnvParams::default(); NUM_ENVS],
            lfo_params: [LfoParams::default(); NUM_LFOS],
            lfo_sel: [0; NUM_LFOS],
            macros: [0.0; NUM_MACROS],
            mod_slots: [ModSlot::default(); NUM_MOD_SLOTS],
            mod_curves: [[ModCurve::default(); 2]; NUM_MOD_SLOTS],
            mod_live: [0.0; NUM_MOD_SLOTS],
            osc_clip: matrix::OscClipboard::default(),
            fx_params: FxParams::default(),
            arp_params: ArpParams::default(),
            arp: Arp::default(),
            arp_last_note: -1,
            arp_slot: 0,
            arp_rate_mod: 0.0,
            arp_gate_mod: 0.0,
            arp_extra_mod: [0.0; modulation::ARP_EXTRA],
            kb: keyboard::Keyboard::default(),
            key_curves: key_curves::KeyCurves::default(),
            curve_edit: curve_edit::CurveEdit::default(),
            arp_graph: arp_graph::ArpGraph::default(),
            auditions: audition::Auditions::default(),
            clip_params: ClipParams::default(),
            clip_rec: clip_rec::ClipRec::default(),
            clip: {
                let mut c = Clip::default();
                c.set_from_steps(&PATTERNS[0]);
                c
            },
            clip_slot: 0,
            clip_trigger: 0,
            clip_rack: Box::new([Clip::default(); seqbank::SLOTS]),
            clip_rack_params: [ClipParams::default(); seqbank::SLOTS],
            clip_rack_ok: [false; seqbank::SLOTS],
            clip_held: [0; 128],
            clip_trig_oct: 1,
            arp_trig_oct: 1,
            arp_rack: [ArpParams::default(); seqbank::SLOTS],
            arp_rack_ok: [false; seqbank::SLOTS],
            arp_play_slot: None,
            arp_swapped: false,
            clip_notes: core::array::from_fn(|i| PATTERNS[0][i & 15].0),
            clip_vels: core::array::from_fn(|i| PATTERNS[0][i & 15].1),
            clip_len: 16,
            eq: DynamicEq::new(sr),
            fx: FxRack::new(sr),
            wt_lib: WavetableLibrary::for_engine(),
            sample_lib: SampleLibrary::new(),
            voices: (0..MAX_VOICES).map(Voice::new).collect(),
            steal_tails: (0..STEAL_TAILS).map(|i| Voice::new(MAX_VOICES + i)).collect(),
            knobs: core::array::from_fn(|i| {
                let cutoff = ((KS_FILT..KS_SUSTAIN).contains(&i) && (i - KS_FILT) % FILT_KS == 0)
                    || ((KS_FX..KS_FX + FX_KNOBS.len()).contains(&i) && fx::smoothed_knob_is_hz(FX_KNOBS[i - KS_FX]));
                Smoother::new(if cutoff { Ramp::Exp } else { Ramp::Linear }, 0.0)
            }),
            knob_snap: true,
            out_quiet: true,
            switch_tail: vec![[0.0; 2]; SWITCH_TAIL_MAX],
            switch_len: 0,
            switch_pos: 0,
            tail_render: false,
            dc_block: true,
            dc_lp: [[0.0; 3]; 2],
            dc_c: [0.0; 2],
            voices_active: 0,
            newest_voice: usize::MAX,
            newest_dirty: false,
            mono_stack: [0; 16],
            mono_stack_len: 0,
            note_counter: 0,
            rng: Rng::new(0xB455_2026),
            last_pitch_hz: 55.0,
            pattern_playing: false,
            pattern_index: 0,
            scope: [0.0; SCOPE_LEN],
            scope_idx: 0,
            lfo_vis_x: [0.0; NUM_LFOS],
            lfo_vis_y: [0.0; NUM_LFOS],
            lfo_tails: [modulation::LfoTail::default(); NUM_LFOS],
            env_vis: [0.0; NUM_ENVS],
            active_preset: 0,
            current_step: 0,
            preview: preview::Preview::default(),
            notices: notice::ParamNotices::default(),
            seq_log: seqlog::SeqLog::default(),
            arp_bypass: [0; 2],
            conv: conv_host::ConvHost::new(),
        };
        engine.init_sound();
        engine.mix_routes_settle();
        // A fresh engine keeps the demo bassline on the clip transport.
        engine.clip_params = ClipParams::default();
        engine.clip.set_from_steps(&PATTERNS[0]);
        engine
    }

    /// Factory preset: Init of the sound (the clip is left as it is), then the preset's parameters, matrix slots and LFO graphs.
    /// False, and nothing changes, for an index outside the bank.
    pub fn apply_preset(&mut self, index: usize) -> bool {
        let Some(p) = load_preset(index) else { return false };
        self.apply_factory(p);
        self.active_preset = index;
        true
    }

    pub(crate) fn apply_factory(&mut self, p: &presets::FactoryPreset) {
        match presets::wheel_route(p).filter(|_| !self.mod_locked) {
            Some((row, extra)) => {
                let params: Vec<(u32, f32)> = p.params.iter().copied().chain(extra).collect();
                let mods: Vec<presets::Mod> = p.mods.iter().copied().chain([row]).collect();
                self.apply_sound(&params, &mods, p.graphs);
            }
            None => self.apply_sound(p.params, p.mods, p.graphs),
        }
    }

    fn apply_sound(&mut self, params: &[(u32, f32)], mods: &[presets::Mod], graphs: &[(usize, &[(f32, f32, f32)])]) {
        let clip_params = self.clip_params;
        self.init_sound();
        // Presets were voiced on the earlier envelope: same times, nearest curves
        let mut old_envs = envelope::LegacyEnvs::factory_init();
        // FX divisions and mixes were stored in the lists and laws the rack had before
        for &(id, v) in params {
            if !old_envs.take(id, v) {
                self.set_param(id, fx::sync::legacy_division(id, v).unwrap_or(v));
            }
        }
        old_envs.apply(&mut self.env_params, self.mono_mode);
        self.fx_params.upgrade_factory_mixes(params);
        if !self.mod_locked {
            for (slot, md) in self.mod_slots.iter_mut().zip(mods) {
                *slot = ModSlot::to(md.src, md.dest, md.amt, md.bipolar);
                slot.aux = md.aux;
                slot.curve = md.curve;
            }
            // Factory rows store bipolar depths already doubled: their old reach is half of that
            envelope::migrate_legacy_mods(&mut self.mod_slots, &self.env_params, false);
        }
        for &(l, pts) in graphs {
            self.lfo_params[l].graph = LfoGraph::from_points(pts);
            self.lfo_params[l].graph_on = true;
        }
        self.clip_params = clip_params;
        self.mix_routes_settle();
        self.snap_controls();
    }

    /// Smoothed knobs jump to their set values on the next block.
    pub(crate) fn snap_knobs(&mut self) {
        self.knob_snap = true;
    }

    /// Controller sources jump to their set values (a preset load does not glide).
    fn snap_controls(&mut self) {
        self.ctl_macros = self.macros;
        self.ctl_wheel = self.params.mod_wheel();
        self.ctl_aftertouch = self.params.aftertouch();
        self.ctl_bend = self.pitch_wheel;
        self.knob_snap = true;
    }

    /// Where every smoothed knob is set, in `KS_*` order.
    fn knob_targets(&mut self, mix_g: &mixer::MixGains) -> [f32; KS_COUNT] {
        let mut t = [0.0_f32; KS_COUNT];
        t[KS_MASTER] = self.master_gain;
        for (i, o) in self.osc_params.iter().enumerate() {
            t[KS_OSC + OSC_KS * i..][..OSC_KS].copy_from_slice(&[
                o.level,
                o.pan,
                o.wt_pos,
                o.warp1_amt,
                o.warp2_amt,
                o.detune,
                o.blend,
                o.fine_cents,
            ]);
        }
        t[KS_SUB] = self.sub_params.level;
        t[KS_SUB + 1] = self.sub_params.pan;
        t[KS_NOISE] = self.noise_params.level;
        t[KS_NOISE + 1] = self.noise_params.pan;
        for (i, f) in [self.filter1_params, self.filter2_params].iter().enumerate() {
            t[KS_FILT + FILT_KS * i..][..FILT_KS].copy_from_slice(&[
                f.cutoff_hz,
                f.resonance,
                f.drive,
                f.mix,
                f.fat,
                self.filter_extra[i].pan,
            ]);
        }
        for (i, e) in self.env_params.iter().enumerate() {
            t[KS_SUSTAIN + i] = e.sustain;
        }
        t[KS_MIX..KS_MIX + mixer::MIX_GAIN_COUNT].copy_from_slice(&mix_g.to_array());
        for i in 0..KS_FX_N {
            t[KS_FX + i] = self.fx_params.mod_target(fx_knob_id(i)).map_or(0.0, |x| *x);
        }
        t
    }

    /// Renders the next few milliseconds of what is sounding, faded out, to play under the state that
    /// is about to replace it: a preset load is then a short crossfade instead of a cut.
    fn capture_switch_tail(&mut self) {
        if self.tail_render || (self.voices_active == 0 && self.out_quiet) {
            return;
        }
        let n = ((SWITCH_FADE_S * self.sample_rate) as usize).clamp(1, SWITCH_TAIL_MAX);
        let (mut l, mut r) = ([0.0_f32; SWITCH_TAIL_MAX], [0.0_f32; SWITCH_TAIL_MAX]);
        let (beats, secs) = (self.song_beats, self.song_secs);
        self.tail_render = true;
        self.process_block(&mut l[..n], &mut r[..n]);
        self.tail_render = false;
        self.song_beats = beats;
        self.song_secs = secs;
        for i in 0..n {
            let x = 1.0 - (i + 1) as f32 / n as f32;
            let w = x * x * (3.0 - 2.0 * x);
            self.switch_tail[i] = [l[i] * w, r[i] * w];
        }
        self.switch_len = n;
        self.switch_pos = 0;
    }

    /// Moves the sounding voice in `slot` to the steal pool, where it fades out; the slot is left a
    /// free voice that carries the envelopes, LFOs and matrix state on for the note taking it.
    fn spill_voice(&mut self, slot: usize) {
        let t = self.steal_tails.iter().position(|t| !t.active).unwrap_or_else(|| {
            let mut best = 0;
            for (i, t) in self.steal_tails.iter().enumerate() {
                if t.fade < self.steal_tails[best].fade {
                    best = i;
                }
            }
            best
        });
        core::mem::swap(&mut self.voices[slot], &mut self.steal_tails[t]);
        let rate = 1.0 / (STEAL_FADE_S * self.sample_rate).max(1.0);
        let tail = &mut self.steal_tails[t];
        tail.fade_step = -rate;
        let v = &mut self.voices[slot];
        v.active = false;
        v.fade = 1.0;
        v.fade_step = 0.0;
        v.envs = tail.envs;
        v.lfos = tail.lfos;
        v.lfo_rate_knob = tail.lfo_rate_knob;
        v.lfo_free_off = tail.lfo_free_off;
        v.lfo_phase_off = tail.lfo_phase_off;
        v.env_mod = tail.env_mod;
        v.lfo_mod = tail.lfo_mod;
        v.since_on = tail.since_on;
        v.mod_slew = tail.mod_slew;
        v.glide = tail.glide;
        v.follow = tail.follow;
        v.amp_slew = tail.amp_slew;
        self.voices_active = self.voices_active.saturating_sub(1);
    }

    /// Defaults for controls that presets do not carry.
    pub fn reset_reference2_additions(&mut self) {
        self.porta_curve = 0.5;
        self.porta_scaled = false;
        self.note_follows_porta = false;
        self.env_legato_inv = [false; NUM_ENVS];
        for o in &mut self.osc_params {
            o.stack = 0;
        }
        if !self.mod_locked {
            for slot in &mut self.mod_slots {
                slot.aux_invert = false;
                slot.output = 1.0;
            }
        }
    }

    /// Defaults for the controls a patch saved before they existed does not carry.
    pub fn reset_audit_additions(&mut self) {
        self.velo_amp = LEGACY_VELO_AMP;
        self.poly = DEFAULT_POLY;
        self.limit_same_note = true;
        self.steal_priority = 0;
        self.filter_extra = [FilterExtra::default(); 2];
        self.noise_params.color = 0.5;
        self.noise_params.pan = 0.0;
        self.fx_mod_exact = false;
        for (o, p) in self.osc_params.iter_mut().enumerate() {
            p.opts = osc_opts::OscOpts::for_osc(o);
        }
        self.key_curves = key_curves::KeyCurves::default();
        if !self.mod_locked {
            self.mod_curves = [[ModCurve::default(); 2]; NUM_MOD_SLOTS];
        }
    }

    /// An oscillator option (`osc_opts`); Per Voice phase memory captures the phases of the sounding note.
    fn set_osc_opt(&mut self, id: u32, v: f32) {
        let Some((o, k)) = osc_opts::opt_slot(id) else { return };
        let was = self.osc_params[o].opts.phase_mem;
        self.osc_params[o].opts.set(k, v);
        let p = &mut self.osc_params[o];
        if k == osc_opts::K_PHASE_MEM && p.opts.phase_mem == osc_opts::PHASE_PER_VOICE && was != p.opts.phase_mem {
            if let Some(newest) = self.voices.get(self.newest_voice).filter(|v| v.active) {
                p.opts.captured = osc_opts::capture_offsets(p.phase, &newest.oscs[o].phases());
            }
        }
    }

    /// the reference synth's Init preset: one plain oscillator into a disabled FILTER 1, everything else off and routed to Main.
    pub fn init_patch(&mut self) {
        self.init_sound();
        self.mix_routes_settle();
        self.clip_params = ClipParams {
            enabled: false,
            ..ClipParams::default()
        };
        self.clip.panic();
        self.clip.clear_notes();
        self.clip.clear_lanes();
    }

    /// Init minus the clip: what a factory preset starts from.
    fn init_sound(&mut self) {
        self.capture_switch_tail();
        self.all_notes_off();
        for v in self.voices.iter_mut().chain(self.steal_tails.iter_mut()) {
            v.active = false;
            v.amp_slew = 0.0;
            v.fade = 1.0;
            v.fade_step = 0.0;
        }
        self.dc_lp = [[0.0; 3]; 2];
        self.dc_c = [0.0; 2];
        self.voices_active = 0;
        self.newest_voice = usize::MAX;
        self.newest_dirty = false;
        self.master_gain = DEFAULT_MASTER_GAIN;
        self.mono_mode = false;
        self.legato = false;
        self.porta_always = false;
        self.glide_ms = 0.0;
        self.pitch_bend_st = 0.0;
        self.pitch_wheel = 0.0;
        self.kb.bend = 0.0;
        self.kb.bend_up = 2;
        self.kb.bend_down = 2;
        self.reset_reference2_additions();
        self.reset_audit_additions();
        self.reset_mixer_additions();
        self.clear_instruments();
        self.velo_amp = 0.0;
        self.limit_same_note = false;
        self.osc_params = osc_opts::default_osc_params();
        for (i, o) in self.osc_params.iter_mut().enumerate() {
            o.enabled = i == 0;
            o.mode = OscMode::from_u8(0);
            o.bank = 0;
            o.unison = 1;
            o.detune = 0.25;
            o.route = if i == 0 { OscRoute::Filter1 } else { OscRoute::MainFx };
        }
        self.sub_params = SubParams {
            enabled: false,
            direct_out: false,
            ..SubParams::default()
        };
        self.sub_route = OscRoute::MainFx;
        self.noise_params = NoiseParams {
            enabled: false,
            route: OscRoute::MainFx,
            ..NoiseParams::default()
        };
        // The reference Init's filter: knob 0.5 (about 425 Hz), resonance 10 %, no drive, VAR or key track
        let ref_filter = SynthFilterParams {
            enabled: false,
            cutoff_hz: (8.1758_f64 * 22050.0).sqrt() as f32,
            resonance: 0.1,
            drive: 0.0,
            fat: 0.0,
            mix: 1.0,
            keytrack: 0.0,
            ..SynthFilterParams::default()
        };
        self.filter1_params = SynthFilterParams {
            kind: SynthFilterType::Ladder6,
            ..ref_filter
        };
        self.filter2_params = SynthFilterParams {
            kind: SynthFilterType::Ladder24,
            ..ref_filter
        };
        self.filter_series = false;
        self.env_params = core::array::from_fn(EnvParams::init_patch);
        self.lfo_params = [LfoParams::default(); NUM_LFOS];
        self.set_swing_div(modulation::DEFAULT_SWING_DIV);
        self.macros = [0.0; NUM_MACROS];
        if !self.mod_locked {
            self.mod_slots = [ModSlot::default(); NUM_MOD_SLOTS];
        }
        self.fx_params = FxParams::default();
        self.fx.slots.clear();
        self.fx.sc.reset_params();
        for id in [270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480] {
            self.set_param(id, 0.0);
        }
        self.arp_params = ArpParams::default();
        self.arp_params.enabled = false;
        self.arp.clear();
        self.eq.params = Default::default();
        self.eq.reset_bands();
        self.eq.reset();
        self.fx.reset();
        self.eq.refresh_eq_curves();
        self.snap_controls();
    }

    pub fn active_voice_count(&self) -> usize {
        self.voices_active
    }

    /// Rescan for the newest active voice after it ended: a hand-off, not a per-sample cost.
    fn refresh_newest_voice(&mut self) {
        self.newest_voice = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.active)
            .max_by_key(|(_, v)| v.age)
            .map_or(usize::MAX, |(i, _)| i);
        self.newest_dirty = false;
    }

    pub fn active_notes(&self) -> Vec<u8> {
        self.voices.iter().filter(|v| v.active).map(|v| v.note).collect()
    }

    /// Voice to take when every allowed voice is busy; `steal_priority` names the notes that are kept.
    fn steal_slot(&self) -> usize {
        // A voice already in its release is missed least, the quietest of them first
        let released = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.active && !v.held)
            .min_by(|a, b| {
                a.1.envs[0]
                    .value
                    .total_cmp(&b.1.envs[0].value)
                    .then(a.1.age.cmp(&b.1.age))
            });
        if let Some((i, _)) = released {
            return i;
        }
        let it = self.voices.iter().enumerate().filter(|(_, v)| v.active);
        let pick = match self.steal_priority {
            1 => it.max_by_key(|(_, v)| v.age),
            2 => it.min_by(|a, b| a.1.note.cmp(&b.1.note).then(a.1.age.cmp(&b.1.age))),
            3 => it.max_by(|a, b| a.1.note.cmp(&b.1.note).then(b.1.age.cmp(&a.1.age))),
            4 => it.min_by(|a, b| a.1.velocity.total_cmp(&b.1.velocity).then(a.1.age.cmp(&b.1.age))),
            _ => it.min_by_key(|(_, v)| v.age),
        };
        pick.map(|(i, _)| i).unwrap_or(0)
    }

    /// Mixer and matrix controls that presets and older patches do not carry.
    pub fn reset_mixer_additions(&mut self) {
        self.mix = mixer::MixParams::default();
        self.sub_route = OscRoute::Filter1;
        self.sub_params.direct_out = false;
        for slot in &mut self.mod_slots {
            slot.aux_curve = 0.0;
        }
    }

    /// Keyboard and MIDI input: notes of the trigger octaves launch clip and arp slots; the rest go through
    /// TRANSPOSE / KEY / SCALE and HOLD, then the clip and the arp.
    pub fn note_on(&mut self, note: u8, velocity: f32) {
        if self.trigger_note(note, true) {
            return;
        }
        match self.kb.press(note) {
            keyboard::Press::On(n) => self.input_note_on(n, velocity),
            keyboard::Press::Off(n) => self.input_note_off(n, 0.5),
        }
    }

    /// HOLD on latches keys; off releases every latched key.
    pub fn set_kb_hold(&mut self, on: bool) {
        let mut out = [0u8; 128];
        let n = self.kb.set_hold(on, &mut out);
        for &note in &out[..n] {
            self.input_note_off(note, 0.5);
        }
    }

    fn input_note_on(&mut self, note: u8, velocity: f32) {
        let quantise = self.any_clip_active() || self.arp.held_len() > 0;
        if !self
            .clip
            .key_down(note, velocity.clamp(0.0, 1.0), &self.clip_params, quantise)
        {
            self.rec_note_on(self.kb.conform(note), velocity.clamp(0.0, 1.0));
            self.seq_note_on(note, velocity);
        }
    }

    /// Note entry after the clip player: through the arp when it is on, else straight to the voices.
    fn seq_note_on(&mut self, note: u8, velocity: f32) {
        let note = self.kb.conform(note);
        let bit = 1u64 << (note & 63);
        let word = (note as usize >> 6) & 1;
        let p = self.arp_live();
        if p.enabled && p.takes(note, velocity) {
            self.arp_bypass[word] &= !bit;
            self.arp.key_down(note, velocity.clamp(0.0, 1.0), &p);
            if p.thru {
                self.trigger_note_on(note, velocity);
            }
        } else {
            if p.enabled {
                self.arp_bypass[word] |= bit;
            }
            self.trigger_note_on(note, velocity);
        }
    }

    fn seq_note_off(&mut self, note: u8, release_velocity: f32) {
        let note = self.kb.conform(note);
        let bit = 1u64 << (note & 63);
        let word = (note as usize >> 6) & 1;
        let p = self.arp_live();
        if self.arp_bypass[word] & bit != 0 {
            self.arp_bypass[word] &= !bit;
            self.trigger_note_off(note, release_velocity);
        } else if p.enabled {
            self.arp.key_up(note, &p);
            if p.thru {
                self.trigger_note_off(note, release_velocity);
            }
        } else {
            self.trigger_note_off(note, release_velocity);
        }
    }

    /// Rebuild the reference-style arp and clip state from the pre-1900 parameters of an old patch.
    pub fn apply_legacy_seq(&mut self) {
        let old = self.arp_params;
        self.arp_params = ArpParams {
            enabled: old.enabled,
            gate: old.gate,
            swing: old.swing,
            latch: old.latch,
            mode: old.mode,
            rate_div: old.rate_div,
            octaves: old.octaves,
            launch_quant: 0,
            swing_div: old.swing_div,
            ..ArpParams::default()
        };
        self.arp_params.apply_legacy();
        self.clip_params = ClipParams {
            swing: old.swing,
            swing_div: old.swing_div,
            ..ClipParams::default()
        };
        if self.pattern_index < PATTERNS.len() {
            self.clip.set_from_steps(&PATTERNS[self.pattern_index]);
        } else {
            let len = self.clip_len.clamp(1, CLIP_STEPS);
            let steps: [(i8, f32); CLIP_STEPS] = core::array::from_fn(|i| (self.clip_notes[i], self.clip_vels[i]));
            self.clip.set_from_steps(&steps[..len]);
            self.clip_params.length = len as u16;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        self.note_off_velocity(note, 0.5);
    }

    pub fn note_off_velocity(&mut self, note: u8, release_velocity: f32) {
        if self.trigger_note(note, false) {
            return;
        }
        if let Some(n) = self.kb.release(note) {
            self.input_note_off(n, release_velocity);
        }
    }

    fn input_note_off(&mut self, note: u8, release_velocity: f32) {
        if !self.clip.key_up(note, &self.clip_params) {
            self.rec_note_off(self.kb.conform(note));
            self.seq_note_off(note, release_velocity.clamp(0.0, 1.0));
        }
    }

    /// Voice Index for the next poly note: note-ons counted round the current POLY, 0..1. The one place a Voice
    /// panel step would replace.
    fn voice_index_step(&mut self) -> f32 {
        let poly = self.poly.clamp(1, MAX_VOICES) as u32;
        let i = self.voice_steps % poly;
        self.voice_steps = self.voice_steps.wrapping_add(1);
        (i as f32 / (poly - 1).max(1) as f32).clamp(0.0, 1.0)
    }

    /// Phase Memory start phases of OSC A-C for the next note (`osc_opts::note_phases`), from the newest voice.
    fn osc_note_phases(&self) -> [Option<[f32; osc::MAX_UNISON]>; 3] {
        let prev = self.voices.get(self.newest_voice);
        core::array::from_fn(|i| osc_opts::note_phases(&self.osc_params[i], prev.map(|v| v.oscs[i].phases())))
    }

    fn trigger_note_on(&mut self, note: u8, velocity: f32) {
        // A note from silence starts at the controllers' set values
        if !self.voices.iter().any(|v| v.active) {
            self.snap_controls();
        }
        let vel = velocity.clamp(0.0, 1.0);
        let y_rest = if self.expr_y_bipolar { 0.5 } else { 0.0 };
        self.note_counter += 1;
        let target_midi = note as f32;
        self.last_pitch_hz = midi_to_hz(target_midi);
        if self.fx_params.x2[fx::X2_HYP + 2] >= 0.5 {
            self.fx.retrig_hyper();
        }

        if self.mono_like() {
            if let Some(pos) = self.mono_stack[..self.mono_stack_len].iter().position(|&n| n == note) {
                self.mono_stack.copy_within(pos + 1..self.mono_stack_len, pos);
                self.mono_stack_len -= 1;
            }
            let stack_cap = self.mono_stack.len();
            if self.mono_stack_len >= stack_cap {
                self.mono_stack.copy_within(1..stack_cap, 0);
                self.mono_stack_len = stack_cap - 1;
            }
            self.mono_stack[self.mono_stack_len] = note;
            self.mono_stack_len += 1;

            let prev = self.last_note_midi.replace(target_midi);
            self.note_alt = !self.note_alt;
            let starts = self.osc_note_phases();
            let v = &self.voices[0];
            let was_active = v.active;
            let overlap = v.active && v.held;
            let legato = self.legato && overlap;
            let (legato_on, inverted) = (self.legato, self.env_legato_inv);
            let retrig = move |ei: usize| !overlap || legato_on == inverted[ei];
            let glide = prev.is_some() && (self.porta_always || overlap);
            let from = match prev {
                Some(_) if glide && was_active => v.current_midi,
                Some(p) if glide => p,
                _ => target_midi,
            };
            let velo_from = if self.key_curves.velo_legato && overlap && glide {
                key_curves::velo_glide(v.velo_from, v.velocity, v.glide_pos)
            } else {
                vel
            };
            // ENV 1 restarting from START under a sounding note would drop its level at once: as a stolen
            // poly voice does, the sound fades out in the steal pool and the note starts under it from silence
            let spilled = was_active && retrig(0) && self.env_params[0].steal_restart;
            if spilled {
                self.spill_voice(0);
            }
            let fresh = !was_active || spilled;
            let v = &mut self.voices[0];
            v.velo_from = velo_from;
            v.begin_glide(from, target_midi, self.glide_ms, self.porta_scaled, self.sample_rate);
            v.active = true;
            v.held = true;
            v.note = note;
            v.velocity = vel;
            v.age = self.note_counter;
            if fresh {
                self.voices_active += 1;
            }
            self.newest_voice = 0;
            self.newest_dirty = false;
            v.stamp_note_on(
                self.note_counter,
                if self.note_alt { 1.0 } else { 0.0 },
                0.0,
                y_rest,
                legato,
            );
            // LEGATO holds an envelope on overlapping notes, Legato Inverted flips that; a retrigger of a
            // sounding voice leaves from the current level unless Voice Steal Retrigger restarts it
            for ei in 0..NUM_ENVS {
                if retrig(ei) {
                    v.envs[ei].note_on(!was_active || self.env_params[ei].steal_restart);
                    v.env_fresh = true;
                }
            }
            if !was_active {
                v.lfo_free_off = [0.0; NUM_LFOS];
            }
            if fresh {
                v.amp_slew = 0.0;
                v.fade = 1.0;
                v.fade_step = 0.0;
            }
            if spilled {
                v.filter1.reset();
                v.filter2.reset();
            }
            if !legato || spilled {
                for i in 0..3 {
                    let keep = osc_opts::keep_phase(&self.osc_params[i].opts, !fresh, self.legato);
                    v.oscs[i].note_on(&self.osc_params[i], &mut self.rng, keep);
                    if let Some(p) = starts[i] {
                        v.oscs[i].set_phases(p);
                    }
                }
                // A sounding voice keeps its sub phase, as the oscillators do: a reset would click
                if fresh {
                    v.sub.note_on();
                }
                v.noise.note_on();
            }
            if !legato {
                for (i, lfo) in v.lfos.iter_mut().enumerate() {
                    let lp = &self.lfo_params[i];
                    lfo.note_on(lp);
                    // a running FREE MONO LFO ignores note timing
                    if !(lp.trig == LfoTrig::Free && was_active) {
                        self.mono_lfos[i].note_on(lp);
                    }
                    if lp.trig == LfoTrig::Free {
                        lfo.phase = free_pos(self.lfo_free_phase[i], false, 0.0, lp.phase).0;
                    } else {
                        v.lfo_phase_off[i] = 0.0;
                        self.mono_lfo_phase_off[i] = 0.0;
                    }
                }
            }
            return;
        }

        // Polyphonic voice allocation: a free voice while under the POLY count, else steal by priority
        let same_note = if self.limit_same_note {
            self.voices.iter().position(|v| v.active && v.note == note)
        } else {
            None
        };
        let free = if self.active_voice_count() < self.poly.clamp(1, MAX_VOICES) {
            self.voices.iter().position(|v| !v.active)
        } else {
            None
        };
        let slot = same_note.or(free).unwrap_or_else(|| self.steal_slot());
        // Paraphonic LEGATO: a note under a held one joins the newest held voice's envelopes and LFOs
        let donor = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.active && v.held)
            .max_by_key(|(_, v)| v.age)
            .map(|(i, _)| i);
        let legato_note = self.legato && donor.is_some();
        let donor_envs = donor.map(|i| self.voices[i].envs);
        let donor_rows = donor.map(|i| (self.voices[i].since_on, self.voices[i].mod_slew));
        let donor_lfos = donor.map(|i| {
            let d = &self.voices[i];
            (d.lfos, d.lfo_phase_off, d.lfo_free_off)
        });

        let prev = self.last_note_midi.replace(target_midi);
        self.note_alt = !self.note_alt;
        let voice_index = self.voice_index_step();
        let glide = self.porta_always || self.voices.iter().any(|v| v.active && v.held);
        // A FREE MONO LFO ignores note timing while any other voice sounds: DELAY and RISE do not restart
        let sounding = self.voices.iter().enumerate().any(|(j, o)| j != slot && o.active);
        let starts = self.osc_note_phases();
        // A sounding voice is never cut or restarted in place: it fades out in the steal pool
        let stolen = self.voices[slot].active;
        if stolen {
            self.spill_voice(slot);
        }
        let v = &mut self.voices[slot];
        let was_active = v.active;
        let from = if glide {
            prev.unwrap_or(target_midi)
        } else {
            target_midi
        };
        v.begin_glide(from, target_midi, self.glide_ms, self.porta_scaled, self.sample_rate);
        v.active = true;
        v.held = true;
        v.note = note;
        v.velocity = vel;
        v.velo_from = vel;
        v.age = self.note_counter;
        if !was_active {
            self.voices_active += 1;
        }
        self.newest_voice = slot;
        self.newest_dirty = false;
        v.stamp_note_on(
            self.note_counter,
            if self.note_alt { 1.0 } else { 0.0 },
            voice_index,
            y_rest,
            false,
        );
        // Paraphonic LEGATO: the joining note takes over the donor's row DELAY clock and RISE/FALL state too
        if let (true, Some((since_on, slew))) = (legato_note, donor_rows) {
            v.since_on = since_on;
            v.mod_slew = slew;
        }
        for i in 0..3 {
            let keep = osc_opts::keep_phase(&self.osc_params[i].opts, was_active, self.legato);
            v.oscs[i].note_on(&self.osc_params[i], &mut self.rng, keep);
            if let Some(p) = starts[i] {
                v.oscs[i].set_phases(p);
            }
        }
        v.sub.note_on();
        v.noise.note_on();
        if !was_active {
            v.filter1.reset();
            v.filter2.reset();
        }
        for ei in 0..NUM_ENVS {
            match donor_envs {
                Some(d) if self.legato != self.env_legato_inv[ei] => v.envs[ei] = d[ei],
                _ => v.envs[ei].note_on(!stolen || self.env_params[ei].steal_restart),
            }
        }
        // A note that carries a stolen voice's level on fades in as that voice fades out; any other
        // starts from silence
        let carried = stolen
            && match donor_envs {
                Some(_) if self.legato != self.env_legato_inv[0] => true,
                _ => !self.env_params[0].steal_restart,
            };
        if carried {
            v.fade = 0.0;
            v.fade_step = 1.0 / (STEAL_FADE_S * self.sample_rate).max(1.0);
        } else {
            v.amp_slew = 0.0;
            v.fade = 1.0;
            v.fade_step = 0.0;
        }
        v.env_mod = [[0.0; ENV_MOD_FIELDS]; NUM_ENVS];
        v.env_fresh = true;
        v.lfo_mod = [[0.0; LFO_MOD_FIELDS]; NUM_LFOS];
        if let (true, Some((lfos, phase_off, free_off))) = (legato_note, donor_lfos) {
            v.lfos = lfos;
            v.lfo_phase_off = phase_off;
            v.lfo_free_off = free_off;
            return;
        }
        v.lfo_free_off = [0.0; NUM_LFOS];
        v.lfo_phase_off = [0.0; NUM_LFOS];
        for (i, lfo) in v.lfos.iter_mut().enumerate() {
            let lp = &self.lfo_params[i];
            lfo.note_on(lp);
            if lp.trig == LfoTrig::Free {
                lfo.phase = free_pos(self.lfo_free_phase[i], false, 0.0, lp.phase).0;
            }
            if !(lp.trig == LfoTrig::Free && sounding) {
                self.mono_lfos[i].note_on(lp);
                if lp.trig != LfoTrig::Free {
                    self.mono_lfo_phase_off[i] = 0.0;
                }
            }
        }
    }

    /// MONO, or POLY 1: one voice with the mono note stack, glide and legato rules.
    fn mono_like(&self) -> bool {
        self.mono_mode || self.poly <= 1
    }

    fn trigger_note_off(&mut self, note: u8, release_velocity: f32) {
        if self.mono_like() {
            // Voices started before POLY dropped to 1 still release normally
            for v in self.voices[1..]
                .iter_mut()
                .filter(|v| v.active && v.held && v.note == note)
            {
                v.held = false;
                v.release_velocity = release_velocity;
                v.envs.iter_mut().for_each(EnvState::note_off);
            }
            if let Some(pos) = self.mono_stack[..self.mono_stack_len].iter().position(|&n| n == note) {
                self.mono_stack.copy_within(pos + 1..self.mono_stack_len, pos);
                self.mono_stack_len -= 1;
            }
            if self.mono_stack_len > 0 {
                let prev_note = self.mono_stack[self.mono_stack_len - 1];
                let v = &mut self.voices[0];
                if v.note != prev_note {
                    v.note = prev_note;
                    let from = v.current_midi;
                    v.begin_glide(
                        from,
                        prev_note as f32,
                        self.glide_ms,
                        self.porta_scaled,
                        self.sample_rate,
                    );
                    v.held = true;
                    self.last_pitch_hz = midi_to_hz(prev_note as f32);
                }
            } else {
                let v = &mut self.voices[0];
                if v.held {
                    v.held = false;
                    v.release_velocity = release_velocity;
                    for env in &mut v.envs {
                        env.note_off();
                    }
                }
            }
            return;
        }
        for v in &mut self.voices {
            if v.active && v.held && v.note == note {
                v.held = false;
                v.release_velocity = release_velocity;
                for env in &mut v.envs {
                    env.note_off();
                }
            }
        }
    }

    pub fn all_notes_off(&mut self) {
        self.arp.clear();
        self.arp_bypass = [0; 2];
        self.arp_rate_mod = 0.0;
        self.arp_gate_mod = 0.0;
        self.arp_extra_mod = [0.0; modulation::ARP_EXTRA];
        self.mono_stack_len = 0;
        for v in &mut self.voices {
            v.held = false;
            for env in &mut v.envs {
                env.note_off();
            }
        }
        self.clip.panic();
        for c in self.clip_rack.iter_mut() {
            c.panic();
        }
        self.clip_held = [0; 128];
    }

    /// Host song position in beats (negative before the song start); HOST LFOs anchor their phase to it.
    pub fn set_song_position(&mut self, beats: f64) {
        if beats.is_finite() {
            self.song_beats = beats;
            self.song_secs = beats * 60.0 / self.bpm.clamp(40.0, 240.0) as f64;
        }
    }

    pub fn set_pattern_playing(&mut self, play: bool) {
        if self.pattern_playing && !play {
            self.all_notes_off();
        }
        if play && !self.pattern_playing {
            self.song_beats = 0.0;
            self.song_secs = 0.0;
        }
        self.pattern_playing = play;
        self.clip
            .set_transport(play, &self.clip_params, self.arp.held_len() > 0);
        if !play && self.clip.is_active() {
            // stop also ends a clip that keys launched and NOTE GATE off left running
            self.clip.stop();
        }
        if !play {
            self.stop_rack_clips(usize::MAX);
        }
    }

    /// Starts a bounce into `cap`: the pattern plays from its start for `bars` bars, then stops, and
    /// `tail_bars` bars of its release follow. Returns the take's length in frames.
    pub fn start_bounce(&mut self, cap: &mut capture::Capture, bars: f64, tail_bars: f64) -> u64 {
        let bar = (240.0 / self.bpm.max(1.0) as f64 * self.sample_rate as f64).round();
        let limit = resample::MAX_SAMPLE_FRAMES as f64;
        let main = (bar * bars.max(0.0)).min(limit) as u64;
        let tail = (bar * tail_bars.max(0.0)).min(limit - main as f64) as u64;
        self.set_pattern_playing(false);
        self.set_param(8, 1.0);
        cap.start_bounce(main, tail);
        main + tail
    }

    /// The audio callback's block: renders it into `cap` too, and stops the pattern on a bounce's frame.
    pub fn process_captured(&mut self, cap: &mut capture::Capture, out_l: &mut [f32], out_r: &mut [f32]) {
        let n = out_l.len().min(out_r.len());
        match cap.pattern_stop_in(n) {
            Some(k) => {
                if k > 0 {
                    self.process_block(&mut out_l[..k], &mut out_r[..k]);
                }
                self.set_param(8, 0.0);
                self.process_block(&mut out_l[k..n], &mut out_r[k..n]);
            }
            None => self.process_block(&mut out_l[..n], &mut out_r[..n]),
        }
        cap.push(&out_l[..n], &out_r[..n]);
    }

    /// Process a stereo block of `out_l.len()` samples.
    pub fn process_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        let slot = self.arp_rack_playing();
        if let Some(k) = slot {
            self.swap_arp_rack(k, true);
        }
        self.render_block(out_l, out_r);
        self.eq.analyzer.note_pitch_hz = self.voices.iter().any(|v| v.active).then_some(self.last_pitch_hz);
        if let Some(k) = slot {
            self.swap_arp_rack(k, false);
        }
    }

    fn render_block(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        self.sync_remap();
        if self.conv.inline {
            self.conv_service_inline();
        }
        let frames = out_l.len().min(out_r.len());
        self.release_auditions(frames);
        let sr = self.sample_rate;
        let mut clip_out = ClipOut::default();
        let mut arp_out = ArpOut::default();
        let porta_curve = self.porta_curve;
        let mut mix_g = self.mix.gains();
        let dt = 1.0 / sr;
        let mut lfo_used = [false; NUM_LFOS];
        let mut env_dest_used = false;
        let mut lfo_dest_used = false;
        let mut follow_used = false;
        let mut env_run: [EnvParams; NUM_ENVS] = core::array::from_fn(|i| self.env_params[i].resolved(self.bpm));
        let ctl_c = 1.0 - (-1.0 / (CTL_SMOOTH_S * sr)).exp();
        self.mod_rows_begin();
        let row_live: [bool; NUM_MOD_SLOTS] = core::array::from_fn(|s| self.row_live(s));
        let mut td = mod_dest::Plan::new(&self.mod_slots, &row_live);
        self.td_begin(&mut td);
        env_dest_used |= td.env;
        // Global FX destinations: the slots driving them and the distinct params, found once per block
        const NO_FX: u8 = u8::MAX;
        let mut fx_slot_dest = [NO_FX; NUM_MOD_SLOTS];
        let mut fx_slots = [0u8; NUM_MOD_SLOTS];
        let mut fx_n_slots = 0;
        let mut fx_dests = [(
            0u32,
            FxDest::Cont(FxModSpec {
                min: 0.0,
                max: 1.0,
                span: 1.0,
                log: false,
            }),
        ); NUM_MOD_SLOTS];
        let mut fx_n_dests = 0;
        let mut fx_keep = 0u16;
        for (si, slot) in self.mod_slots.iter().enumerate() {
            let spec = if !row_live[si] {
                None
            } else {
                fx_mod_spec(slot.dest)
                    .map(FxDest::Cont)
                    .or_else(|| fx_switch_spec(slot.dest).map(FxDest::Switch))
            };
            let Some(spec) = spec else {
                self.fx_mod_raw[si] = 0.0;
                self.fx_mod_smooth[si] = 0.0;
                self.fx_mod_hand[si] = 0.0;
                continue;
            };
            let k = match fx_dests[..fx_n_dests].iter().position(|d| d.0 == slot.dest) {
                Some(k) => k,
                None => {
                    fx_dests[fx_n_dests] = (slot.dest, spec);
                    fx_n_dests += 1;
                    fx_n_dests - 1
                }
            };
            fx_slot_dest[si] = k as u8;
            fx_slots[fx_n_slots] = si as u8;
            fx_n_slots += 1;
            fx_keep |= match slot.dest {
                273 => 1 << fx::M_DIST,
                276 | 279 => 1 << fx::M_HYPER,
                281 => 1 << fx::M_OTT,
                286 => 1 << fx::M_DELAY,
                2058 => fx::KEEP_BUS1,
                2060 => fx::KEEP_BUS2,
                _ => 0,
            };
        }
        let fx_smooth_c = 1.0 - (-1.0 / (FX_MOD_SMOOTH_S * sr)).exp();
        // Dynamic EQ destinations reached through its params, and which filters must follow every sample
        let mut eq_slot_dest = [NO_FX; NUM_MOD_SLOTS];
        let mut eq_dests = [0u32; NUM_MOD_SLOTS];
        let mut eq_n_dests = 0;
        let mut eq_slot = [false; NUM_MOD_SLOTS];
        let (mut eq_band_mask, mut eq_on_mask, mut eq_edges, mut eq_src_used) = (0u8, 0u8, false, false);
        for (si, slot) in self.mod_slots.iter().enumerate() {
            if slot.bypass || slot.source == ModSource::None {
                continue;
            }
            for src in [slot.source, slot.aux] {
                eq_src_used |= matches!(src.kind(), SourceKind::Eq(_));
            }
            if !row_live[si] {
                continue;
            }
            match slot.dest {
                401 | 402 | 408 => eq_band_mask = (1 << NUM_EQ_BANDS) - 1,
                412 | 413 | 415 | 416 | 419 | 420 => eq_edges = true,
                500..=709 => {
                    eq_band_mask |= 1 << ((slot.dest - 500) / 30);
                    if (slot.dest - 500) % 30 == 0 {
                        eq_on_mask |= 1 << ((slot.dest - 500) / 30);
                    }
                }
                _ => {}
            }
            if eq_mod_spec(slot.dest).is_some() {
                let k = match eq_dests[..eq_n_dests].iter().position(|&d| d == slot.dest) {
                    Some(k) => k,
                    None => {
                        eq_dests[eq_n_dests] = slot.dest;
                        eq_n_dests += 1;
                        eq_n_dests - 1
                    }
                };
                eq_slot_dest[si] = k as u8;
            }
            eq_slot[si] = eq_slot_dest[si] != NO_FX || is_eq_voice_dest(slot.dest);
        }
        for (si, &on) in eq_slot.iter().enumerate() {
            if !on {
                self.eq_mod_hold[si] = 0.0;
            }
        }
        let eq_any = eq_slot.contains(&true);
        self.eq.mod_band_mask = eq_band_mask;
        self.eq.mod_on_mask = eq_on_mask;
        self.eq.mod_edges = eq_edges;
        self.eq.mod_src_used = eq_src_used;
        let wheel_default = if self.wheel_routed() {
            0.0
        } else {
            presets::WHEEL_CUTOFF * modulation::CUTOFF_MOD_OCT
        };
        let mut live_slots = [0u8; NUM_MOD_SLOTS];
        let mut n_live = 0;
        for (si, &on) in row_live.iter().enumerate() {
            if on {
                live_slots[n_live] = si as u8;
                n_live += 1;
            }
        }
        // ModTargets fields a live row can write: only these are cleared between voices.
        // OSC pitch is always cleared: the coarse-pitch pass below accumulates into it.
        let mut mt_mask = 1 << MT_OSC_PITCH;
        for &si in &live_slots[..n_live] {
            if let Some(g) = mt_group(self.mod_slots[si as usize].dest) {
                mt_mask |= 1 << g;
            }
        }
        let mut mt_zero = [0u8; MT_GROUPS as usize];
        let mut mt_n_zero = 0;
        for g in 0..MT_GROUPS {
            if mt_mask & (1 << g) != 0 {
                mt_zero[mt_n_zero] = g;
                mt_n_zero += 1;
            }
        }
        let mut mt = ModTargets::default();
        let mut n = 0;
        for i in 0..self.eq_sw_n {
            let e = self.eq_sw[i];
            if eq_dests[..eq_n_dests].contains(&e.0) {
                self.eq_sw[n] = e;
                n += 1;
            }
        }
        self.eq_sw_n = n;
        // Switch states survive only while something still drives them
        let mut n = 0;
        for i in 0..self.fx_sw_n {
            let e = self.fx_sw[i];
            if fx_dests[..fx_n_dests].iter().any(|d| d.0 == e.0) {
                self.fx_sw[n] = e;
                n += 1;
            }
        }
        self.fx_sw_n = n;
        // FX params live for the whole block: the matrix only patches the fields it drives, so the hot
        // path restores those instead of copying the ~1 KB struct every sample.
        let mut fx_p = self.fx_params;
        fx_p.bpm = self.bpm;
        let fx_keytrack = fx_p.x2[fx::X2_DIST_KEYTRK] > 0.0 || fx_p.x2[fx::X2_FLT_KEYTRK] > 0.0;
        let mut fx_base_vals = [0.0_f32; NUM_MOD_SLOTS];
        for (k, (id, dest)) in fx_dests[..fx_n_dests].iter().enumerate() {
            fx_base_vals[k] = match dest {
                FxDest::Cont(_) => self.fx_params.mod_target(*id).map_or(0.0, |t| *t),
                FxDest::Switch(_) => self.fx_params.switch_value(*id),
            };
        }
        let mut mac_slots = [0u8; NUM_MOD_SLOTS];
        let mut n_mac = 0;
        for (si, slot) in self.mod_slots.iter().enumerate() {
            if slot.bypass || slot.dest == 0 {
                continue;
            }
            if (10..=17).contains(&slot.dest) && slot.source != ModSource::None {
                mac_slots[n_mac] = si as u8;
                n_mac += 1;
            }
            env_dest_used |= matches!(slot.dest, 200..=229 | 290..=297);
            lfo_dest_used |= (matches!(slot.dest, 230..=269 | 1100..=1159) && slot.dest % 10 >= 6)
                || (1360..=1399).contains(&slot.dest)
                || (modulation::LFO_BUS_PARAM_BASE..=LFO_BUS_PARAM_END).contains(&slot.dest);
            for src in [slot.source, slot.aux] {
                match src.kind() {
                    SourceKind::Follow(_) => follow_used = true,
                    k => {
                        if let Some(i) = k.lfo() {
                            lfo_used[i] = true;
                        }
                    }
                }
            }
        }
        // Slots reading only engine-wide sources keep driving FX and EQ while no voice sounds
        let glob_slot = self.global_slots();
        let (sc_taps, sc_mods) = self.sc_begin_block(&fx_dests[..fx_n_dests], &mut lfo_used);
        if !self.tail_render {
            let want = core::array::from_fn(|i| {
                let o = &self.osc_params[i];
                // An oscillator switched off keeps its table while its voices fade it out
                let on = o.enabled || self.voices.iter().any(|v| v.active && v.oscs[i].fading_out());
                (on && o.mode == OscMode::Wavetable).then_some(o.bank)
            });
            let idle = self.voices_active == 0 && self.out_quiet;
            self.wt_lib.begin_block(want, frames, sr, idle);
        }
        // Oscillator params as the voices read them: HOST BPM is stamped once per block, and a
        // voice copies them only when a matrix row actually moves an oscillator knob.
        let mut osc_base = self.osc_params;
        for (i, o) in osc_base.iter_mut().enumerate() {
            o.host_bpm = self.bpm;
            // Wavetable reads go through the oscillator's lane: its bank, or two while it crossfades
            if o.mode == OscMode::Wavetable {
                o.bank = wavetable::lane_index(i);
            }
        }
        let mut sub_base = self.sub_params;
        let mut noise_base = self.noise_params;
        let mut f1_base = self.filter1_params;
        let mut f2_base = self.filter2_params;
        let mut f_ex_base = self.filter_extra;
        let mut master_g = self.master_gain;
        // Knobs glide to where they were set; a preset load, a reset and a note from silence jump there
        let knob_goal = self.knob_targets(&mix_g);
        if self.knob_snap || (self.voices_active == 0 && self.out_quiet) {
            for (k, &g) in self.knobs.iter_mut().zip(&knob_goal) {
                k.reset(g);
            }
            self.knob_snap = false;
        } else {
            let n = (KNOB_SMOOTH_S * sr) as u32;
            for (k, &g) in self.knobs.iter_mut().zip(&knob_goal) {
                k.set_target(g, n);
            }
        }
        let mut knobs_live = self.knobs.iter().any(Smoother::is_smoothing);
        let mut knob_vals = knob_goal;
        // Smoothed FX knobs a matrix row also drives: the row's base value moves with the knob
        let mut fx_knob_dest = [NO_FX; KS_FX_N];
        for (i, d) in fx_knob_dest.iter_mut().enumerate() {
            if let Some(k) = fx_dests[..fx_n_dests].iter().position(|e| e.0 == fx_knob_id(i)) {
                *d = k as u8;
            }
        }
        let amp_lim = 1.0 / (ANTI_CLICK_S * sr).max(1.0);
        let dc_a = 1.0 - (-core::f64::consts::TAU * DC_SERVO_POLE_HZ / sr as f64).exp();
        let dc_k = core::f64::consts::TAU * DC_SERVO_HZ / sr as f64;
        let mut blk_peak = 0.0_f32;
        let x_taps = osc_opts::xmod_taps(&osc_base);
        let tail_mode: [LfoMode; NUM_LFOS] = core::array::from_fn(|li| self.lfo_params[li].mode);
        let tail_adv: [f32; NUM_LFOS] =
            core::array::from_fn(|li| LfoState::effective_rate_hz(&self.lfo_params[li], self.bpm) * dt);

        for s in 0..frames {
            if !self.tail_render {
                self.wt_lib.tick();
            }
            let tick16 = self.ctl_tick & 15 == 0;
            self.ctl_tick = self.ctl_tick.wrapping_add(1);
            self.seq_log.advance();
            if td.fields {
                self.td_tick(&td);
            }
            if !self.tail_render {
                let swing = mod_dest::arp_extra(0, self.clip_params.swing, self.arp_extra_mod[0]);
                if self.clip_trigger == seq_rack::TRIGGER_MONO {
                    self.mono_clip_launch();
                }
                if self.clip.needs_tick() {
                    let swing0 = self.clip_params.swing;
                    self.clip_params.swing = swing;
                    self.clip.tick(
                        &self.clip_params,
                        self.bpm,
                        sr,
                        self.song_beats,
                        &mut self.rng,
                        &mut clip_out,
                    );
                    self.clip_params.swing = swing0;
                    self.clip_events(&clip_out);
                    if self.clip.position >= 0.0 {
                        self.current_step = (self.clip.position * 0.5) as usize;
                    }
                }
                // the transport shows the selected slot: it ends with that slot's run or a switch to another
                if self.pattern_playing && !self.clip.transport_on() {
                    self.pattern_playing = false;
                    self.notices.push(8);
                }
                for k in 0..seqbank::SLOTS {
                    if k == self.clip_slot as usize || !self.clip_rack[k].needs_tick() {
                        continue;
                    }
                    let mut p = self.rack_clip_params(k);
                    p.swing = swing;
                    self.clip_rack[k].tick(&p, self.bpm, sr, self.song_beats, &mut self.rng, &mut clip_out);
                    self.clip_events(&clip_out);
                }
            }
            let rec_click = if self.tail_render { 0.0 } else { self.rec_step() };

            if self.arp_params.enabled && !self.tail_render {
                let clock = if self.any_clip_active() {
                    Some(self.song_beats)
                } else {
                    None
                };
                // Matrix offsets from the newest voice: applied for this tick only, the knobs keep their values
                let (rate0, gate0) = (self.arp_params.rate_idx, self.arp_params.gate);
                if self.arp_rate_mod != 0.0 {
                    self.arp_params.rate_idx = (rate0 as f32 + self.arp_rate_mod).round().clamp(0.0, 6.0) as u8;
                }
                if self.arp_gate_mod != 0.0 {
                    self.arp_params.gate = (gate0 + self.arp_gate_mod).clamp(0.01, 2.0);
                }
                let ap = &mut self.arp_params;
                let extra0 = [
                    ap.swing,
                    ap.rate_hz,
                    ap.chance,
                    ap.vel_decay,
                    ap.vel_target,
                    ap.pat.accent,
                ];
                if self.arp_extra_mod != [0.0; modulation::ARP_EXTRA] {
                    let m = &self.arp_extra_mod;
                    let at = |k: usize| mod_dest::arp_extra(k, extra0[k], m[k]);
                    [
                        ap.swing,
                        ap.rate_hz,
                        ap.chance,
                        ap.vel_decay,
                        ap.vel_target,
                        ap.pat.accent,
                    ] = core::array::from_fn(at);
                }
                self.arp
                    .tick(&self.arp_params, self.bpm, sr, clock, &mut self.rng, &mut arp_out);
                let ap = &mut self.arp_params;
                [
                    ap.swing,
                    ap.rate_hz,
                    ap.chance,
                    ap.vel_decay,
                    ap.vel_target,
                    ap.pat.accent,
                ] = extra0;
                self.arp_params.rate_idx = rate0;
                self.arp_params.gate = gate0;
                for k in 0..arp_out.n_off {
                    let n = self.kb.conform(arp_out.offs[k]);
                    self.seq_log.push(seqlog::SRC_ARP, n, 0.0);
                    self.trigger_note_off(n, 0.5);
                }
                for k in 0..arp_out.n_on {
                    let (n, vel) = arp_out.ons[k];
                    let n = self.kb.conform(n);
                    self.seq_log.push(seqlog::SRC_ARP, n, vel);
                    self.trigger_note_on(n, vel);
                    self.arp_last_note = n as i32;
                }
                self.lane_macros(arp_out.macro_mask, &arp_out.macros);
            }

            if knobs_live {
                knobs_live = false;
                for (x, k) in knob_vals.iter_mut().zip(self.knobs.iter_mut()) {
                    *x = k.tick();
                    knobs_live |= k.is_smoothing();
                }
                spread_knobs(
                    &knob_vals,
                    &mut osc_base,
                    &mut sub_base,
                    &mut noise_base,
                    &mut f1_base,
                    &mut f2_base,
                    &mut f_ex_base,
                    &mut env_run,
                    &mut mix_g,
                );
                master_g = knob_vals[KS_MASTER];
                for i in 0..KS_FX_N {
                    let x = knob_vals[KS_FX + i];
                    if let Some(t) = fx_p.mod_target(fx_knob_id(i)) {
                        *t = x;
                    }
                    if fx_knob_dest[i] != NO_FX {
                        fx_base_vals[fx_knob_dest[i] as usize] = x;
                    }
                }
            }
            // Bus, MAIN and DIRECT level rows ride the smoothed faders for this sample
            let mix_g = if td.out {
                td.out_gains(&self.td_hold, mix_g)
            } else {
                mix_g
            };

            let mut synth_l = 0.0_f32;
            let mut synth_r = 0.0_f32;
            let mut direct_l = 0.0_f32;
            let mut direct_r = 0.0_f32;
            let mut bus = [[0.0_f32; 2]; 2];

            // Aggregate EQ modulations from active primary voice
            let mut eq_shift_mod = 0.0_f32;
            let mut eq_band_freq_st = [0.0_f32; NUM_EQ_BANDS];
            let mut eq_band_gain_db = [0.0_f32; NUM_EQ_BANDS];
            let mut eq_band_dyn_db = [0.0_f32; NUM_EQ_BANDS];
            let mut eq_age = None;
            let mut captured_vis = false;
            let mut vis_age = 0;
            for (m, &t) in self.ctl_macros.iter_mut().zip(&self.macros) {
                follow(m, t, ctl_c);
            }
            follow(&mut self.ctl_wheel, self.params.mod_wheel(), ctl_c);
            let wheel_oct = self.ctl_wheel * wheel_default;
            for &si in &live_slots[..n_live] {
                let m = &self.mod_slots[si as usize];
                let rt = &mut self.mod_rt[si as usize];
                if self.fx_mod_exact {
                    rt.gain = m.amount * m.output;
                } else {
                    follow(&mut rt.gain, m.amount * m.output, fx_smooth_c);
                }
            }
            follow(&mut self.ctl_aftertouch, self.params.aftertouch(), ctl_c);
            follow(&mut self.ctl_bend, self.pitch_wheel, ctl_c);
            let pitch_bend_src = 0.5 + 0.5 * self.ctl_bend.clamp(-1.0, 1.0);

            self.song_beats += (self.bpm.clamp(40.0, 240.0) / 60.0 * dt) as f64;
            self.song_secs += dt as f64;
            if sc_taps != 0 {
                self.fx.sc.taps = [[0.0; 2]; sidechain::NUM_TAPS];
            }
            let mut mono_vals = [0.0_f32; NUM_LFOS];
            let mut mono_vals_y = [0.0_f32; NUM_LFOS];
            for li in 0..NUM_LFOS {
                let lp = &self.lfo_params[li];
                let swing = if lp.swing && lp.bpm_sync {
                    self.arp_params.swing
                } else {
                    0.0
                };
                let sdiv = modulation::SWING_DIV_BEATS[self.swing_div as usize];
                let prev_pos = (self.lfo_free_phase[li] + lp.phase as f64).fract();
                let cycles = if lp.bpm_sync && lp.host {
                    modulation::swing_beats(self.song_beats, swing, sdiv) / modulation::sync_beats(lp) as f64
                } else if lp.host {
                    self.song_secs * LfoState::effective_rate_hz(lp, self.bpm) as f64
                } else {
                    let hz = LfoState::effective_rate_hz(lp, self.bpm)
                        * modulation::swing_rate(self.song_beats, swing, sdiv);
                    self.lfo_free_phase[li] + hz as f64 * dt as f64 + if self.lfo_free_odd[li] { 1.0 } else { 0.0 }
                };
                self.lfo_free_phase[li] = cycles - cycles.floor();
                self.lfo_free_odd[li] = cycles.floor() as i64 & 1 == 1;
                let pos = (self.lfo_free_phase[li] + lp.phase as f64).fract();
                if lp.mode == LfoMode::SampleAndHold && (pos < prev_pos || self.lfo_free_sh[li] < 0.0) {
                    self.lfo_free_sh[li] = self.rng.next_f32();
                }
                if lp.mono && lfo_used[li] {
                    let rate_k = self.mono_lfo_rate_knob[li];
                    let rate_mul = if rate_k != 0.0 {
                        modulation::lfo_rate_mod_mul(lp, rate_k)
                    } else {
                        1.0
                    } * modulation::swing_rate(self.song_beats, swing, sdiv);
                    if lp.trig == LfoTrig::Free {
                        let off = self.mono_lfo_free_off[li];
                        let (p, odd) = free_pos(self.lfo_free_phase[li], self.lfo_free_odd[li], off, lp.phase);
                        self.mono_lfos[li].set_free_position(p, odd);
                        if rate_k == 0.0 && off == 0.0 {
                            self.mono_lfos[li].set_free_sh(self.lfo_free_sh[li]);
                        }
                    }
                    mono_vals[li] = if lfo_dest_used {
                        let m = &self.mono_lfo_mod[li];
                        let off = if lp.trig == LfoTrig::Free {
                            m[modulation::LFO_MOD_PHASE]
                        } else {
                            m[modulation::LFO_MOD_PHASE] - self.mono_lfo_phase_off[li]
                        };
                        if off != 0.0 {
                            self.mono_lfos[li].phase = (self.mono_lfos[li].phase + off as f64).rem_euclid(1.0);
                        }
                        self.mono_lfo_phase_off[li] = m[modulation::LFO_MOD_PHASE];
                        self.mono_lfos[li].tick_mod(lp, Some(m), self.bpm, dt, rate_mul, &mut self.rng)
                    } else {
                        self.mono_lfos[li].tick(lp, self.bpm, dt, rate_mul, &mut self.rng)
                    };
                    mono_vals_y[li] = self.mono_lfos[li].y_out;
                    if lp.trig == LfoTrig::Free && rate_k != 0.0 {
                        let gain =
                            LfoState::effective_rate_hz(lp, self.bpm) as f64 * (rate_mul - 1.0) as f64 * dt as f64;
                        self.mono_lfo_free_off[li] = (self.mono_lfo_free_off[li] + gain).rem_euclid(1.0);
                    }
                }
            }
            let active_voices = if self.mono_mode {
                1.0
            } else {
                (self.active_voice_count() as f32 / self.poly.clamp(1, MAX_VOICES) as f32).min(1.0)
            };
            if self.newest_dirty {
                self.refresh_newest_voice();
            }
            // FX run once on the voice sum, so per-voice sources reach them from the newest voice only
            let fx_voice = if fx_n_slots > 0 || sc_mods != 0 {
                self.newest_voice
            } else {
                usize::MAX
            };
            let fx_handoff = fx_voice != usize::MAX && self.voices[fx_voice].age != self.fx_mod_note;
            if fx_handoff {
                self.fx_mod_note = self.voices[fx_voice].age;
            }
            for (vi, v) in self.voices.iter_mut().chain(self.steal_tails.iter_mut()).enumerate() {
                if !v.active {
                    continue;
                }
                // Steal crossfade: a stolen voice ends with its fade
                if v.fade_step != 0.0 {
                    v.fade += v.fade_step;
                    if v.fade >= 1.0 {
                        v.fade = 1.0;
                        v.fade_step = 0.0;
                    } else if v.fade <= 0.0 {
                        v.fade = 1.0;
                        v.fade_step = 0.0;
                        v.active = false;
                        continue;
                    }
                }
                // Portamento / Glide
                if v.glide_pos < 1.0 {
                    v.glide_pos += v.glide_inc;
                    v.current_midi = if v.glide_pos >= 1.0 {
                        v.target_midi
                    } else {
                        v.glide_from
                            + (v.target_midi - v.glide_from)
                                * porta_shape(v.glide_pos, v.glide.curve.unwrap_or(porta_curve))
                    };
                }

                // Process Envelopes
                let env_rerun = env_dest_used && v.env_fresh;
                let env_before = if env_rerun { Some(v.envs) } else { None };
                v.env_fresh = false;
                let mut env_vals = [0.0_f32; NUM_ENVS];
                for ei in 0..NUM_ENVS {
                    env_vals[ei] = if env_dest_used {
                        v.envs[ei].process(&env_with_mod(&env_run[ei], &v.env_mod[ei]), sr, ei == 0)
                    } else {
                        v.envs[ei].process(&env_run[ei], sr, ei == 0)
                    };
                }
                let mut amp_env = env_vals[0];
                // The squared curve is only the amp law; as a source ENV 1 is the drawn level
                env_vals[0] = v.envs[0].value;
                if !v.envs[0].is_active() {
                    // An envelope that ends above silence (a 0 ms release) leaves the amp slew to finish
                    if v.amp_slew <= AMP_SLEW_END {
                        v.active = false;
                        if vi < MAX_VOICES {
                            self.voices_active = self.voices_active.saturating_sub(1);
                            if vi == self.newest_voice {
                                self.newest_dirty = true;
                            }
                        }
                        continue;
                    }
                    amp_env = 0.0;
                }

                // Process LFOs: unrouted ones only tick every 16th sample to feed the display
                let mut lfo_vals = [0.0_f32; NUM_LFOS];
                let mut lfo_vals_y = [0.0_f32; NUM_LFOS];
                for li in 0..NUM_LFOS {
                    if lfo_used[li] && self.lfo_params[li].mono {
                        lfo_vals[li] = mono_vals[li];
                        lfo_vals_y[li] = mono_vals_y[li];
                        v.lfos[li].x_vis = self.mono_lfos[li].x_vis;
                        v.lfos[li].y_vis = self.mono_lfos[li].y_vis;
                    } else if lfo_used[li] {
                        let rate_k = v.lfo_rate_knob[li];
                        let lp = &self.lfo_params[li];
                        let swing = if lp.swing && lp.bpm_sync {
                            self.arp_params.swing
                        } else {
                            0.0
                        };
                        let rate_mul = if rate_k != 0.0 {
                            modulation::lfo_rate_mod_mul(lp, rate_k)
                        } else {
                            1.0
                        } * modulation::swing_rate(
                            self.song_beats,
                            swing,
                            modulation::SWING_DIV_BEATS[self.swing_div as usize],
                        );
                        if lp.trig == LfoTrig::Free {
                            let off = v.lfo_free_off[li];
                            let (p, odd) = free_pos(self.lfo_free_phase[li], self.lfo_free_odd[li], off, lp.phase);
                            v.lfos[li].set_free_position(p, odd);
                            if rate_k == 0.0 && off == 0.0 {
                                v.lfos[li].set_free_sh(self.lfo_free_sh[li]);
                            }
                        }
                        lfo_vals[li] = if lfo_dest_used {
                            let m = &v.lfo_mod[li];
                            let off = if lp.trig == LfoTrig::Free {
                                m[modulation::LFO_MOD_PHASE]
                            } else {
                                m[modulation::LFO_MOD_PHASE] - v.lfo_phase_off[li]
                            };
                            if off != 0.0 {
                                v.lfos[li].phase = (v.lfos[li].phase + off as f64).rem_euclid(1.0);
                            }
                            v.lfo_phase_off[li] = m[modulation::LFO_MOD_PHASE];
                            v.lfos[li].tick_mod(lp, Some(m), self.bpm, dt, rate_mul, &mut self.rng)
                        } else {
                            v.lfos[li].tick(lp, self.bpm, dt, rate_mul, &mut self.rng)
                        };
                        lfo_vals_y[li] = v.lfos[li].y_out;
                        if lp.trig == LfoTrig::Free && rate_k != 0.0 {
                            let gain =
                                LfoState::effective_rate_hz(lp, self.bpm) as f64 * (rate_mul - 1.0) as f64 * dt as f64;
                            v.lfo_free_off[li] = (v.lfo_free_off[li] + gain).rem_euclid(1.0);
                        }
                    } else if tick16 {
                        let lp = &self.lfo_params[li];
                        if lp.trig == LfoTrig::Free {
                            let (p, _) = free_pos(self.lfo_free_phase[li], self.lfo_free_odd[li], 0.0, lp.phase);
                            v.lfos[li].sync_free(p, self.lfo_free_sh[li]);
                        }
                        v.lfos[li].tick(&self.lfo_params[li], self.bpm, dt * 16.0, 1.0, &mut self.rng);
                    }
                }

                if !captured_vis || v.age > vis_age {
                    captured_vis = true;
                    vis_age = v.age;
                    self.last_pitch_hz =
                        midi_to_hz(v.current_midi + self.tuning.offset(v.current_midi) + self.pitch_bend_st);
                    self.env_vis = env_vals;
                    for li in 0..NUM_LFOS {
                        self.lfo_vis_x[li] = v.lfos[li].x_vis;
                        self.lfo_vis_y[li] = v.lfos[li].y_vis;
                    }
                }

                // Evaluate Modulation Matrix: destinations are parameter ids
                for &g in &mt_zero[..mt_n_zero] {
                    mt_clear(&mut mt, g);
                }
                let mut osc_mod: Option<[OscParams; 3]> = None;
                let mut sub_mod: Option<SubParams> = None;
                let mut noise_mod: Option<NoiseParams> = None;
                let mut f1_mod: Option<SynthFilterParams> = None;
                let mut f2_mod: Option<SynthFilterParams> = None;
                let mut f_ex_mod: Option<[FilterExtra; 2]> = None;
                let note_pos = if self.note_follows_porta {
                    v.current_midi
                } else {
                    v.target_midi
                };
                v.since_on += dt;
                let mut ctx = SourceCtx {
                    envs: &env_vals,
                    lfos: &lfo_vals,
                    lfos_y: &lfo_vals_y,
                    macros: &self.ctl_macros,
                    velocity: self.key_curves.apply(
                        key_curves::KEY_VELO,
                        key_curves::velo_glide(v.velo_from, v.velocity, v.glide_pos),
                    ),
                    note_norm: self
                        .key_curves
                        .apply(key_curves::KEY_NOTE, (note_pos / 127.0).clamp(0.0, 1.0)),
                    mod_wheel: self.ctl_wheel,
                    aftertouch: self.ctl_aftertouch,
                    pitch_bend: pitch_bend_src,
                    note_rand: v.note_rand,
                    rand_seed: v.rand_seed,
                    note_alt: v.note_alt,
                    release_velocity: v.release_velocity,
                    active_voices,
                    eq: &self.eq.mod_src,
                    poly_at: v.poly_at,
                    note_expr: v.note_expr,
                    voice_index: v.voice_index,
                    follow: v.follow,
                    since_on: v.since_on,
                    beat_s: 60.0 / self.bpm.clamp(20.0, 999.0),
                };
                let is_vis = vis_age == v.age;
                // Macros can be destinations: resolve them first so slots reading a macro see the result
                let macros;
                if n_mac > 0 {
                    let live = if is_vis { Some(&mut self.mod_live) } else { None };
                    macros = resolve_macros(
                        &self.mod_slots,
                        &mac_slots[..n_mac],
                        &self.ctl_macros,
                        &ctx,
                        &self.mod_curves,
                        &self.mod_rt,
                        &mut v.mod_slew,
                        dt,
                        live,
                    );
                    ctx.macros = &macros;
                }
                let mut any_param_mod = false;
                let mut td_off = [0.0_f32; NUM_MOD_SLOTS];
                // Global destinations (EQ, mono LFOs) follow the newest voice
                let newest = eq_age.map_or(true, |a| v.age > a);
                let eq_newest = eq_any && newest;
                if env_dest_used {
                    v.env_mod = [[0.0; ENV_MOD_FIELDS]; NUM_ENVS];
                }
                if lfo_dest_used {
                    v.lfo_mod = [[0.0; LFO_MOD_FIELDS]; NUM_LFOS];
                }
                for &si in &live_slots[..n_live] {
                    let si = si as usize;
                    let slot = &self.mod_slots[si];
                    if (10..=17).contains(&slot.dest) {
                        continue;
                    }
                    if fx_slot_dest[si] != NO_FX {
                        if vi == fx_voice {
                            let val = slot_value(
                                slot,
                                &self.mod_rt[si],
                                &ctx,
                                &self.mod_curves[si],
                                &mut v.mod_slew[si],
                                dt,
                            );
                            self.fx_mod_raw[si] = val;
                            self.mod_live[si] = val;
                        }
                        continue;
                    }
                    let val = slot_value(
                        slot,
                        &self.mod_rt[si],
                        &ctx,
                        &self.mod_curves[si],
                        &mut v.mod_slew[si],
                        dt,
                    );
                    if is_vis {
                        self.mod_live[si] = val;
                    }
                    if eq_newest && eq_slot[si] {
                        self.eq_mod_hold[si] = val;
                    }
                    if eq_slot_dest[si] != NO_FX {
                        continue;
                    }
                    let tk = td.dest_of(si);
                    if tk != mod_dest::NO_DEST {
                        if !td.is_global(tk) {
                            td_off[tk as usize] += val;
                        } else if newest {
                            self.td_hold[si] = val;
                        }
                        continue;
                    }
                    let id = slot.dest;
                    match id {
                        4 => mt.pitch_st += val * 48.0,
                        3700..=3702 => mt.osc_coarse_st[(id - 3700) as usize] += val * 128.0,
                        10..=17 => {}
                        100..=159 => {
                            let oi = ((id - 100) / 20) as usize;
                            match (id - 100) % 20 {
                                3 => mt.osc_oct[oi] += val * 8.0,
                                4 => mt.osc_semi[oi] += val * 24.0,
                                5 => mt.osc_pitch_st[oi] += val * 2.0,
                                6 => mt.osc_wt[oi] += val,
                                8 => {
                                    lazy_copy(&mut osc_mod, &osc_base)[oi].detune += val;
                                    any_param_mod = true;
                                }
                                9 => {
                                    lazy_copy(&mut osc_mod, &osc_base)[oi].blend += val;
                                    any_param_mod = true;
                                }
                                10 => {
                                    lazy_copy(&mut osc_mod, &osc_base)[oi].spread += val;
                                    any_param_mod = true;
                                }
                                14 => mt.osc_w1[oi] += val,
                                16 => mt.osc_w2[oi] += val,
                                17 => {
                                    lazy_copy(&mut osc_mod, &osc_base)[oi].pan += val * 2.0;
                                    any_param_mod = true;
                                }
                                18 => mt.osc_level[oi] += val * 1.25,
                                _ => {}
                            }
                        }
                        163 => {
                            lazy_copy(&mut sub_mod, &sub_base).level += val * 1.25;
                            any_param_mod = true;
                        }
                        164 => {
                            lazy_copy(&mut sub_mod, &sub_base).pan += val * 2.0;
                            any_param_mod = true;
                        }
                        172 => {
                            lazy_copy(&mut noise_mod, &noise_base).level += val;
                            any_param_mod = true;
                        }
                        173 => {
                            lazy_copy(&mut noise_mod, &noise_base).pitch += val;
                            any_param_mod = true;
                        }
                        176 => {
                            let n = lazy_copy(&mut noise_mod, &noise_base);
                            n.color = (n.color + val).clamp(0.0, 1.0);
                            any_param_mod = true;
                        }
                        177 => {
                            let n = lazy_copy(&mut noise_mod, &noise_base);
                            n.pan = (n.pan + val * 2.0).clamp(-1.0, 1.0);
                            any_param_mod = true;
                        }
                        182 => mt.f1_cutoff_oct += val * modulation::CUTOFF_MOD_OCT,
                        183 => mt.f1_res += val * 0.98,
                        192 => mt.f2_cutoff_oct += val * modulation::CUTOFF_MOD_OCT,
                        193 => mt.f2_res += val * 0.98,
                        188 | 198 => {
                            lazy_copy(&mut f_ex_mod, &f_ex_base)[(id / 190) as usize].pan += val;
                            any_param_mod = true;
                        }
                        184..=186 | 194..=196 => {
                            let f = if id < 190 {
                                lazy_copy(&mut f1_mod, &f1_base)
                            } else {
                                lazy_copy(&mut f2_mod, &f2_base)
                            };
                            match id % 10 {
                                4 => f.drive += val,
                                5 => f.fat += val,
                                _ => f.mix += val,
                            }
                            any_param_mod = true;
                        }
                        230..=269 | 1100..=1159 => {
                            let (li, k) = lfo_field(id);
                            if k == 3 {
                                mt.lfo_rate_knob[li] += val;
                            } else if k >= 6 {
                                v.lfo_mod[li][modulation::LFO_MOD_SMOOTH + (k - 6) as usize] += val;
                            }
                        }
                        modulation::LFO_BUS_PARAM_BASE..=LFO_BUS_PARAM_END => {
                            let b = (id - modulation::LFO_BUS_PARAM_BASE) as usize;
                            v.lfo_mod[b / 8][modulation::LFO_MOD_BUS + b % 8] += val;
                        }
                        1360..=1399 => {
                            let li = ((id - 1360) / 4) as usize;
                            let k = ((id - 1360) % 4) as usize;
                            v.lfo_mod[li][modulation::LFO_MOD_DEPTH + k] += val;
                        }
                        // 1502 is the legacy RATE DIVISION (only read by `apply_legacy`), 1902 the live
                        // rate index: rows on either drive the index the arp actually ticks with.
                        1502 | 1902 => mt.arp_rate += val * 6.0,
                        1504 => mt.arp_gate += val * 2.0,
                        1505 | 1903 | 1912 | 1921 | 1922 | 5017 => {
                            if let Some(k) = modulation::arp_extra_slot(id) {
                                mt.arp_extra[k] += val;
                            }
                        }
                        2330 | 2331 => {
                            let f = &mut mt.f_level_db[(id - 2330) as usize];
                            *f = (*f + val * 48.0).clamp(-48.0, 48.0);
                        }
                        200..=229 | 290..=297 => {
                            let ei = if id >= 290 { 3 } else { ((id - 200) / 10) as usize };
                            if let Some(m) = v.env_mod[ei].get_mut((id % 10) as usize) {
                                *m += val;
                            }
                        }
                        _ if eq_slot[si] => eq_voice_mod(&mut mt, id, val),
                        _ => {}
                    }
                }
                let mut vk = mod_dest::VoiceKnobs::new(self.glide_ms, porta_curve, self.velo_amp);
                if td.voice {
                    td.apply_voice(
                        &td_off,
                        &mut osc_mod,
                        &osc_base,
                        [(&mut f1_mod, &f1_base), (&mut f2_mod, &f2_base)],
                        &mut v.env_mod,
                        &mix_g,
                        &mut vk,
                    );
                }
                td.glide(v, &vk, sr);
                let mix_g = vk.mix.as_ref().unwrap_or(&mix_g);
                if let Some(env_before) = env_before {
                    v.envs = env_before;
                    for ei in 0..NUM_ENVS {
                        let x = v.envs[ei].process(&env_with_mod(&env_run[ei], &v.env_mod[ei]), sr, ei == 0);
                        if ei == 0 {
                            amp_env = x;
                        }
                    }
                }
                mt.pitch_st = (self.pitch_bend_st + mt.pitch_st).clamp(-24.0, 24.0) - self.pitch_bend_st;
                for (o, st) in osc_mod
                    .as_ref()
                    .unwrap_or(&osc_base)
                    .iter()
                    .zip(mt.osc_pitch_st.iter_mut())
                {
                    let fine = o.fine_cents * 0.01;
                    *st = (fine + *st).clamp(-1.0, 1.0) - fine;
                }
                for ((st, c), m) in mt.osc_pitch_st.iter_mut().zip(self.osc_coarse_st).zip(mt.osc_coarse_st) {
                    *st += (c + m).clamp(-64.0, 64.0);
                }
                // OCT and SEM move in whole steps within their own ranges
                for (i, o) in osc_mod.as_ref().unwrap_or(&osc_base).iter().enumerate() {
                    let (oct, semi) = (o.octave as f32, o.semitone as f32);
                    let d_oct = (oct + mt.osc_oct[i]).round().clamp(-4.0, 4.0) - oct;
                    let d_semi = (semi + mt.osc_semi[i]).round().clamp(-12.0, 12.0) - semi;
                    mt.osc_pitch_st[i] += 12.0 * d_oct + d_semi;
                }
                if lfo_dest_used {
                    // PHASE moves inside its knob's 0..1 travel: a full row is not a whole cycle back to the start
                    for (m, lp) in v.lfo_mod.iter_mut().zip(&self.lfo_params) {
                        let p = &mut m[modulation::LFO_MOD_PHASE];
                        *p = (lp.phase + *p).clamp(0.0, 1.0) - lp.phase;
                    }
                }
                v.lfo_rate_knob = mt.lfo_rate_knob;
                if newest {
                    self.mono_lfo_rate_knob = mt.lfo_rate_knob;
                    // The arp ticks before the voices: its offsets land on the next sample
                    self.arp_rate_mod = mt.arp_rate;
                    self.arp_gate_mod = mt.arp_gate;
                    self.arp_extra_mod = mt.arp_extra;
                    if lfo_dest_used {
                        self.mono_lfo_mod = v.lfo_mod;
                    }
                }
                if any_param_mod {
                    if let Some(p) = &mut osc_mod {
                        for o in p.iter_mut() {
                            o.detune = o.detune.clamp(0.0, 1.0);
                            o.blend = o.blend.clamp(0.0, 1.0);
                            o.spread = o.spread.clamp(0.0, 1.0);
                            o.pan = o.pan.clamp(-1.0, 1.0);
                        }
                    }
                    if let Some(p) = &mut sub_mod {
                        p.level = p.level.clamp(0.0, 1.25);
                        p.pan = p.pan.clamp(-1.0, 1.0);
                    }
                    if let Some(p) = &mut noise_mod {
                        p.level = p.level.clamp(0.0, 1.0);
                        p.pitch = p.pitch.clamp(0.0, 1.0);
                        p.color = p.color.clamp(0.0, 1.0);
                        p.pan = p.pan.clamp(-1.0, 1.0);
                    }
                    for f in [&mut f1_mod, &mut f2_mod].into_iter().flatten() {
                        f.drive = f.drive.clamp(0.0, 1.0);
                        f.fat = f.fat.clamp(0.0, 1.0);
                        f.mix = f.mix.clamp(0.0, 1.0);
                    }
                    if let Some(p) = &mut f_ex_mod {
                        for e in p.iter_mut() {
                            e.pan = e.pan.clamp(0.0, 1.0);
                        }
                    }
                }
                let osc_p: &[OscParams; 3] = osc_mod.as_ref().unwrap_or(&osc_base);
                let sub_p: &SubParams = sub_mod.as_ref().unwrap_or(&sub_base);
                let noise_p: &NoiseParams = noise_mod.as_ref().unwrap_or(&noise_base);
                let f1_p: &SynthFilterParams = f1_mod.as_ref().unwrap_or(&f1_base);
                let f2_p: &SynthFilterParams = f2_mod.as_ref().unwrap_or(&f2_base);
                let f_ex: &[FilterExtra; 2] = f_ex_mod.as_ref().unwrap_or(&f_ex_base);

                // The EQ is global: it follows the newest voice, like the FX
                if newest {
                    eq_age = Some(v.age);
                    eq_shift_mod = mt.eq_shift_st;
                    eq_band_freq_st = mt.eq_band_freq_st;
                    eq_band_gain_db = mt.eq_band_gain_db;
                    eq_band_dyn_db = mt.eq_band_dyn_db;
                }

                if vi == fx_voice && sc_mods != 0 {
                    sidechain::sc_mod_values(&mut self.fx.sc.mod_vals, sc_mods, &ctx);
                }
                for (k, o) in v.oscs.iter_mut().enumerate() {
                    o.key_tap = sc_taps & (1 << (sidechain::SRC_OSC_A as usize + k)) != 0;
                    o.mod_tap = x_taps & (1 << k) != 0;
                    o.ms_slot = k as u8;
                    (o.ms.key, o.ms.vel, o.ms.held) = (v.note, v.velocity, v.held);
                }
                v.sub.key_tap = sc_taps & (1 << sidechain::SRC_SUB) != 0 || x_taps & (1 << osc_opts::XSRC_SUB) != 0;
                v.noise.key_tap =
                    sc_taps & (1 << sidechain::SRC_NOISE) != 0 || x_taps & (1 << osc_opts::XSRC_NOISE) != 0;

                let tuned = v.current_midi + self.tuning.offset(v.current_midi);
                let base_freq = midi_to_hz(tuned + self.pitch_bend_st + mt.pitch_st);
                let bases: [f32; 3] =
                    core::array::from_fn(|k| osc_opts::base_freq(&osc_p[k], tuned, self.pitch_bend_st, mt.pitch_st));
                let pitch_off = osc_opts::pitch_offsets(osc_p, &bases, &mt.osc_pitch_st);
                // B, then A, then C: a source rendered earlier this sample is read now, any other one sample late
                let mut osc_out = [(0.0_f32, 0.0_f32); 3];
                for k in [1, 0, 2] {
                    let xm = osc_opts::slot_inputs(&osc_p[k].opts, &v.xmod_bus());
                    osc_out[k] = v.oscs[k].process_sample_x(
                        &osc_p[k],
                        bases[k],
                        mt.osc_pitch_st[k] + pitch_off[k],
                        mt.osc_wt[k],
                        mt.osc_w1[k],
                        mt.osc_w2[k],
                        mt.osc_level[k],
                        xm,
                        &self.wt_lib,
                        &self.sample_lib,
                        sr,
                        &mut self.rng,
                    );
                }
                let [(oa_l, oa_r), (ob_l, ob_r), (oc_l, oc_r)] = osc_out;
                let (sub_l, sub_r) = v.sub.process_sample(sub_p, base_freq, 0.0, sr);
                let (noi_l, noi_r) = v.noise.process_sample(noise_p, &self.noise_sample, sr, &mut self.rng);

                // Route sources into Filter 1, Filter 2, Main FX, or Direct Out (the reference synth routing!)
                let mut f1_l = 0.0_f32;
                let mut f1_r = 0.0_f32;
                let mut f2_l = 0.0_f32;
                let mut f2_r = 0.0_f32;
                let mut main_l = 0.0_f32;
                let mut main_r = 0.0_f32;
                let mut dir_l = 0.0_f32;
                let mut dir_r = 0.0_f32;

                let sources = [
                    (sub_l, sub_r, self.sub_route),
                    (oa_l, oa_r, self.osc_params[0].route),
                    (ob_l, ob_r, self.osc_params[1].route),
                    (oc_l, oc_r, self.osc_params[2].route),
                    (noi_l, noi_r, self.noise_params.route),
                ];
                let mut vbus = [[0.0_f32; 2]; 2];
                for (i, (sl, sr_val, route)) in sources.into_iter().enumerate() {
                    match route {
                        OscRoute::Filter1 => {
                            f1_l += sl;
                            f1_r += sr_val;
                        }
                        OscRoute::Filter2 => {
                            f2_l += sl;
                            f2_r += sr_val;
                        }
                        OscRoute::BothFilters => {
                            let (g1, g2) = mix_g.balance[i];
                            f1_l += sl * g1;
                            f1_r += sr_val * g1;
                            f2_l += sl * g2;
                            f2_r += sr_val * g2;
                        }
                        OscRoute::MainFx => {
                            main_l += sl;
                            main_r += sr_val;
                        }
                        OscRoute::DirectOut => {
                            dir_l += sl;
                            dir_r += sr_val;
                        }
                        OscRoute::None => {}
                    }
                    if mix_g.any_send {
                        for (b, acc) in vbus.iter_mut().enumerate() {
                            acc[0] += sl * mix_g.send[i][b];
                            acc[1] += sr_val * mix_g.send[i][b];
                        }
                    }
                }

                // Dual Filters (Series or Parallel), each with its own level, sends and output
                let (pf1_l, pf1_r) = v.filter1.process(
                    f1_l,
                    f1_r,
                    f1_p,
                    &f_ex[0],
                    mt.f1_cutoff_oct + wheel_oct,
                    mt.f1_res,
                    v.current_midi,
                    sr,
                );
                let f1_key = (pf1_l, pf1_r);
                let f1_gain = mixer::fader_offset(mix_g.filter[0], mt.f_level_db[0], mixer::FILTER_LEVEL_MIN_DB, 12.0);
                let (pf1_l, pf1_r) = (pf1_l * f1_gain, pf1_r * f1_gain);
                let (f2_in_l, f2_in_r) = if self.filter_series {
                    (pf1_l + f2_l, pf1_r + f2_r)
                } else {
                    (f2_l, f2_r)
                };
                let (pf2_l, pf2_r) = v.filter2.process(
                    f2_in_l,
                    f2_in_r,
                    f2_p,
                    &f_ex[1],
                    mt.f2_cutoff_oct,
                    mt.f2_res,
                    v.current_midi,
                    sr,
                );
                let f2_key = (pf2_l, pf2_r);
                v.xmod_filt = [0.5 * (f1_key.0 + f1_key.1), 0.5 * (f2_key.0 + f2_key.1)];
                let f2_gain = mixer::fader_offset(mix_g.filter[1], mt.f_level_db[1], mixer::FILTER_LEVEL_MIN_DB, 12.0);
                let (pf2_l, pf2_r) = (pf2_l * f2_gain, pf2_r * f2_gain);
                let filter_outs = [(pf1_l, pf1_r, !self.filter_series), (pf2_l, pf2_r, true)];
                for (f, (fl, fr, to_output)) in filter_outs.into_iter().enumerate() {
                    if to_output {
                        match self.mix.filter_route[f] {
                            mixer::OUT_MAIN => {
                                main_l += fl;
                                main_r += fr;
                            }
                            mixer::OUT_DIRECT => {
                                dir_l += fl;
                                dir_r += fr;
                            }
                            _ => {}
                        }
                    }
                    if mix_g.any_send {
                        for (b, acc) in vbus.iter_mut().enumerate() {
                            acc[0] += fl * mix_g.send[mixer::MIX_F1 + f][b];
                            acc[1] += fr * mix_g.send[mixer::MIX_F1 + f][b];
                        }
                    }
                }

                if follow_used {
                    let outs = [
                        (oa_l, oa_r),
                        (ob_l, ob_r),
                        (oc_l, oc_r),
                        (sub_l, sub_r),
                        (noi_l, noi_r),
                        f1_key,
                        f2_key,
                    ];
                    for (f, (l, r)) in v.follow.iter_mut().zip(outs) {
                        *f = (0.5 + 0.25 * (l + r)).clamp(0.0, 1.0);
                    }
                }
                // Anti-click: the amp gain follows the envelope no faster than full scale in ANTI_CLICK_S
                let d = amp_env - v.amp_slew;
                v.amp_slew = if d.abs() <= amp_lim {
                    amp_env
                } else {
                    v.amp_slew + amp_lim.copysign(d)
                };
                let fade = if v.fade < 1.0 {
                    v.fade * v.fade * (3.0 - 2.0 * v.fade)
                } else {
                    1.0
                };
                let v_gain = v.amp_slew * fade * (1.0 - vk.velo_amp * (1.0 - v.velocity)) * 0.52;
                if sc_taps & sidechain::VOICE_TAP_MASK != 0 {
                    let keys = [
                        v.oscs[0].key,
                        v.oscs[1].key,
                        v.oscs[2].key,
                        v.sub.key,
                        v.noise.key,
                        f1_key,
                        f2_key,
                    ];
                    for (k, (kl, kr)) in keys.into_iter().enumerate() {
                        let t = &mut self.fx.sc.taps[sidechain::SRC_OSC_A as usize + k];
                        t[0] += kl * v_gain;
                        t[1] += kr * v_gain;
                    }
                }
                synth_l += main_l * v_gain;
                synth_r += main_r * v_gain;
                direct_l += dir_l * v_gain;
                direct_r += dir_r * v_gain;
                if mix_g.any_send {
                    for (acc, vb) in bus.iter_mut().zip(vbus.iter()) {
                        acc[0] += vb[0] * v_gain;
                        acc[1] += vb[1] * v_gain;
                    }
                }
            }

            // No voice: FX and EQ slots on engine-wide sources stay live, the rest hold the newest voice's value
            let mut eq_live = eq_age.is_some();
            if eq_age.is_none() && (fx_n_slots > 0 || eq_any || td.global) {
                let envs = [0.0_f32; NUM_ENVS];
                let mut ctx = SourceCtx {
                    envs: &envs,
                    lfos: &mono_vals,
                    lfos_y: &mono_vals_y,
                    macros: &self.ctl_macros,
                    velocity: 0.0,
                    note_norm: 0.0,
                    mod_wheel: self.ctl_wheel,
                    aftertouch: self.ctl_aftertouch,
                    pitch_bend: pitch_bend_src,
                    note_rand: [0.0; 2],
                    rand_seed: 0,
                    note_alt: 0.0,
                    release_velocity: 0.0,
                    active_voices,
                    eq: &self.eq.mod_src,
                    poly_at: 0.0,
                    note_expr: [0.5, 0.0],
                    voice_index: 0.0,
                    follow: [0.5; NUM_FOLLOW_SOURCES],
                    since_on: f32::INFINITY,
                    beat_s: 60.0 / self.bpm.clamp(20.0, 999.0),
                };
                let macros;
                if n_mac > 0 {
                    macros = resolve_macros(
                        &self.mod_slots,
                        &mac_slots[..n_mac],
                        &self.ctl_macros,
                        &ctx,
                        &self.mod_curves,
                        &self.mod_rt,
                        &mut self.glob_slew,
                        dt,
                        None,
                    );
                    ctx.macros = &macros;
                }
                for &g in &mt_zero[..mt_n_zero] {
                    mt_clear(&mut mt, g);
                }
                for &si in &live_slots[..n_live] {
                    let si = si as usize;
                    let slot = &self.mod_slots[si];
                    if fx_slot_dest[si] != NO_FX {
                        if glob_slot[si] {
                            self.fx_mod_raw[si] = slot_value(
                                slot,
                                &self.mod_rt[si],
                                &ctx,
                                &self.mod_curves[si],
                                &mut self.glob_slew[si],
                                dt,
                            );
                        }
                    } else if td.global_slot(si) {
                        if glob_slot[si] {
                            self.td_hold[si] = slot_value(
                                slot,
                                &self.mod_rt[si],
                                &ctx,
                                &self.mod_curves[si],
                                &mut self.glob_slew[si],
                                dt,
                            );
                        }
                    } else if eq_slot[si] {
                        if glob_slot[si] {
                            self.eq_mod_hold[si] = slot_value(
                                slot,
                                &self.mod_rt[si],
                                &ctx,
                                &self.mod_curves[si],
                                &mut self.glob_slew[si],
                                dt,
                            );
                        }
                        if eq_slot_dest[si] == NO_FX {
                            eq_voice_mod(&mut mt, slot.dest, self.eq_mod_hold[si]);
                        }
                    }
                }
                eq_shift_mod = mt.eq_shift_st;
                eq_band_freq_st = mt.eq_band_freq_st;
                eq_band_gain_db = mt.eq_band_gain_db;
                eq_band_dyn_db = mt.eq_band_dyn_db;
                eq_live = eq_any;
            }

            // No voice sounding: mono and FREE LFOs keep running on the clock, so the display does too
            if !captured_vis && tick16 {
                for li in 0..NUM_LFOS {
                    let lp = &self.lfo_params[li];
                    let m = if lp.mono && lfo_used[li] {
                        &self.mono_lfos[li]
                    } else {
                        if lp.trig != LfoTrig::Free || matches!(lp.mode, LfoMode::ChaosLorenz | LfoMode::ChaosRossler) {
                            continue;
                        }
                        let (p, _) = free_pos(self.lfo_free_phase[li], self.lfo_free_odd[li], 0.0, lp.phase);
                        self.idle_lfos[li].sync_free(p, self.lfo_free_sh[li]);
                        self.idle_lfos[li].tick(lp, self.bpm, dt * 16.0, 1.0, &mut self.rng);
                        &self.idle_lfos[li]
                    };
                    self.lfo_vis_x[li] = m.x_vis;
                    self.lfo_vis_y[li] = m.y_vis;
                }
            }
            for li in 0..NUM_LFOS {
                self.lfo_tails[li].record(tail_mode[li], self.lfo_vis_x[li], self.lfo_vis_y[li], tail_adv[li]);
            }

            let bus_feed = {
                let live = |b: usize| td.sends || mix_g.send.iter().any(|s| s[b] > 0.0);
                fx::BusFeed {
                    input: bus,
                    gain: mix_g.bus,
                    direct: [0, 1].map(|b| self.mix.bus_route[b] == mixer::OUT_DIRECT),
                    live: [live(0), live(1)],
                }
            };

            // the reference synth Bass FX Rack (processes main synth path while keeping Direct Sub clean!)
            if fx_keytrack {
                fx_p.note = if self.newest_dirty {
                    let n = self.fx_note();
                    self.refresh_newest_voice();
                    n
                } else if self.newest_voice != usize::MAX {
                    self.voices[self.newest_voice].current_midi
                } else {
                    69.0 + 12.0 * (self.last_pitch_hz.max(1.0) / 440.0).log2()
                };
            }
            if fx_n_slots > 0 {
                // Back to the knob values before this sample's offsets: only the driven fields change
                for (k, (id, dest)) in fx_dests[..fx_n_dests].iter().enumerate() {
                    match dest {
                        FxDest::Cont(_) => {
                            if let Some(t) = fx_p.mod_target(*id) {
                                *t = fx_base_vals[k];
                            }
                        }
                        FxDest::Switch(_) => fx_p.set_switch(*id, fx_base_vals[k]),
                    }
                }
                let mut off = [0.0_f32; NUM_MOD_SLOTS];
                let mut fx_duck = 0u16;
                for &si in &fx_slots[..fx_n_slots] {
                    let si = si as usize;
                    let sm = &mut self.fx_mod_smooth[si];
                    if self.fx_mod_exact {
                        let raw = self.fx_mod_raw[si];
                        let hand = &mut self.fx_mod_hand[si];
                        if fx_handoff {
                            *hand = *sm - raw;
                        }
                        *sm = raw + *hand;
                        *hand = flush_denormal(*hand * (1.0 - fx_smooth_c));
                    } else {
                        *sm = flush_denormal(*sm + fx_smooth_c * (self.fx_mod_raw[si] - *sm));
                    }
                    off[fx_slot_dest[si] as usize] += *sm;
                }
                for (k, (id, dest)) in fx_dests[..fx_n_dests].iter().enumerate() {
                    match dest {
                        FxDest::Cont(spec) if (sidechain::SC_ID_BASE..=sidechain::SC_ID_END).contains(id) => {
                            self.fx.sc.apply_mod(*id, spec.min, spec.max, spec.log, off[k])
                        }
                        FxDest::Cont(spec) => fx_p.apply_mod(*id, spec, off[k]),
                        FxDest::Switch(sw) => {
                            fx_duck |= self.update_fx_switch(*id, sw, off[k]);
                            if let Some(e) = self.fx_sw[..self.fx_sw_n].iter().find(|e| e.0 == *id) {
                                fx_p.set_switch(*id, e.1);
                            }
                        }
                    }
                }
                fx_p.duck = fx_duck;
                fx_p.keep_alive = fx_keep;
            }
            #[cfg(test)]
            {
                self.fx_eff = fx_p;
            }
            if sc_taps & (1 << sidechain::SRC_PRE_FX) != 0 {
                let mut t = [synth_l + direct_l, synth_r + direct_r];
                for b in 0..2 {
                    t[0] += bus[b][0] * mix_g.bus[b];
                    t[1] += bus[b][1] * mix_g.bus[b];
                }
                self.fx.sc.taps[sidechain::SRC_PRE_FX as usize] = t;
            }
            self.fx.sc.beats = self.song_beats;
            let mut direct = [direct_l, direct_r];
            let (fx_l, fx_r) = self
                .fx
                .process_routed(synth_l, synth_r, &bus_feed, &mut direct, &fx_p, 0.0);
            let [direct_l, direct_r] = direct;

            // Recombine clean Direct Sub + FX Synth BEFORE the Dynamic EQ so the Dynamic EQ
            // can dynamically sculpt & sidechain-duck the complete bass signal!
            let pre_eq_l = fx_l * mix_g.main + direct_l * mix_g.direct;
            let pre_eq_r = fx_r * mix_g.main + direct_r * mix_g.direct;
            let (pre_eq_l, pre_eq_r) = if self.preview.active() {
                let p = self.preview.tick(sr);
                (pre_eq_l + p, pre_eq_r + p)
            } else {
                (pre_eq_l, pre_eq_r)
            };

            if self.fx.sc.eq_used {
                self.sc_eq_keys(pre_eq_l, pre_eq_r, fx_l, fx_r);
            }

            if eq_live {
                let eqp = &self.eq.params;
                eq_shift_mod = (eqp.shift_st + eq_shift_mod).clamp(-24.0, 24.0) - eqp.shift_st;
                for (bi, band) in eqp.bands.iter().enumerate() {
                    eq_band_gain_db[bi] = (band.gain_db + eq_band_gain_db[bi]).clamp(-24.0, 24.0) - band.gain_db;
                    if eq_band_freq_st[bi] != 0.0 {
                        let f = band.freq_hz.clamp(20.0, 20_000.0);
                        eq_band_freq_st[bi] =
                            eq_band_freq_st[bi].clamp(12.0 * (20.0 / f).log2(), 12.0 * (20_000.0 / f).log2());
                    }
                }
            }
            let eq_saved = if eq_n_dests > 0 && eq_live {
                let saved = self.eq.params;
                let mut off = [0.0_f32; NUM_MOD_SLOTS];
                for si in 0..NUM_MOD_SLOTS {
                    if eq_slot_dest[si] != NO_FX {
                        off[eq_slot_dest[si] as usize] += self.eq_mod_hold[si];
                    }
                }
                for (k, &id) in eq_dests[..eq_n_dests].iter().enumerate() {
                    if eq_mod_spec(id) == Some(EqModSpec::Toggle) {
                        self.update_eq_switch(id, off[k]);
                    } else {
                        self.eq.params.apply_mod(id, off[k]);
                    }
                }
                Some(saved)
            } else {
                None
            };
            // Dynamic EQ master stage
            let (eq_l, eq_r) = self.eq.process_sample(
                pre_eq_l,
                pre_eq_r,
                self.last_pitch_hz,
                eq_shift_mod,
                &eq_band_freq_st,
                &eq_band_gain_db,
                &eq_band_dyn_db,
            );

            if let Some(p) = eq_saved {
                self.eq.params = p;
            }
            let mut fin_l = sanitize((eq_l * master_g - self.dc_c[0] as f32).tanh());
            let mut fin_r = sanitize((eq_r * master_g - self.dc_c[1] as f32).tanh());
            if self.dc_block {
                dc_servo(&mut self.dc_lp[0], &mut self.dc_c[0], fin_l, dc_a, dc_k);
                dc_servo(&mut self.dc_lp[1], &mut self.dc_c[1], fin_r, dc_a, dc_k);
            } else {
                self.dc_c = [0.0; 2];
            }
            // A replaced preset's last milliseconds fade out as the new state fades in
            if self.switch_pos < self.switch_len {
                let t = self.switch_tail[self.switch_pos];
                let x = (self.switch_pos + 1) as f32 / self.switch_len as f32;
                let w = x * x * (3.0 - 2.0 * x);
                fin_l = fin_l * w + t[0];
                fin_r = fin_r * w + t[1];
                self.switch_pos += 1;
            }
            fin_l += rec_click;
            fin_r += rec_click;
            blk_peak = blk_peak.max(fin_l.abs()).max(fin_r.abs());

            out_l[s] = flush_denormal(fin_l);
            out_r[s] = flush_denormal(fin_r);

            self.scope[self.scope_idx] = 0.5 * (fin_l + fin_r);
            self.scope_idx = (self.scope_idx + 1) & (SCOPE_LEN - 1);
        }

        if td.fields {
            self.td_end(&td);
        }
        if frames > 0 {
            self.out_quiet = blk_peak < 1e-6;
        }
        // Update analytical static & live dynamic EQ curves once per audio block (~3ms)
        self.eq.update_curve_telemetry();
    }

    /// Moves a modulated FX button or selector toward base + offset, with hysteresis; returns the
    /// module to fade out first when the change would click.
    fn update_fx_switch(&mut self, id: u32, sw: &FxSwitch, off: f32) -> u16 {
        let base = self.fx_params.switch_value(id);
        let snap = |v: f32| {
            if sw.toggle {
                if v >= 0.5 {
                    1.0
                } else {
                    0.0
                }
            } else {
                v.round().clamp(sw.min, sw.max)
            }
        };
        let i = match self.fx_sw[..self.fx_sw_n].iter().position(|e| e.0 == id) {
            Some(i) => i,
            None => {
                let v = snap(base);
                self.fx_sw[self.fx_sw_n] = (id, v, v);
                self.fx_sw_n += 1;
                self.fx_sw_n - 1
            }
        };
        let (_, applied, mut want) = self.fx_sw[i];
        let x = base + off * (sw.max - sw.min);
        if sw.toggle {
            want = if want >= 0.5 {
                if x <= 0.45 {
                    0.0
                } else {
                    1.0
                }
            } else if x >= 0.55 {
                1.0
            } else {
                0.0
            };
        } else if (x.clamp(sw.min, sw.max) - want).abs() > 0.6 {
            want = x.round().clamp(sw.min, sw.max);
        }
        let mut duck = 0;
        let mut applied = applied;
        if want != applied {
            match sw.dip {
                Some(m) if !self.fx.module_silent(m) => duck = 1 << m,
                _ => applied = want,
            }
        }
        self.fx_sw[i] = (id, applied, want);
        duck
    }

    /// Drives a dynamic EQ switch to base + offset with hysteresis, in the live params.
    fn update_eq_switch(&mut self, id: u32, off: f32) {
        let Some(flag) = self.eq.params.mod_flag(id) else {
            return;
        };
        let base = if *flag { 1.0 } else { 0.0 };
        let i = match self.eq_sw[..self.eq_sw_n].iter().position(|e| e.0 == id) {
            Some(i) => i,
            None => {
                self.eq_sw[self.eq_sw_n] = (id, *flag);
                self.eq_sw_n += 1;
                self.eq_sw_n - 1
            }
        };
        let x = base + off;
        let on = if self.eq_sw[i].1 { x > 0.45 } else { x >= 0.55 };
        self.eq_sw[i].1 = on;
        *flag = on;
    }

    pub fn load_user_sample(&mut self, slot: usize, data: &[f32], cycles: f32) {
        self.sample_lib.set_user(slot, data, cycles);
    }

    pub fn load_user_wavetable(&mut self, data: &[f32]) {
        self.wt_lib.set_user(data);
    }

    /// Audio for the NOISE oscillator's Sample type; `right` empty (or another length) plays `left`
    /// on both sides. Called between blocks, like the other loaders.
    pub fn load_noise_sample(&mut self, left: &[f32], right: &[f32], rate: f32) {
        let right = if right.len() == left.len() {
            right.to_vec()
        } else {
            Vec::new()
        };
        self.noise_sample = NoiseSample {
            left: left.to_vec(),
            right,
            rate: if rate.is_finite() { rate.max(0.0) } else { 0.0 },
        };
    }

    /// Per-note tuning offsets in semitones (128 values); fewer clear the tuning.
    pub fn set_tuning(&mut self, offsets: &[f32]) {
        self.tuning.set(offsets);
    }

    pub fn load_user_wavetable_slot(&mut self, slot: usize, data: &[f32]) {
        self.wt_lib.set_user_slot(slot, data);
    }

    /// Extract a 64-sample preview waveform for any wavetable bank + frame (for 3D the reference synth canvas!).
    /// The cycle oscillator `o` plays, warped, for the 2D display (`osc::cycle_preview`). Returns
    /// the note-start phase (PHASE) as a sample index into `out`.
    pub fn osc_cycle_preview(&self, o: usize, out: &mut [f32]) -> usize {
        let Some(p) = self.osc_params.get(o) else {
            out.fill(0.0);
            return 0;
        };
        let mut p = *p;
        if let Some(c) = self.key_curves.remap.get(o).filter(|c| **c != p.remap.src) {
            p.remap = osc::RemapShape::from_curve(c);
        }
        osc::cycle_preview(&p, &self.wt_lib, out);
        self.osc_phase_mark(o, out.len())
    }

    /// Sample index of oscillator `o`'s note-start phase in a `len`-point cycle view.
    pub fn osc_phase_mark(&self, o: usize, len: usize) -> usize {
        let phase = self.osc_params.get(o).map_or(0.0, |p| p.phase);
        ((phase * len as f32) as usize).min(len.saturating_sub(1))
    }

    /// Whether oscillator `o` shows its WARP Var fader: a warp slot is on Sync.
    pub fn warp_var_shown(&self, o: usize) -> bool {
        self.osc_params
            .get(o)
            .is_some_and(|p| p.warp1_mode == WarpMode::Sync || p.warp2_mode == WarpMode::Sync)
    }

    /// Parameter writes that swap WARP 1 and WARP 2 of oscillator `o`: modes, amounts, unison warp
    /// spreads, cross-mod sources and FM laws, and the destination of every matrix row on one of those amounts.
    pub fn warp_swap_changes(&self, o: usize) -> Vec<(u32, f32)> {
        let Some(p) = self.osc_params.get(o) else {
            return Vec::new();
        };
        let (b, u) = (100 + 20 * o as u32, 2500 + 20 * o as u32);
        let mut out = vec![
            (b + 13, p.warp2_mode as u8 as f32),
            (b + 15, p.warp1_mode as u8 as f32),
            (b + 14, p.warp2_amt),
            (b + 16, p.warp1_amt),
            (u + 4, p.uni_warp2),
            (u + 5, p.uni_warp1),
        ];
        let opt = |k| osc_opts::opt_id(o, k);
        out.extend([
            (opt(osc_opts::K_SRC1), p.opts.src[1] as f32),
            (opt(osc_opts::K_SRC2), p.opts.src[0] as f32),
            (opt(osc_opts::K_FM1), p.opts.fm_law[1] as f32),
            (opt(osc_opts::K_FM2), p.opts.fm_law[0] as f32),
        ]);
        for (s, slot) in self.mod_slots.iter().enumerate() {
            let to = match slot.dest {
                d if d == b + 14 => b + 16,
                d if d == b + 16 => b + 14,
                d if d == u + 4 => u + 5,
                d if d == u + 5 => u + 4,
                _ => continue,
            };
            out.push((modulation::mod_slot_param_id(s, 1), to as f32));
        }
        out
    }

    pub fn get_wavetable_preview(&self, bank: usize, frame: usize, out: &mut [f32]) {
        self.wt_lib
            .preview_frame(bank, frame.min(self.wt_lib.frames(bank) - 1), out);
    }

    /// Harmonic levels (loudest 1) of frame `frame` of wavetable bank `bank`, harmonics 1..=`out.len()`.
    pub fn wavetable_harmonics(&self, bank: usize, frame: usize, out: &mut [f32]) {
        self.wt_lib
            .frame_levels(bank, frame.min(self.wt_lib.frames(bank) - 1), out);
    }

    /// Frames of wavetable bank `bank` as it plays now (16, or an imported table's own count).
    pub fn wavetable_frames(&self, bank: usize) -> usize {
        self.wt_lib.frames(bank)
    }

    pub fn sample_view(&self, bank: usize, kind: u32, out: &mut [f32]) {
        self.sample_lib.view(bank, kind, out);
    }

    /// Flat numeric parameter setter for WASM/UI/Plugin automation. ID map (`param_ids.rs` names them all):
    /// - 0..19 global: 0 master, 1 BPM, 2 mono, 3 glide ms, 4 pitch bend st, 5 filter series, 8/9 pattern play/index,
    ///   10..17 macros 1-8, 18 legato, 19 porta always
    /// - 100..159 OSC A/B/C (100 + 20*osc + k), 160..165 sub, 170..175 noise, 180..199 filter 1/2 (180 + 10*f + k)
    /// - 200..229 ENV 1-3 and 290..297 ENV 4; 230..269 LFO 1-4 and 1100..1159 LFO 5-10 (10 per LFO);
    ///   1200..1399 drawn LFO points and extras, 1700..1799 more LFO options
    /// - 270..287, 1400..1431, 1440..1484, 2000..2199 FX rack; 2600..2823 sidechain
    /// - 400..422 dynamic EQ global, 500..709 EQ bands (500 + 30*band + k), 710..716 harmonics, 720..751 EQ modulators
    /// - matrix: slots 0-31 at 800 + 8*slot + k and slots 32-63 at 3000 + 8*(slot-32) + k
    ///   (k: 0 source, 1 dest, 2 amount, 3 bipolar, 4 bypass, 5 aux, 6 curve, 7 aux invert);
    ///   output 1820..1851 / 3256..3287, aux curve 2360..2391 / 3288..3319
    /// - 1500..1506, 1900..1939, 3500..3535 arp and clip; 1600..1664 step clip, 1940..1999 clip notes
    /// - 1800..1812 and 1852 performance (mod wheel, aftertouch, porta, legato inversion, stacks, FX mod smoothing),
    ///   2200..2235 sample/wavetable slots, 2300..2345 mixer, 2400..2421 voicing and envelope curves,
    ///   2500..2559 unison/granular/spectral, 3700..3702 coarse pitch
    pub fn set_param(&mut self, id: u32, v: f32) {
        if !v.is_finite() || (self.mod_locked && modulation::is_matrix_param(id)) {
            return;
        }
        match id {
            // Global
            0 => self.master_gain = v.clamp(0.0, 1.5),
            1 => self.bpm = v.clamp(40.0, 240.0),
            2 => {
                let next_mono = v >= 0.5;
                if next_mono != self.mono_mode {
                    self.all_notes_off();
                    self.mono_mode = next_mono;
                }
            }
            3 => self.glide_ms = v.clamp(0.0, MAX_GLIDE_MS),
            params::MOD_WHEEL | params::AFTERTOUCH => {
                self.params.set(id, v);
            }
            1803 => self.porta_curve = v.clamp(-1.0, 1.0),
            1804 => self.porta_scaled = v >= 0.5,
            1805 => self.note_follows_porta = v >= 0.5,
            1852 => self.fx_mod_exact = v >= 0.5,
            1806..=1809 => self.env_legato_inv[(id - 1806) as usize] = v >= 0.5,
            1810..=1812 => {
                self.osc_params[(id - 1810) as usize].stack = (v.max(0.0) as u8).min(osc::NUM_STACK_MODES - 1)
            }
            1813..=1815 => self.osc_params[(id - 1813) as usize].wt_smooth = v >= 0.5,
            1816..=1818 => self.osc_params[(id - 1816) as usize].sync_var = v.clamp(0.0, 1.0),
            1820..=1851 => self.mod_slots[(id - modulation::MOD_SLOT_OUTPUT_BASE) as usize].output = v.clamp(0.0, 1.0),
            3256..=3287 => self.mod_slots[(id - 3256) as usize + 32].output = v.clamp(0.0, 1.0),
            3288..=3319 => self.mod_slots[(id - 3288) as usize + 32].aux_curve = v.clamp(-1.0, 1.0),
            2200..=2235 => {
                let o = &mut self.osc_params[((id - 2200) / 12) as usize];
                match (id - 2200) % 12 {
                    0 => o.smp_start = v.clamp(0.0, 1.0),
                    1 => o.smp_end = v.clamp(0.0, 1.0),
                    2 => o.smp_loop = osc::SampleLoop::from_u8(v.max(0.0) as u8),
                    3 => {
                        o.smp_loop_start = v.clamp(0.0, 1.0);
                        // with LINK on, moving the loop start keeps the length and carries the end along
                        if o.sx.link {
                            o.smp_loop_end = (o.smp_loop_start + o.sx.link_len).clamp(0.0, 1.0);
                        } else {
                            o.sx.link_len = o.smp_loop_end - o.smp_loop_start;
                        }
                    }
                    4 => {
                        o.smp_loop_end = v.clamp(0.0, 1.0);
                        o.sx.link_len = o.smp_loop_end - o.smp_loop_start;
                    }
                    5 => o.smp_reverse = v >= 0.5,
                    6 => o.smp_keytrack = v >= 0.5,
                    7 => o.smp_root = v.round().clamp(0.0, 127.0),
                    8 => o.smp_tempo_sync = v >= 0.5,
                    9 => o.smp_bpm = v.clamp(0.0, 400.0),
                    10 => o.wt_item = v.max(0.0).round() as u32,
                    _ => o.smp_item = v.max(0.0).round() as u32,
                }
            }
            multisample::PARAM_BASE..=multisample::PARAM_END => {
                let (o, k) = multisample::param_slot(id);
                self.osc_params[o].ms.set(k, v);
            }
            osc_opts::OPT_BASE..=osc_opts::OPT_END => self.set_osc_opt(id, v),
            sample_play::PARAM_BASE..=sample_play::PARAM_END => {
                if let Some((o, k)) = sample_play::param_slot(id) {
                    self.osc_params[o].sx.set(k, v);
                }
            }
            2500..=2559 => {
                let o = &mut self.osc_params[((id - 2500) / 20) as usize];
                match (id - 2500) % 20 {
                    0 => o.scan = v.clamp(-2.0, 2.0),
                    1 => o.uni_mode = (v.max(0.0) as u8).min(osc::NUM_UNISON_MODES - 1),
                    2 => o.uni_range = v.clamp(0.0, 48.0),
                    3 => o.uni_wt = v.clamp(0.0, 1.0),
                    4 => o.uni_warp1 = v.clamp(0.0, 1.0),
                    5 => o.uni_warp2 = v.clamp(0.0, 1.0),
                    6 => o.uni_start = v.clamp(0.0, 1.0),
                    7 => o.uni_span = v.clamp(0.0, 1.0),
                    8 => o.gran_density = v.clamp(0.5, 500.0),
                    9 => o.gran_len_ms = v.clamp(2.0, 2000.0),
                    k @ 10..=15 => o.gran_rand[(k - 10) as usize] = v.clamp(0.0, 1.0),
                    16 => o.gran_window = (v.max(0.0) as u8).min(spectral::NUM_GRAIN_WINDOWS as u8 - 1),
                    17 => o.spec_cut = v.clamp(0.0, 1.0),
                    18 => o.spec_filter = (v.max(0.0) as u8).min(spectral::NUM_SPEC_FILTERS - 1),
                    _ => o.spec_mix = v.clamp(0.0, 1.0),
                }
            }
            2305 | 2404 => {
                self.sub_route = OscRoute::from_u8(v.max(0.0) as u8);
                self.sub_params.direct_out = self.sub_route == OscRoute::DirectOut;
            }
            mixer::MIX_PARAM_BASE..=mixer::MIX_PARAM_END => {
                self.mix.set_param(id, v);
            }
            2360..=2391 => {
                self.mod_slots[(id - modulation::MOD_SLOT_AUX_CURVE_BASE) as usize].aux_curve = v.clamp(-1.0, 1.0)
            }
            18 => self.legato = v >= 0.5,
            19 => self.porta_always = v >= 0.5,
            4 => {
                self.pitch_bend_st = v.clamp(-24.0, 24.0);
                self.pitch_wheel = self.pitch_bend_st / modulation::PITCH_BEND_RANGE_ST;
            }
            5 => self.filter_series = v >= 0.5,
            8 => self.set_pattern_playing(v >= 0.5),
            9 => self.pattern_index = (v.max(0.0) as usize) % (PATTERNS.len() + 1),
            10..=17 => self.macros[(id - 10) as usize] = v.clamp(0.0, 1.0),

            // Oscillators A/B/C
            100..=159 => {
                let idx = ((id - 100) / 20) as usize;
                let k = (id - 100) % 20;
                let o = &mut self.osc_params[idx];
                match k {
                    0 => o.enabled = v >= 0.5,
                    1 => o.mode = OscMode::from_u8(v as u8),
                    2 => o.bank = (v.max(0.0) as usize) % wavetable::NUM_WT_ALL,
                    3 => o.octave = (v.round() as i32).clamp(-4, 4),
                    4 => o.semitone = (v.round() as i32).clamp(-12, 12),
                    5 => o.fine_cents = v.clamp(-100.0, 100.0),
                    6 => o.wt_pos = v.clamp(0.0, 1.0),
                    7 => o.unison = (v.round() as usize).clamp(1, osc::MAX_UNISON),
                    8 => o.detune = v.clamp(0.0, 1.0),
                    9 => o.blend = v.clamp(0.0, 1.0),
                    10 => o.spread = v.clamp(0.0, 1.0),
                    11 => o.phase = v.clamp(0.0, 1.0),
                    12 => o.phase_rand = v.clamp(0.0, 1.0),
                    13 => o.warp1_mode = WarpMode::from_u8(v as u8),
                    14 => o.warp1_amt = v.clamp(0.0, 1.0),
                    15 => o.warp2_mode = WarpMode::from_u8(v as u8),
                    16 => o.warp2_amt = v.clamp(0.0, 1.0),
                    17 => o.pan = v.clamp(-1.0, 1.0),
                    18 => o.level = v.clamp(0.0, 1.25),
                    19 => o.route = OscRoute::from_u8(v as u8),
                    _ => {}
                }
            }

            // Sub
            160 => self.sub_params.enabled = v >= 0.5,
            161 => self.sub_params.shape = SubShape::from_u8(v as u8),
            162 => self.sub_params.octave = (v.round() as i32).clamp(-3, 2),
            163 => self.sub_params.level = v.clamp(0.0, 1.25),
            164 => self.sub_params.pan = v.clamp(-1.0, 1.0),
            165 => {
                self.sub_params.direct_out = v >= 0.5;
                self.sub_route = if v >= 0.5 {
                    OscRoute::DirectOut
                } else {
                    OscRoute::Filter1
                };
            }
            2400 => self.velo_amp = v.clamp(0.0, 1.0),
            2401 => self.poly = (v.round().max(1.0) as usize).min(MAX_VOICES),
            2402 => self.limit_same_note = v >= 0.5,
            2403 => self.steal_priority = (v.max(0.0) as u8).min(4),

            // Noise
            170 => self.noise_params.enabled = v >= 0.5,
            171 => self.noise_params.kind = NoiseType::from_u8(v as u8),
            172 => self.noise_params.level = v.clamp(0.0, 1.0),
            173 => self.noise_params.pitch = v.clamp(0.0, 1.0),
            174 => self.noise_params.one_shot = v >= 0.5,
            175 => self.noise_params.route = OscRoute::from_u8(v as u8),
            176 => self.noise_params.color = v.clamp(0.0, 1.0),
            177 => self.noise_params.pan = v.clamp(-1.0, 1.0),

            // Filter 1 & Filter 2
            180..=199 => {
                let f = if id < 190 {
                    &mut self.filter1_params
                } else {
                    &mut self.filter2_params
                };
                filter::set_param(f, &mut self.filter_extra[(id / 190) as usize], id % 10, v);
            }

            // Envelopes: 200..229 / 290..297, stage curves 2410..2421, extras 4600..4639
            200..=229 | 290..=297 | 2410..=2421 | envelope::EXTRA_PARAM_BASE..=envelope::EXTRA_PARAM_END => {
                envelope::set_param(&mut self.env_params, id, v);
            }

            // LFOs 1..4 (230..269) and 5..10 (1100..1159)
            230..=269 | 1100..=1159 => {
                let (idx, k) = lfo_field(id);
                let l = &mut self.lfo_params[idx];
                match k {
                    0 => l.mode = LfoMode::from_u8(v as u8),
                    1 => l.shape = (v.max(0.0) as u8).min(13),
                    2 => l.trig = LfoTrig::from_u8(v as u8),
                    3 => l.rate_hz = v.clamp(modulation::LFO_MIN_HZ, modulation::LFO_KNOB_MAX_HZ),
                    4 => l.bpm_sync = v >= 0.5,
                    5 => l.sync_div = (v.max(0.0) as u8).min(modulation::LFO_SYNC_DIVS - 1),
                    6 => l.smooth = v.clamp(0.0, 1.0),
                    7 => l.phase = l.snapped_phase(v),
                    8 => l.delay_ms = v.clamp(0.0, 2000.0),
                    _ => l.rise_ms = v.clamp(0.0, 4000.0),
                }
            }
            1360..=1399 => {
                let l = &mut self.lfo_params[((id - 1360) / 4) as usize];
                match (id - 1360) % 4 {
                    0 => l.depth = v.clamp(0.0, 1.0),
                    1 => l.skew = v.clamp(0.0, 1.0),
                    2 => l.steps = if v < 2.0 { 0 } else { v.min(32.0) as u8 },
                    _ => l.invert = v >= 0.5,
                }
            }
            1700..=1779 => {
                let l = &mut self.lfo_params[((id - 1700) / 8) as usize];
                match (id - 1700) % 8 {
                    0 => l.direction = (v.max(0.0) as u8).min(2),
                    1 => l.mono = v >= 0.5,
                    2 => l.set_loop_x(if v.is_finite() { v } else { 1.0 }),
                    3 => l.trip_dot = (v.max(0.0) as u8).min(2),
                    4 => l.host = v >= 0.5,
                    5 => l.swing = v >= 0.5,
                    6 => {
                        l.phase_snap = v >= 0.5;
                        l.phase = l.snapped_phase(l.phase);
                    }
                    _ => l.sh_view = (v.max(0.0) as u8).min(3),
                }
            }
            1780..=1789 => self.lfo_params[(id - 1780) as usize].graph_on = v >= 0.5,
            1790..=1799 => self.lfo_params[(id - 1790) as usize].rate_opts = (v.max(0.0) as u8).min(7),
            3710 => {
                let s = if v.is_finite() { v.clamp(0.125, 8.0) } else { 1.0 };
                self.lfo_params.iter_mut().for_each(|l| l.rate_scale = s);
            }
            3711 => self.set_swing_div(v.max(0.0) as u8),
            3720..=3759 => {
                let l = &mut self.lfo_params[((id - 3720) / 4) as usize];
                let div = (v.max(0.0).round() as u8).min(modulation::LFO_TIME_DIVS.len() as u8);
                match (id - 3720) % 4 {
                    0 => l.delay_div = div,
                    1 => l.rise_div = div,
                    2 => l.timing_sync = v >= 0.5,
                    _ => l.loop_pt = (v.max(0.0).round() as u8).min(modulation::LFO_MAX_POINTS as u8),
                }
            }
            // Drawn LFO shapes: 16 points per LFO
            1200..=1359 => {
                let i = (id - 1200) as usize;
                self.lfo_params[i / LFO_CUSTOM_POINTS].custom[i % LFO_CUSTOM_POINTS] = v.clamp(0.0, 1.0);
            }

            // FX order, splitters and extended modules
            2600..=2823 => self.fx.sc.set(id, v),

            // Arpeggiator
            1500 => {
                let on = v >= 0.5;
                if on != self.arp_params.enabled {
                    self.all_notes_off();
                    self.arp_params.enabled = on;
                }
            }
            1501 => self.arp_params.mode = (v.max(0.0) as u8).min(4),
            1502 => self.arp_params.rate_div = (v.max(0.0) as u8).min(5),
            1503 => self.arp_params.octaves = (v.round() as i32).clamp(1, 4) as u8,
            1504 => self.arp_params.gate = v.clamp(0.01, 2.0),
            1505 => {
                self.arp_params.swing = v.clamp(0.0, 0.75);
                self.clip_params.swing = self.arp_params.swing;
            }
            1506 => {
                self.arp_params.latch = v >= 0.5;
                if !self.arp_params.latch {
                    self.arp.unlatch();
                }
            }
            1900 => self.arp_params.shape = (v.max(0.0).round() as u8).min(arp::SHAPE_COUNT - 1),
            1901 => self.arp_params.rate_hz_mode = v >= 0.5,
            1902 => self.arp_params.rate_idx = (v.max(0.0).round() as u8).min(6),
            1903 => self.arp_params.rate_hz = v.clamp(0.1, 50.0),
            1904 => self.arp_params.trip = v >= 0.5,
            1905 => self.arp_params.dot = v >= 0.5,
            1906 => self.arp_params.shift = v.round().clamp(-24.0, 24.0) as i8,
            1907 => self.arp_params.range = v.round().clamp(0.0, 8.0) as u8,
            1908 => self.arp_params.range_shape = (v.max(0.0).round() as u8).min(arp::RANGE_SHAPE_MAX),
            1909 => self.arp_params.thru = v >= 0.5,
            1910 => self.arp_params.offset = v.round().clamp(-16.0, 16.0) as i8,
            1911 => self.arp_params.repeats = v.round().clamp(0.0, 16.0) as u8,
            1912 => self.arp_params.chance = v.clamp(0.0, 1.0),
            1913 => self.arp_params.chance_pre = v >= 0.5,
            1914 => self.arp_params.retrig_launch = v >= 0.5,
            1915 => self.arp_params.retrig_rate_on = v >= 0.5,
            1916 => self.arp_params.retrig_rate_idx = (v.max(0.0).round() as u8).min(6),
            1917 => self.arp_params.retrig_note = v >= 0.5,
            1918 => self.arp_params.retrig_first = v >= 0.5,
            1919 => self.arp_params.vel_on = v >= 0.5,
            1920 => self.arp_params.vel_retrig = v >= 0.5,
            1921 => self.arp_params.vel_decay = v.clamp(0.0, 1.0),
            1922 => self.arp_params.vel_target = v.clamp(0.0, 1.0),
            1923 => self.arp_params.launch_quant = (v.max(0.0).round() as u8).min(7),
            1924 => {
                let slot = v.round().clamp(0.0, 11.0) as u8;
                if slot != self.arp_slot {
                    self.arp_slot = slot;
                    self.arp_play_slot = None;
                    self.arp.launch();
                }
            }
            1507 => self.kb.transpose = v.round().clamp(-24.0, 24.0) as i8,
            1508 | 1509 => {
                let k = v.max(0.0).round() as u8;
                let (key, scale) = if id == 1508 {
                    (k.min(11), self.kb.scale)
                } else {
                    (self.kb.key, k.min(keyboard::CHROMATIC))
                };
                if (key, scale) != (self.kb.key, self.kb.scale) {
                    self.all_notes_off();
                    self.kb.forget();
                    self.kb.key = key;
                    self.kb.scale = scale;
                }
            }
            1510..=1512 => {
                match id {
                    1510 => self.kb.bend_up = v.round().clamp(0.0, 24.0) as u8,
                    1511 => self.kb.bend_down = v.round().clamp(0.0, 24.0) as u8,
                    _ => self.kb.bend = v.clamp(-1.0, 1.0),
                }
                if id == 1512 || self.kb.bend != 0.0 {
                    self.pitch_bend_st = self.kb.bend_st();
                    self.pitch_wheel = self.kb.bend;
                }
            }
            1513 => self.set_kb_hold(v >= 0.5),
            1514 => self.select_clip_slot(v.round().clamp(0.0, (seqbank::SLOTS - 1) as f32) as usize),
            1515 => self.clip_trigger = (v.max(0.0).round() as u8).min(seq_rack::TRIGGER_POLY),
            1516 => self.clip_trig_oct = (v.max(0.0).round() as u8).min(seq_rack::TRIG_OCT_MAX),
            1517 => self.arp_trig_oct = (v.max(0.0).round() as u8).min(seq_rack::TRIG_OCT_MAX),
            1925 => self.clip_params.loop_start = v.round().clamp(0.0, (clip::CLIP_MAX_SIXTEENTHS - 1) as f32) as u8,
            1926 => self.clip_params.loop_end = v.round().clamp(0.0, clip::CLIP_MAX_SIXTEENTHS as f32) as u16,
            1927 => self.clip_params.offset = v.round().clamp(0.0, (clip::CLIP_MAX_SIXTEENTHS - 1) as f32) as u8,
            1928 => self.clip_params.feel = (v.max(0.0).round() as u8).min(2),
            1929 => self.clip_params.enabled = v >= 0.5,
            1930 => self.clip_params.length = v.round().clamp(1.0, clip::CLIP_MAX_SIXTEENTHS as f32) as u16,
            1931 => self.clip_params.kb_span = (v.max(0.0).round() as u8).min(clip::SPAN_OFFSET),
            1932 => self.clip_params.trans = v.round().clamp(-24.0, 24.0) as i8,
            1933 => self.clip_params.mode = (v.max(0.0).round() as u8).min(clip::MODE_STATIC),
            1934 => self.clip_params.time = (v.max(0.0).round() as u8).min(6),
            1935 => self.clip_params.rate = (v.max(0.0).round() as u8).min(4),
            1936 => self.clip_params.launch_quant = (v.max(0.0).round() as u8).min(7),
            1937 => self.clip_params.retrig = v >= 0.5,
            1938 => self.clip_params.velo_trig = v >= 0.5,
            1939 => self.clip_params.note_gate = v >= 0.5,
            1940..=1999 | 7000..=7963 => {
                if let Some(k) = seqbank::clip_note_index(id) {
                    self.clip.notes[k] = ClipNote::unpack(v);
                }
            }
            5400..=5463 => self.clip.lanes[(id - 5400) as usize] = clip::LanePoint::unpack(v),
            5000 => {
                self.clip_params.offset_quant = (v.max(0.0).round() as u8).min(clip::CLIP_OFFSET_TICKS.len() as u8 - 1)
            }
            5010 => self.arp_params.pat.length = v.round().clamp(1.0, arp::PAT_MAX_SIXTEENTHS as f32) as u8,
            5011 => self.arp_params.pat.mode = (v.max(0.0).round() as u8).min(arp::PAT_MODES.len() as u8 - 1),
            5012 => self.arp_params.pat.time = (v.max(0.0).round() as u8).min(6),
            5013 => self.arp_params.pat.step_mode = (v.max(0.0).round() as u8).min(arp::STEP_MODE_CHORD_NEW),
            5014 => self.arp_params.pat.wrap = (v.max(0.0).round() as u8).min(arp::WRAP_MUTE),
            5015 => self.arp_params.pat.pitch = v.round().clamp(0.0, 24.0) as u8,
            5016 => self.arp_params.pat.range = v.round().clamp(0.0, 4.0) as u8,
            5017 => self.arp_params.pat.accent = v.clamp(0.0, 1.0),
            5018 => self.arp_params.key_lo = v.round().clamp(0.0, 127.0) as u8,
            5019 => self.arp_params.key_hi = v.round().clamp(0.0, 127.0) as u8,
            5020 => self.arp_params.vel_lo = v.round().clamp(1.0, 127.0) as u8,
            5021 => self.arp_params.vel_hi = v.round().clamp(1.0, 127.0) as u8,
            5100..=5163 => self.arp_params.pat.notes[(id - 5100) as usize] = arp::PatNote::unpack(v),
            5200..=5263 => self.arp_params.pat.auto[(id - 5200) as usize] = arp::PatAuto::unpack(v),
            5026..=5028 => {
                self.arp_params.pat.lane_target[(id - 5026) as usize] =
                    (v.max(0.0).round() as u8).min(arp::LANE_TARGETS - 1)
            }
            5300..=5363 => self.arp_params.pat.lanes[(id - 5300) as usize] = arp::PatLaneStep::unpack(v),
            3500 => self.arp_params.lane.on = v >= 0.5,
            3700..=3702 => self.osc_coarse_st[(id - 3700) as usize] = v.clamp(-64.0, 64.0),
            3501 => self.arp_params.lane.len = v.round().clamp(1.0, arp::LANE_MAX as f32) as u8,
            3504..=3535 => self.arp_params.lane.steps[(id - 3504) as usize] = arp::ArpStep::unpack(v),

            // Clip sequencer: (note, velocity) per step, note -1 = rest
            1600..=1663 => {
                let step = ((id - 1600) / 2) as usize;
                if id % 2 == 0 {
                    self.clip_notes[step] = (v.round() as i32).clamp(-1, 127) as i8;
                } else {
                    self.clip_vels[step] = v.clamp(0.0, 1.0);
                }
            }
            1664 => self.clip_len = (v.round() as i32).clamp(1, CLIP_STEPS as i32) as usize,

            // FX Rack
            270..=287 | 1400..=1431 | 1440..=1484 | 2000..=2199 if self.fx_params.set_id(id, v) => {}

            // Mod Matrix: 8 params per slot
            800..=1055 | 3000..=3255 => {
                let (idx, k) = modulation::mod_slot_field(id);
                let s = &mut self.mod_slots[idx];
                match k {
                    0 => s.source = ModSource::from_u8(v as u8),
                    1 => {
                        let d = v.max(0.0).round() as u32;
                        s.dest = if is_mod_dest(d) { d } else { 0 };
                        mod_dest::warm(s.dest);
                    }
                    2 => s.amount = v.clamp(-1.0, 1.0),
                    3 => s.bipolar = v >= 0.5,
                    4 => s.bypass = v >= 0.5,
                    5 => s.aux = ModSource::from_u8(v as u8),
                    6 => s.curve = v.clamp(-1.0, 1.0),
                    _ => s.aux_invert = v >= 0.5,
                }
            }

            // Dynamic EQ Global
            400 => self.eq.params.enabled = v >= 0.5,
            401 => self.eq.params.dry_wet = v.clamp(0.0, 1.0),
            402 => self.eq.params.shift_st = v.clamp(-24.0, 24.0),
            403 => self.eq.params.input_gain_db = v.clamp(-24.0, 24.0),
            404 => self.eq.params.output_gain_db = v.clamp(-24.0, 24.0),
            405 => self.eq.params.soft_saturation = v.clamp(0.0, 1.0),
            406 => self.eq.params.analog = v.clamp(0.0, 1.0),
            407 => self.eq.params.smoothness_pct = v.clamp(0.0, 20.0),
            408 => self.eq.params.nonlinear_gain = v.clamp(0.0, 1.0),
            409 => self.eq.params.ms_mode = v >= 0.5,
            410 => self.eq.params.agc_enabled = v >= 0.5,
            411 => self.eq.params.safety_limiter = v >= 0.5,
            412 => self.eq.params.hp_enabled = v >= 0.5,
            413 => self.eq.params.hp_freq_hz = v.clamp(16.0, 2000.0),
            414 => self.eq.params.hp_slope_db = (v.round() as usize).clamp(6, 120),
            415 => self.eq.params.lp_enabled = v >= 0.5,
            416 => self.eq.params.lp_freq_hz = v.clamp(200.0, 20_000.0),
            417 => self.eq.params.lp_slope_db = (v.round() as usize).clamp(6, 120),
            418 => self.eq.params.auto_listen_active = v >= 0.5,
            419 => self.eq.params.auto_listen_freq_hz = v.clamp(20.0, 20_000.0),
            420 => self.eq.params.auto_listen_q = v.clamp(0.5, 16.0),
            421 => self.eq.analyzer.max_bands = (v.round() as usize).clamp(1, 7),
            422 => self.eq.analyzer.paused = v >= 0.5,

            // Dynamic EQ Bands 0..6
            500..=709 => {
                let b_idx = ((id - 500) / 30) as usize;
                let k = (id - 500) % 30;
                if b_idx < NUM_EQ_BANDS {
                    let b = &mut self.eq.params.bands[b_idx];
                    match k {
                        0 => b.enabled = v >= 0.5,
                        1 => b.filter_type = EqFilterType::from_u8(v as u8),
                        2 => b.freq_hz = v.clamp(20.0, 20_000.0),
                        3 => b.gain_db = v.clamp(-24.0, 24.0),
                        4 => b.q = v.clamp(0.1, 16.0),
                        5 => b.slope = (v.round() as usize).clamp(1, 5),
                        6 => b.channel = BandChannel::from_u8(v as u8),
                        7 => b.dynamics.enabled = v >= 0.5,
                        8 => b.dynamics.dynamic_gain_db = v.clamp(-24.0, 24.0),
                        9 => b.dynamics.threshold_db = v.clamp(-60.0, 0.0),
                        10 => b.dynamics.level_gain_db = v.clamp(-24.0, 24.0),
                        11 => b.dynamics.attack_ms = v.clamp(0.0, 500.0),
                        12 => b.dynamics.release_ms = v.clamp(0.0, 2000.0),
                        13 => b.dynamics.transient_mix = v.clamp(0.0, 1.0),
                        14 => b.dynamics.rms_ms = v.clamp(0.0, 100.0),
                        15 => b.dynamics.peak_hold_ms = v.clamp(0.0, 200.0),
                        16 => b.dynamics.detector_delay_ms = v.clamp(0.0, 50.0),
                        17 => b.dynamics.link_channels = v.clamp(0.0, 1.0),
                        18 => b.dynamics.mode = DetectorMode::from_u8(v as u8),
                        19 => {}
                        20 => b.dynamics.input_tap = v >= 0.5,
                        21 => b.dynamics.shape = TransferShape::from_u8(v as u8),
                        22 => b.dynamics.bp_enabled = v >= 0.5,
                        23 => b.dynamics.bp_freq_hz = v.clamp(20.0, 20_000.0),
                        24 => b.dynamics.bp_q = v.clamp(0.2, 16.0),
                        25 => b.harmonics.depth = v.clamp(-1.0, 1.0),
                        26 => b.harmonics.linear = v >= 0.5,
                        27 => b.harmonics.semitones = v.clamp(1.0, 24.0),
                        28 => b.harmonics.max_count = (v.round() as usize).clamp(0, 6),
                        29 => b.harmonics.grid_mask = (v.round() as u32 & 0x3F) as u8,
                        _ => {}
                    }
                }
            }
            710..=716 => {
                let b_idx = (id - 710) as usize;
                self.eq.params.bands[b_idx].harmonics.dynamics_by_fundamental = v >= 0.5;
            }
            720..=751 => {
                let m = ((id - 720) / 8) as usize;
                let k = (id - 720) % 8;
                if m < NUM_EQ_MODS {
                    let mp = &mut self.eq.params.mods[m];
                    match k {
                        0 => mp.enabled = v >= 0.5,
                        1 => mp.mode = EqModMode::from_u8(v as u8),
                        2 => mp.target_band = (v.max(0.0) as usize).min(NUM_EQ_BANDS - 1),
                        3 => mp.target_param = EqModTarget::from_u8(v as u8),
                        4 => mp.rate_hz = v.clamp(0.05, 25.0),
                        5 => mp.depth = v.clamp(-1.0, 1.0),
                        6 => mp.pitch_offset_st = v.clamp(-24.0, 36.0),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if (400..800).contains(&id) {
            self.eq.refresh_eq_curves();
        }
    }

    pub fn get_param(&self, id: u32) -> f32 {
        match id {
            0 => self.master_gain,
            1 => self.bpm,
            2 => {
                if self.mono_mode {
                    1.0
                } else {
                    0.0
                }
            }
            3 => self.glide_ms,
            params::MOD_WHEEL => self.params.mod_wheel(),
            params::AFTERTOUCH => self.params.aftertouch(),
            1803 => self.porta_curve,
            1804 => {
                if self.porta_scaled {
                    1.0
                } else {
                    0.0
                }
            }
            1805 => {
                if self.note_follows_porta {
                    1.0
                } else {
                    0.0
                }
            }
            1806..=1809 => {
                if self.env_legato_inv[(id - 1806) as usize] {
                    1.0
                } else {
                    0.0
                }
            }
            1852 => {
                if self.fx_mod_exact {
                    1.0
                } else {
                    0.0
                }
            }
            1810..=1812 => self.osc_params[(id - 1810) as usize].stack as f32,
            1813..=1815 => {
                if self.osc_params[(id - 1813) as usize].wt_smooth {
                    1.0
                } else {
                    0.0
                }
            }
            1816..=1818 => self.osc_params[(id - 1816) as usize].sync_var,
            1820..=1851 => self.mod_slots[(id - modulation::MOD_SLOT_OUTPUT_BASE) as usize].output,
            3256..=3287 => self.mod_slots[(id - 3256) as usize + 32].output,
            3288..=3319 => self.mod_slots[(id - 3288) as usize + 32].aux_curve,
            2200..=2235 => {
                let o = &self.osc_params[((id - 2200) / 12) as usize];
                match (id - 2200) % 12 {
                    0 => o.smp_start,
                    1 => o.smp_end,
                    2 => o.smp_loop as u8 as f32,
                    3 => o.smp_loop_start,
                    4 => o.smp_loop_end,
                    5 => {
                        if o.smp_reverse {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    6 => {
                        if o.smp_keytrack {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    7 => o.smp_root,
                    8 => {
                        if o.smp_tempo_sync {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    9 => o.smp_bpm,
                    10 => o.wt_item as f32,
                    _ => o.smp_item as f32,
                }
            }
            multisample::PARAM_BASE..=multisample::PARAM_END => {
                let (o, k) = multisample::param_slot(id);
                self.osc_params[o].ms.get(k)
            }
            osc_opts::OPT_BASE..=osc_opts::OPT_END => match osc_opts::opt_slot(id) {
                Some((o, k)) => self.osc_params[o].opts.get(k),
                None => 0.0,
            },
            sample_play::PARAM_BASE..=sample_play::PARAM_END => {
                sample_play::param_slot(id).map_or(0.0, |(o, k)| self.osc_params[o].sx.get(k))
            }
            2500..=2559 => {
                let o = &self.osc_params[((id - 2500) / 20) as usize];
                match (id - 2500) % 20 {
                    0 => o.scan,
                    1 => o.uni_mode as f32,
                    2 => o.uni_range,
                    3 => o.uni_wt,
                    4 => o.uni_warp1,
                    5 => o.uni_warp2,
                    6 => o.uni_start,
                    7 => o.uni_span,
                    8 => o.gran_density,
                    9 => o.gran_len_ms,
                    k @ 10..=15 => o.gran_rand[(k - 10) as usize],
                    16 => o.gran_window as f32,
                    17 => o.spec_cut,
                    18 => o.spec_filter as f32,
                    _ => o.spec_mix,
                }
            }
            2305 | 2404 => self.sub_route as u8 as f32,
            mixer::MIX_PARAM_BASE..=mixer::MIX_PARAM_END => self.mix.get_param(id).unwrap_or(0.0),
            2360..=2391 => self.mod_slots[(id - modulation::MOD_SLOT_AUX_CURVE_BASE) as usize].aux_curve,
            18 => {
                if self.legato {
                    1.0
                } else {
                    0.0
                }
            }
            19 => {
                if self.porta_always {
                    1.0
                } else {
                    0.0
                }
            }
            4 => self.pitch_bend_st,
            5 => {
                if self.filter_series {
                    1.0
                } else {
                    0.0
                }
            }
            8 => {
                if self.pattern_playing {
                    1.0
                } else {
                    0.0
                }
            }
            9 => self.pattern_index as f32,
            10..=17 => self.macros[(id - 10) as usize],
            100..=159 => {
                let o = &self.osc_params[((id - 100) / 20) as usize];
                match (id - 100) % 20 {
                    0 => {
                        if o.enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    1 => o.mode as u8 as f32,
                    2 => o.bank as f32,
                    3 => o.octave as f32,
                    4 => o.semitone as f32,
                    5 => o.fine_cents,
                    6 => o.wt_pos,
                    7 => o.unison as f32,
                    8 => o.detune,
                    9 => o.blend,
                    10 => o.spread,
                    11 => o.phase,
                    12 => o.phase_rand,
                    13 => o.warp1_mode as u8 as f32,
                    14 => o.warp1_amt,
                    15 => o.warp2_mode as u8 as f32,
                    16 => o.warp2_amt,
                    17 => o.pan,
                    18 => o.level,
                    19 => o.route as u8 as f32,
                    _ => 0.0,
                }
            }
            160 => {
                if self.sub_params.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            161 => self.sub_params.shape as u8 as f32,
            162 => self.sub_params.octave as f32,
            163 => self.sub_params.level,
            164 => self.sub_params.pan,
            165 => {
                if self.sub_params.direct_out {
                    1.0
                } else {
                    0.0
                }
            }
            2400 => self.velo_amp,
            2401 => self.poly as f32,
            2402 => {
                if self.limit_same_note {
                    1.0
                } else {
                    0.0
                }
            }
            2403 => self.steal_priority as f32,
            170 => {
                if self.noise_params.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            171 => self.noise_params.kind as u8 as f32,
            172 => self.noise_params.level,
            173 => self.noise_params.pitch,
            174 => {
                if self.noise_params.one_shot {
                    1.0
                } else {
                    0.0
                }
            }
            175 => self.noise_params.route as u8 as f32,
            176 => self.noise_params.color,
            177 => self.noise_params.pan,
            180..=199 => {
                let f = if id < 190 {
                    &self.filter1_params
                } else {
                    &self.filter2_params
                };
                match id % 10 {
                    0 => {
                        if f.enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    1 => f.kind as u8 as f32,
                    2 => f.cutoff_hz,
                    3 => f.resonance,
                    4 => f.drive,
                    5 => f.fat,
                    6 => f.mix,
                    7 => f.keytrack,
                    8 => self.filter_extra[(id / 190) as usize].pan,
                    9 => {
                        if self.filter_extra[(id / 190) as usize].clean {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    _ => 0.0,
                }
            }
            200..=229 | 290..=297 | 2410..=2421 | envelope::EXTRA_PARAM_BASE..=envelope::EXTRA_PARAM_END => {
                envelope::get_param(&self.env_params, id).unwrap_or(0.0)
            }
            230..=269 | 1100..=1159 => {
                let (idx, k) = lfo_field(id);
                let l = &self.lfo_params[idx];
                match k {
                    0 => l.mode as u8 as f32,
                    1 => l.shape as f32,
                    2 => l.trig as u8 as f32,
                    3 => l.rate_hz,
                    4 => {
                        if l.bpm_sync {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    5 => l.sync_div as f32,
                    6 => l.smooth,
                    7 => l.phase,
                    8 => l.delay_ms,
                    _ => l.rise_ms,
                }
            }
            1200..=1359 => {
                let i = (id - 1200) as usize;
                self.lfo_params[i / LFO_CUSTOM_POINTS].custom[i % LFO_CUSTOM_POINTS]
            }
            1780..=1789 => {
                if self.lfo_params[(id - 1780) as usize].graph_on {
                    1.0
                } else {
                    0.0
                }
            }
            1790..=1799 => self.lfo_params[(id - 1790) as usize].rate_opts as f32,
            3710 => self.lfo_params[0].rate_scale,
            3711 => self.swing_div as f32,
            3720..=3759 => {
                let l = &self.lfo_params[((id - 3720) / 4) as usize];
                match (id - 3720) % 4 {
                    0 => l.delay_div as f32,
                    1 => l.rise_div as f32,
                    2 => l.timing_sync as u8 as f32,
                    _ => l.loop_pt as f32,
                }
            }
            1700..=1779 => {
                let l = &self.lfo_params[((id - 1700) / 8) as usize];
                match (id - 1700) % 8 {
                    0 => l.direction as f32,
                    1 => {
                        if l.mono {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    2 => l.loop_x().unwrap_or(1.0),
                    3 => l.trip_dot as f32,
                    4 => {
                        if l.host {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    5 => {
                        if l.swing {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    6 => {
                        if l.phase_snap {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    _ => l.sh_view as f32,
                }
            }
            1360..=1399 => {
                let l = &self.lfo_params[((id - 1360) / 4) as usize];
                match (id - 1360) % 4 {
                    0 => l.depth,
                    1 => l.skew,
                    2 => l.steps as f32,
                    _ => {
                        if l.invert {
                            1.0
                        } else {
                            0.0
                        }
                    }
                }
            }
            2600..=2823 => self.fx.sc.get(id),
            1500 => {
                if self.arp_params.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            1501 => self.arp_params.mode as f32,
            1502 => self.arp_params.rate_div as f32,
            1503 => self.arp_params.octaves as f32,
            1900 => self.arp_params.shape as f32,
            1901 => self.arp_params.rate_hz_mode as u8 as f32,
            1902 => self.arp_params.rate_idx as f32,
            1903 => self.arp_params.rate_hz,
            1904 => self.arp_params.trip as u8 as f32,
            1905 => self.arp_params.dot as u8 as f32,
            1906 => self.arp_params.shift as f32,
            1907 => self.arp_params.range as f32,
            1908 => self.arp_params.range_shape as f32,
            1909 => self.arp_params.thru as u8 as f32,
            1910 => self.arp_params.offset as f32,
            1911 => self.arp_params.repeats as f32,
            1912 => self.arp_params.chance,
            1913 => self.arp_params.chance_pre as u8 as f32,
            1914 => self.arp_params.retrig_launch as u8 as f32,
            1915 => self.arp_params.retrig_rate_on as u8 as f32,
            1916 => self.arp_params.retrig_rate_idx as f32,
            1917 => self.arp_params.retrig_note as u8 as f32,
            1918 => self.arp_params.retrig_first as u8 as f32,
            1919 => self.arp_params.vel_on as u8 as f32,
            1920 => self.arp_params.vel_retrig as u8 as f32,
            1921 => self.arp_params.vel_decay,
            1922 => self.arp_params.vel_target,
            1923 => self.arp_params.launch_quant as f32,
            1924 => self.arp_slot as f32,
            1507 => self.kb.transpose as f32,
            1508 => self.kb.key as f32,
            1509 => self.kb.scale as f32,
            1510 => self.kb.bend_up as f32,
            1511 => self.kb.bend_down as f32,
            1512 => self.kb.bend,
            1513 => self.kb.hold as u8 as f32,
            1514 => self.clip_slot as f32,
            1515 => self.clip_trigger as f32,
            1516 => self.clip_trig_oct as f32,
            1517 => self.arp_trig_oct as f32,
            1925 => self.clip_params.loop_start as f32,
            1926 => self.clip_params.loop_end as f32,
            1927 => self.clip_params.offset as f32,
            1928 => self.clip_params.feel as f32,
            1929 => self.clip_params.enabled as u8 as f32,
            1930 => self.clip_params.length as f32,
            1931 => self.clip_params.kb_span as f32,
            1932 => self.clip_params.trans as f32,
            1933 => self.clip_params.mode as f32,
            1934 => self.clip_params.time as f32,
            1935 => self.clip_params.rate as f32,
            1936 => self.clip_params.launch_quant as f32,
            1937 => self.clip_params.retrig as u8 as f32,
            1938 => self.clip_params.velo_trig as u8 as f32,
            1939 => self.clip_params.note_gate as u8 as f32,
            1940..=1999 | 7000..=7963 => seqbank::clip_note_index(id).map_or(0.0, |k| self.clip.notes[k].pack()),
            5400..=5463 => self.clip.lanes[(id - 5400) as usize].pack(),
            5000 => self.clip_params.offset_quant as f32,
            5010 => self.arp_params.pat.length as f32,
            5011 => self.arp_params.pat.mode as f32,
            5012 => self.arp_params.pat.time as f32,
            5013 => self.arp_params.pat.step_mode as f32,
            5014 => self.arp_params.pat.wrap as f32,
            5015 => self.arp_params.pat.pitch as f32,
            5016 => self.arp_params.pat.range as f32,
            5017 => self.arp_params.pat.accent,
            5018 => self.arp_params.key_lo as f32,
            5019 => self.arp_params.key_hi as f32,
            5020 => self.arp_params.vel_lo as f32,
            5021 => self.arp_params.vel_hi as f32,
            5100..=5163 => self.arp_params.pat.notes[(id - 5100) as usize].pack(),
            5200..=5263 => self.arp_params.pat.auto[(id - 5200) as usize].pack(),
            5026..=5028 => self.arp_params.pat.lane_target[(id - 5026) as usize] as f32,
            5300..=5363 => self.arp_params.pat.lanes[(id - 5300) as usize].pack(),
            3500 => self.arp_params.lane.on as u8 as f32,
            3700..=3702 => self.osc_coarse_st[(id - 3700) as usize],
            3501 => self.arp_params.lane.len as f32,
            3504..=3535 => self.arp_params.lane.steps[(id - 3504) as usize].pack(),
            1504 => self.arp_params.gate,
            1505 => self.arp_params.swing,
            1506 => {
                if self.arp_params.latch {
                    1.0
                } else {
                    0.0
                }
            }
            1600..=1663 => {
                let step = ((id - 1600) / 2) as usize;
                if id % 2 == 0 {
                    self.clip_notes[step] as f32
                } else {
                    self.clip_vels[step]
                }
            }
            1664 => self.clip_len as f32,
            270 => {
                if self.fx_params.dist_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            270..=287 | 1400..=1431 | 1440..=1484 | 2000..=2199 if self.fx_params.get_id(id).is_some() => {
                self.fx_params.get_id(id).unwrap_or(0.0)
            }
            275 => {
                if self.fx_params.hyper_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            280 => {
                if self.fx_params.ott_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            283 => {
                if self.fx_params.delay_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            800..=1055 | 3000..=3255 => {
                let (idx, k) = modulation::mod_slot_field(id);
                let s = &self.mod_slots[idx];
                match k {
                    0 => s.source as u8 as f32,
                    1 => s.dest as f32,
                    2 => s.amount,
                    3 if s.bipolar => 1.0,
                    4 if s.bypass => 1.0,
                    5 => s.aux as u8 as f32,
                    6 => s.curve,
                    7 if s.aux_invert => 1.0,
                    _ => 0.0,
                }
            }
            400 => {
                if self.eq.params.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            401 => self.eq.params.dry_wet,
            402 => self.eq.params.shift_st,
            403 => self.eq.params.input_gain_db,
            404 => self.eq.params.output_gain_db,
            405 => self.eq.params.soft_saturation,
            406 => self.eq.params.analog,
            407 => self.eq.params.smoothness_pct,
            408 => self.eq.params.nonlinear_gain,
            409 => {
                if self.eq.params.ms_mode {
                    1.0
                } else {
                    0.0
                }
            }
            410 => {
                if self.eq.params.agc_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            411 => {
                if self.eq.params.safety_limiter {
                    1.0
                } else {
                    0.0
                }
            }
            412 => {
                if self.eq.params.hp_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            413 => self.eq.params.hp_freq_hz,
            414 => self.eq.params.hp_slope_db as f32,
            415 => {
                if self.eq.params.lp_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            416 => self.eq.params.lp_freq_hz,
            417 => self.eq.params.lp_slope_db as f32,
            418 => {
                if self.eq.params.auto_listen_active {
                    1.0
                } else {
                    0.0
                }
            }
            419 => self.eq.params.auto_listen_freq_hz,
            420 => self.eq.params.auto_listen_q,
            421 => self.eq.analyzer.max_bands as f32,
            422 => {
                if self.eq.analyzer.paused {
                    1.0
                } else {
                    0.0
                }
            }
            500..=709 => {
                let b = &self.eq.params.bands[((id - 500) / 30) as usize];
                match (id - 500) % 30 {
                    0 => {
                        if b.enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    1 => b.filter_type as u8 as f32,
                    2 => b.freq_hz,
                    3 => b.gain_db,
                    4 => b.q,
                    5 => b.slope as f32,
                    6 => b.channel as u8 as f32,
                    7 => {
                        if b.dynamics.enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    8 => b.dynamics.dynamic_gain_db,
                    9 => b.dynamics.threshold_db,
                    10 => b.dynamics.level_gain_db,
                    11 => b.dynamics.attack_ms,
                    12 => b.dynamics.release_ms,
                    13 => b.dynamics.transient_mix,
                    14 => b.dynamics.rms_ms,
                    15 => b.dynamics.peak_hold_ms,
                    16 => b.dynamics.detector_delay_ms,
                    17 => b.dynamics.link_channels,
                    18 => b.dynamics.mode as u8 as f32,
                    20 => {
                        if b.dynamics.input_tap {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    21 => b.dynamics.shape as u8 as f32,
                    22 => {
                        if b.dynamics.bp_enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    23 => b.dynamics.bp_freq_hz,
                    24 => b.dynamics.bp_q,
                    25 => b.harmonics.depth,
                    26 => {
                        if b.harmonics.linear {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    27 => b.harmonics.semitones,
                    28 => b.harmonics.max_count as f32,
                    29 => b.harmonics.grid_mask as f32,
                    _ => 0.0,
                }
            }
            710..=716 => {
                if self.eq.params.bands[(id - 710) as usize]
                    .harmonics
                    .dynamics_by_fundamental
                {
                    1.0
                } else {
                    0.0
                }
            }
            720..=751 => {
                let mp = &self.eq.params.mods[((id - 720) / 8) as usize];
                match (id - 720) % 8 {
                    0 => {
                        if mp.enabled {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    1 => mp.mode as u8 as f32,
                    2 => mp.target_band as f32,
                    3 => mp.target_param as u8 as f32,
                    4 => mp.rate_hz,
                    5 => mp.depth,
                    6 => mp.pitch_offset_st,
                    _ => 0.0,
                }
            }
            _ => 0.0,
        }
    }

    /// Packs live telemetry into `dst`; offsets are the half-open ranges named in `telemetry`:
    /// - [0, 768): spectrum, static EQ curve, dynamic EQ curve, Auto-EQ source and target (dB), scope; 128 each
    /// - [768, 789): per band dynamic gain dB, effective frequency Hz, detector level dB; 7 each
    /// - [789, 800): LFO 1-4 X, LFO 1-4 Y, ENV 1-3
    /// - [800, 812): meters in L/R, out L/R, total GR dB, tracked pitch Hz, arp slot playing, current step, 4
    ///   analyzer flags
    /// - [812, 832): LFO 5-10 X, LFO 5-10 Y, ENV 4, arp held count, FX meters (2), playing clip slots (bit per
    ///   slot), arp note, clip position, clip note
    /// - [832, 859): oscillator playheads, then 8 grain positions per oscillator; -1 when idle
    /// - [864, 903): sidechain gain dB, key level dB and cycle position per FX module; 903 unused
    /// Dynamic EQ action `action`: 0 = EQUALIZE, 1 = SEPARATE, 2 = REMOVE RESONANCES (each a no-op unless
    /// `DynamicEq::auto_eq_ready`), 3 = toggle analyse source, 4 = toggle analyse target, 5 = swap source and
    /// target, 6 = reset analysis, 7 = swap band gains, 8 = invert band gains, 9 = reset bands,
    /// 10..=14 = load source profile 0..=4. The automatic equalizer keeps the band sidechain keys it sets.
    pub fn eq_action(&mut self, action: u32) {
        use sidechain::{SC_EQ_SRC, SC_ID_BASE};
        for b in 0..NUM_EQ_BANDS {
            self.eq.sc_src[b] = self.fx.sc.base[SC_EQ_SRC + b] as u8;
        }
        match action {
            0..=2 => {
                if self.eq.trigger_auto_eq(action as u8) {
                    for b in 0..NUM_EQ_BANDS {
                        let k = self.eq.sc_src[b] as f32;
                        if self.fx.sc.base[SC_EQ_SRC + b] != k {
                            self.fx.sc.set(SC_ID_BASE + (SC_EQ_SRC + b) as u32, k);
                        }
                    }
                }
            }
            3 => {
                let next = !self.eq.analyzer.analyzing_source;
                self.eq.analyzer.start_analyze_source(next);
            }
            4 => {
                let next = !self.eq.analyzer.analyzing_target;
                self.eq.analyzer.start_analyze_target(next);
            }
            5 => self.eq.analyzer.swap_source_and_target(),
            6 => self.eq.analyzer.reset_analysis(),
            7 => self.eq.swap_all_gains(),
            8 => self.eq.invert_all_gains(),
            9 => self.eq.reset_bands(),
            10..=14 => self.eq.analyzer.load_source_profile((action - 10) as u8),
            _ => {}
        }
        self.eq.refresh_eq_curves();
    }

    /// The band sidechain key SEPARATE uses: the first set in the parameters, as `eq_action` reads them.
    fn eq_separate_key(&self) -> u8 {
        let base = &self.fx.sc.base[sidechain::SC_EQ_SRC..sidechain::SC_EQ_SRC + NUM_EQ_BANDS];
        base.iter().map(|&k| k as u8).find(|&k| k != 0).unwrap_or(0)
    }

    /// Plays one input: a param change or a note.
    pub fn apply_input(&mut self, input: params::Input) {
        use crate::midi_map::MidiAction;
        match input {
            MidiAction::NoteOn { note, velocity } => self.note_on(note & 0x7F, velocity),
            MidiAction::NoteOff {
                note,
                velocity: Some(v),
            } => self.note_off_velocity(note & 0x7F, v),
            MidiAction::NoteOff { note, velocity: None } => self.note_off(note & 0x7F),
            MidiAction::NoteExpression { note, kind, value } => self.set_note_expression(note & 0x7F, kind, value),
            MidiAction::Param { id, value } => self.set_param(id, value),
            MidiAction::AllNotesOff => self.all_notes_off(),
            MidiAction::Learned => {}
        }
    }

    /// Writes only the telemetry setting param `id` can move: the EQ curves, for an EQ param (400..800). Returns
    /// false, writing nothing, for any other param.
    pub fn write_param_telemetry(&self, id: u32, dst: &mut [f32]) -> bool {
        use telemetry as t;
        if !(400..800).contains(&id) || dst.len() < TELEMETRY_LEN {
            return false;
        }
        dst[t::EQ_STATIC..t::EQ_STATIC + 128].copy_from_slice(&self.eq.static_curve_db);
        dst[t::EQ_DYNAMIC..t::EQ_DYNAMIC + 128].copy_from_slice(&self.eq.dynamic_curve_db);
        true
    }

    pub fn write_telemetry(&self, dst: &mut [f32]) {
        use telemetry as t;
        if dst.len() < TELEMETRY_LEN {
            return;
        }
        dst[t::SPECTRUM..t::SPECTRUM + SPEC_BINS].copy_from_slice(&self.eq.analyzer.live_db);
        dst[t::EQ_STATIC..t::EQ_STATIC + 128].copy_from_slice(&self.eq.static_curve_db);
        dst[t::EQ_DYNAMIC..t::EQ_DYNAMIC + 128].copy_from_slice(&self.eq.dynamic_curve_db);
        dst[t::AUTO_SOURCE..t::AUTO_SOURCE + 128].copy_from_slice(&self.eq.analyzer.source_db);
        dst[t::AUTO_TARGET..t::AUTO_TARGET + 128].copy_from_slice(&self.eq.analyzer.target_db);
        dst[t::SCOPE..t::SCOPE + 128].copy_from_slice(&self.scope);
        dst[t::BAND_DYN_GAIN..t::BAND_DYN_GAIN + 7].copy_from_slice(&self.eq.band_dyn_gain_db);
        dst[t::BAND_EFF_FREQ..t::BAND_EFF_FREQ + 7].copy_from_slice(&self.eq.band_eff_freq_hz);
        dst[t::BAND_DET_LEVEL..t::BAND_DET_LEVEL + 7].copy_from_slice(&self.eq.band_det_level_db);
        dst[t::LFO_X..t::LFO_X + 4].copy_from_slice(&self.lfo_vis_x[..4]);
        dst[t::LFO_Y..t::LFO_Y + 4].copy_from_slice(&self.lfo_vis_y[..4]);
        dst[t::ENV..t::ENV + 3].copy_from_slice(&self.env_vis[..3]);
        dst[t::LFO_X_EXT..t::LFO_X_EXT + 6].copy_from_slice(&self.lfo_vis_x[4..]);
        dst[t::LFO_Y_EXT..t::LFO_Y_EXT + 6].copy_from_slice(&self.lfo_vis_y[4..]);
        dst[t::ENV_4] = self.env_vis[3];
        dst[t::ARP_HELD] = self.arp.held_len() as f32;
        dst[t::ARP_NOTE] = if self.arp_params.enabled && self.arp.playing().next().is_some() {
            self.arp_last_note as f32
        } else {
            -1.0
        };
        dst[t::CLIP_POS] = self.clip.position;
        dst[t::CLIP_SLOTS] = self.clip_slots_playing() as f32;
        dst[t::CLIP_NOTE] = if self.clip.is_sounding() {
            self.clip.last_note as f32
        } else {
            -1.0
        };
        (dst[t::FX_COMP_GR], dst[t::FX_MULTIBAND_GAIN]) = self.fx.meters();
        dst[t::METER_IN_L] = self.eq.meter_in_l;
        dst[t::METER_IN_R] = self.eq.meter_in_r;
        dst[t::METER_OUT_L] = self.eq.meter_out_l;
        dst[t::METER_OUT_R] = self.eq.meter_out_r;
        dst[t::TOTAL_GR] = self.eq.total_gr_db;
        dst[t::PITCH_HZ] = self.last_pitch_hz;
        dst[t::ARP_SLOT_PLAYING] = self.arp_rack_playing().unwrap_or(self.arp_slot as usize) as f32;
        dst[t::CURRENT_STEP] = self.current_step as f32;
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        dst[t::ANALYZING_SOURCE] = flag(self.eq.analyzer.analyzing_source);
        dst[t::ANALYZING_TARGET] = flag(self.eq.analyzer.analyzing_target);
        dst[t::SOURCE_HAS_DATA] = flag(self.eq.analyzer.source_has_data);
        dst[t::TARGET_HAS_DATA] = flag(self.eq.analyzer.target_has_data);
        dst[OSC_TELE_BASE..TELEMETRY_LEN].fill(-1.0);
        dst[t::EQUALIZE_READY] = flag(self.eq.auto_eq_ready(dynamic_eq::AUTO_EQUALIZE));
        dst[t::SEPARATE_READY] = flag(
            self.eq
                .auto_eq_ready_keyed(dynamic_eq::AUTO_SEPARATE, self.eq_separate_key()),
        );
        dst[t::CLIP_REC] = self.clip_rec.phase as f32;
        if let Some(v) = self.voices.iter().filter(|v| v.active).max_by_key(|v| v.age) {
            for (o, st) in v.oscs.iter().enumerate() {
                dst[OSC_TELE_BASE + o] = st.playhead;
                let g0 = OSC_TELE_BASE + 3 + o * OSC_TELE_GRAINS;
                for (slot, g) in dst[g0..g0 + OSC_TELE_GRAINS].iter_mut().zip(st.grain_positions()) {
                    *slot = g;
                }
            }
        }
        self.sc_write_telemetry(dst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_eq_compresses_and_expands_accurately() {
        let mut eq = DynamicEq::new(48_000.0);
        eq.reset_bands();
        // Band 0: Peak at 200 Hz, static 0 dB, dynamic -12 dB
        eq.params.bands[0].enabled = true;
        eq.params.bands[0].freq_hz = 200.0;
        eq.params.bands[0].q = 1.4;
        eq.params.bands[0].gain_db = 0.0;
        eq.params.bands[0].dynamics.enabled = true;
        eq.params.bands[0].dynamics.dynamic_gain_db = -12.0;
        eq.params.bands[0].dynamics.threshold_db = -30.0;
        eq.params.bands[0].dynamics.attack_ms = 2.0;
        eq.params.bands[0].dynamics.release_ms = 40.0;

        // Feed loud 200 Hz sine wave -> dynamic gain must move strongly negative!
        for n in 0..8000 {
            let x = (TAU * 200.0 * (n as f32) / 48_000.0).sin() * 0.7;
            let _ = eq.process_sample(x, x, 200.0, 0.0, &[0.0; 7], &[0.0; 7], &[0.0; 7]);
        }
        assert!(
            eq.band_dyn_gain_db[0] < -3.5,
            "Expected strong downward compression, got {} dB",
            eq.band_dyn_gain_db[0]
        );
    }

    #[test]
    fn pitch_tracking_modulator_locks_band_to_played_bass_note() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.eq.params.enabled = true;
        for (m, offset) in [(0usize, 0.0_f32), (1, 12.0)] {
            eng.eq.params.bands[m].enabled = true;
            eng.eq.params.mods[m].enabled = true;
            eng.eq.params.mods[m].mode = EqModMode::PitchTrack;
            eng.eq.params.mods[m].target_band = m;
            eng.eq.params.mods[m].target_param = EqModTarget::BandFreq;
            eng.eq.params.mods[m].pitch_offset_st = offset;
        }
        eng.note_on(36, 1.0); // C2 = 65.41 Hz
        let mut l = vec![0.0_f32; 128];
        let mut r = vec![0.0_f32; 128];
        for _ in 0..6 {
            eng.process_block(&mut l, &mut r);
        }
        assert!(
            (eng.eq.band_eff_freq_hz[0] - 65.41).abs() < 2.0,
            "Expected band 0 to track C2 (~65.4 Hz), got {}",
            eng.eq.band_eff_freq_hz[0]
        );
        assert!(
            (eng.eq.band_eff_freq_hz[1] - 130.81).abs() < 3.5,
            "Expected band 1 to track C3 (+12st ~130.8 Hz), got {}",
            eng.eq.band_eff_freq_hz[1]
        );
    }

    #[test]
    fn auto_eq_equalize_separate_and_remove_resonances_work() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.note_on(33, 1.0);
        eng.eq.analyzer.start_analyze_target(true);
        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        for _ in 0..24 {
            eng.process_block(&mut l, &mut r);
        }
        eng.eq.analyzer.start_analyze_target(false);
        assert!(eng.eq.analyzer.target_has_data);

        // Equalize against Club Sub profile
        eng.eq.analyzer.load_source_profile(0);
        eng.eq.trigger_auto_eq(0);
        let active_eq = eng.eq.params.bands.iter().filter(|b| b.enabled).count();
        assert!(active_eq >= 2, "EQUALIZE should configure multiple bands");

        // Separate against the Pink reference profile
        eng.eq.analyzer.load_source_profile(4);
        eng.eq.trigger_auto_eq(1);
        let active_sep = eng.eq.params.bands.iter().filter(|b| b.enabled).count();
        assert!(active_sep >= 1, "SEPARATE should configure unmasking band(s)");

        // Remove Resonances
        eng.eq.trigger_auto_eq(2);
        let res_bands: Vec<_> = eng.eq.params.bands.iter().filter(|b| b.enabled).collect();
        for b in &res_bands {
            assert!(
                b.dynamics.dynamic_gain_db < 0.0,
                "Resonance notches should cut dynamically"
            );
        }
    }

    fn eng_with_source_and_target() -> BassSynthEngine {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.note_on(33, 1.0);
        eng.eq.analyzer.start_analyze_target(true);
        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        for _ in 0..24 {
            eng.process_block(&mut l, &mut r);
        }
        eng.eq.analyzer.start_analyze_target(false);
        eng.eq_action(10);
        eng
    }

    #[test]
    fn separate_without_a_sidechain_key_is_not_ready_and_changes_nothing() {
        let mut eng = eng_with_source_and_target();
        let mut tel = vec![0.0; TELEMETRY_LEN];
        eng.write_telemetry(&mut tel);
        assert_eq!(tel[telemetry::EQUALIZE_READY], 1.0);
        assert_eq!(tel[telemetry::SEPARATE_READY], 0.0);
        let before = format!("{:?}", eng.eq.params.bands);
        eng.eq_action(dynamic_eq::AUTO_SEPARATE as u32);
        assert_eq!(format!("{:?}", eng.eq.params.bands), before);
    }

    #[test]
    fn separate_keys_every_band_it_writes_to_the_competing_source() {
        use sidechain::{SC_EQ_SRC, SC_ID_BASE};
        let mut eng = eng_with_source_and_target();
        eng.fx.sc.set(SC_ID_BASE + (SC_EQ_SRC + NUM_EQ_BANDS - 1) as u32, 3.0);
        let mut tel = vec![0.0; TELEMETRY_LEN];
        eng.write_telemetry(&mut tel);
        assert_eq!(tel[telemetry::SEPARATE_READY], 1.0);
        eng.eq_action(dynamic_eq::AUTO_SEPARATE as u32);
        let written: Vec<usize> = (0..NUM_EQ_BANDS).filter(|&b| eng.eq.params.bands[b].enabled).collect();
        assert!(!written.is_empty());
        for b in written {
            assert_eq!(eng.fx.sc.base[SC_EQ_SRC + b], 3.0, "band {b}");
            assert_eq!(eng.eq.params.bands[b].gain_db, 0.0, "band {b}");
            assert!(eng.eq.params.bands[b].dynamics.dynamic_gain_db < 0.0, "band {b}");
        }
    }

    #[test]
    fn equalize_without_analysis_is_not_ready_and_changes_nothing() {
        let mut eng = BassSynthEngine::new(48_000.0);
        let mut tel = vec![0.0; TELEMETRY_LEN];
        eng.write_telemetry(&mut tel);
        assert_eq!(tel[telemetry::EQUALIZE_READY], 0.0);
        let before = format!("{:?}", eng.eq.params.bands);
        eng.eq_action(dynamic_eq::AUTO_EQUALIZE as u32);
        assert_eq!(format!("{:?}", eng.eq.params.bands), before);
    }

    fn goertzel_power(buf: &[f32], freq_hz: f32, sample_rate: f32) -> f32 {
        let omega = TAU * freq_hz / sample_rate;
        let coeff = 2.0 * omega.cos();
        let mut q1 = 0.0_f32;
        let mut q2 = 0.0_f32;
        for &x in buf {
            let q0 = coeff * q1 - q2 + x;
            q2 = q1;
            q1 = q0;
        }
        (q1 * q1 + q2 * q2 - q1 * q2 * coeff).max(0.0)
    }

    #[test]
    fn sample_and_granular_pitch_tracks_c2_at_44100_and_48000() {
        let sample_lib = SampleLibrary::new();
        let wt_lib = WavetableLibrary::new();

        for &sr in &[44_100.0_f32, 48_000.0_f32] {
            for &mode in &[OscMode::Sample, OscMode::Granular] {
                let mut osc = OscState::new();
                let params = OscParams {
                    enabled: true,
                    mode,
                    bank: 0,
                    detune: 0.0,
                    wt_pos: 0.0,
                    warp1_amt: 0.5,
                    warp2_amt: 0.5,
                    level: 1.0,
                    ..Default::default()
                };

                let mut rng = Rng::new(0x1234_5678);
                osc.note_on(&params, &mut rng, false);

                let n = 16_384usize;
                let mut mono = Vec::with_capacity(n);
                for _ in 0..n {
                    let (l, r) = osc.process_sample(
                        &params,
                        65.41, // C2
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                        &wt_lib,
                        &sample_lib,
                        sr,
                        &mut rng,
                    );
                    mono.push(0.5 * (l + r));
                }

                let slice = &mono[2048..];
                let fund_power = goertzel_power(slice, 65.41, sr) + goertzel_power(slice, 130.82, sr);
                let alias_power = goertzel_power(slice, 2756.0, sr) + goertzel_power(slice, 3000.0, sr);
                assert!(
                    fund_power > 100.0 && fund_power > alias_power * 20.0,
                    "Mode {mode:?} at {sr} Hz failed C2 pitch check: fund={fund_power}, alias={alias_power}"
                );
            }
        }
    }

    #[test]
    fn phaser_filter_remains_bounded_at_high_resonance_low_cutoff() {
        let mut filt = StereoSynthFilter::new();
        let params = SynthFilterParams {
            enabled: true,
            kind: SynthFilterType::Phaser,
            cutoff_hz: 24.0,
            resonance: 0.98,
            drive: 1.0,
            fat: 0.5,
            mix: 1.0,
            keytrack: 0.0,
        };
        let mut peak = 0.0_f32;
        for i in 0..10_000 {
            let x = (TAU * 55.0 * (i as f32) / 48_000.0).sin() * 0.9;
            let (yl, yr) = filt.process_sample(x, -x, &params, 0.0, 0.0, 33.0, 48_000.0);
            assert!(
                yl.is_finite() && yr.is_finite(),
                "Phaser produced non-finite output at sample {i}"
            );
            peak = peak.max(yl.abs()).max(yr.abs());
        }
        assert!(
            peak > 0.05 && peak <= 1.5,
            "Phaser output out of expected bounds: {peak}"
        );
    }

    #[test]
    fn modulated_eq_dynamic_gain_drives_detector() {
        let mut eq = DynamicEq::new(48_000.0);
        eq.reset_bands();
        eq.params.bands[0].enabled = true;
        eq.params.bands[0].freq_hz = 200.0;
        eq.params.bands[0].q = 1.2;
        eq.params.bands[0].gain_db = 0.0;
        eq.params.bands[0].dynamics.enabled = true;
        eq.params.bands[0].dynamics.dynamic_gain_db = 0.0; // Base dynamic gain is 0; modulation supplies -18 dB
        eq.params.bands[0].dynamics.threshold_db = -30.0;
        eq.params.bands[0].dynamics.attack_ms = 2.0;
        eq.params.bands[0].dynamics.release_ms = 40.0;
        eq.refresh_eq_curves();

        let synth_dyn = [-18.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        for n in 0..8000 {
            let x = (TAU * 200.0 * (n as f32) / 48_000.0).sin() * 0.7;
            let _ = eq.process_sample(x, x, 200.0, 0.0, &[0.0; 7], &[0.0; 7], &synth_dyn);
        }
        assert!(
            eq.band_dyn_gain_db[0] < -4.0,
            "Modulated dynamic gain had no effect: got {} dB",
            eq.band_dyn_gain_db[0]
        );
    }

    #[test]
    fn independent_harmonics_detector_runs_with_zero_static_gain() {
        let mut eq = DynamicEq::new(48_000.0);
        eq.reset_bands();
        eq.params.bands[0].enabled = true;
        eq.params.bands[0].filter_type = EqFilterType::Peak;
        eq.params.bands[0].freq_hz = 100.0;
        eq.params.bands[0].q = 1.4;
        eq.params.bands[0].gain_db = 0.0;
        eq.params.bands[0].dynamics.enabled = true;
        eq.params.bands[0].dynamics.dynamic_gain_db = -12.0;
        eq.params.bands[0].dynamics.threshold_db = -30.0;
        eq.params.bands[0].dynamics.attack_ms = 2.0;
        eq.params.bands[0].dynamics.release_ms = 40.0;
        eq.params.bands[0].harmonics.depth = 1.0;
        eq.params.bands[0].harmonics.linear = true;
        eq.params.bands[0].harmonics.semitones = 12.0;
        eq.params.bands[0].harmonics.max_count = 3;
        eq.params.bands[0].harmonics.grid_mask = 0b0011_1111;
        eq.params.bands[0].harmonics.dynamics_by_fundamental = false;
        eq.refresh_eq_curves();

        // Feed energy only at 2nd harmonic (200 Hz) so independent harmonic detector must trigger
        for n in 0..8000 {
            let x = (TAU * 200.0 * (n as f32) / 48_000.0).sin() * 0.7;
            let _ = eq.process_sample(x, x, 100.0, 0.0, &[0.0; 7], &[0.0; 7], &[0.0; 7]);
        }
        eq.update_curve_telemetry();
        let bin_200 = (crate::math::freq_to_norm(200.0) * (SPEC_BINS - 1) as f32).round() as usize;
        assert!(
            eq.dynamic_curve_db[bin_200] < -2.0,
            "Independent harmonic detector failed to attenuate 200 Hz: {} dB",
            eq.dynamic_curve_db[bin_200]
        );

        // Also check static harmonics appear in static_curve_db when static gain_db > 0
        eq.params.bands[0].gain_db = 8.0;
        eq.refresh_eq_curves();
        assert!(
            eq.static_curve_db[bin_200] > 2.0,
            "Static harmonics missing from static_curve_db at 200 Hz: {} dB",
            eq.static_curve_db[bin_200]
        );
    }

    #[test]
    fn mono_legato_stack_and_poly_to_mono_switch_clean_up_voices() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(2, 1.0); // Mono
        eng.note_on(36, 0.9);
        eng.note_on(48, 0.9);
        assert_eq!(eng.voices[0].note, 48);
        assert!(eng.voices[0].held);

        // Releasing second legato note glides back to still-held first note
        eng.note_off(48);
        assert!(eng.voices[0].held, "Voice should remain held on legato release");
        assert_eq!(eng.voices[0].note, 36);
        assert!((eng.voices[0].target_midi - 36.0).abs() < 1e-4);

        eng.note_off(36);
        assert!(!eng.voices[0].held);

        // Poly -> Mono switch must release all poly voices cleanly
        eng.set_param(2, 0.0); // Poly
        eng.note_on(36, 0.9);
        eng.note_on(40, 0.9);
        eng.note_on(43, 0.9);
        eng.note_on(48, 0.9);
        assert_eq!(eng.voices.iter().filter(|v| v.held && v.active).count(), 4);

        eng.set_param(2, 1.0); // Switch back to Mono
        assert!(eng.voices.iter().all(|v| !v.held), "Poly->Mono switch left held voices");
        let mut l = vec![0.0_f32; 512];
        let mut r = vec![0.0_f32; 512];
        for _ in 0..80 {
            eng.process_block(&mut l, &mut r);
        }
        assert!(
            eng.voices.iter().all(|v| !v.active),
            "Stuck voices remained active after release"
        );
    }

    #[test]
    fn eq_actions_and_param_edits_refresh_curves_preserving_globals() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.eq.reset_bands();
        // Configure global EQ settings that must be preserved by reset_bands
        eng.set_param(409, 1.0); // M/S mode on
        eng.set_param(405, 0.55); // Soft saturation
        eng.set_param(413, 85.0); // Edge HP freq
                                  // Boost Band 0 at 250 Hz without calling process_block
        eng.set_param(500, 1.0); // Band 0 enabled
        eng.set_param(501, 0.0); // Peak
        eng.set_param(502, 250.0);
        eng.set_param(503, 6.0);
        eng.set_param(508, -4.0);

        let bin_250 = (crate::math::freq_to_norm(250.0) * (SPEC_BINS - 1) as f32).round() as usize;
        assert!(
            eng.eq.static_curve_db[bin_250] > 4.0,
            "set_param should refresh static_curve_db immediately, got {} dB",
            eng.eq.static_curve_db[bin_250]
        );

        let mut band_curve = vec![0.0_f32; SPEC_BINS];
        eng.eq.write_band_curve(0, &mut band_curve);
        assert!(band_curve[bin_250] > 4.0);

        eng.eq.invert_all_gains();
        assert!(
            eng.eq.static_curve_db[bin_250] < -4.0,
            "invert_all_gains should refresh static_curve_db immediately, got {} dB",
            eng.eq.static_curve_db[bin_250]
        );

        eng.eq.swap_all_gains();
        assert!((eng.eq.params.bands[0].gain_db - (-4.0)).abs() < 1e-4);
        assert!(eng.eq.static_curve_db[bin_250] < -2.5);

        eng.eq.reset_bands();
        assert!((eng.eq.params.bands[0].gain_db).abs() < 1e-4);
        assert!(eng.eq.params.ms_mode, "reset_bands wiped ms_mode");
        assert!(
            (eng.eq.params.soft_saturation - 0.55).abs() < 1e-4,
            "reset_bands wiped soft_saturation"
        );
        assert!(
            (eng.eq.params.hp_freq_hz - 85.0).abs() < 1e-4,
            "reset_bands wiped hp_freq_hz"
        );
    }

    fn render_peak(eng: &mut BassSynthEngine, blocks: usize) -> f32 {
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        let mut peak = 0.0_f32;
        for _ in 0..blocks {
            eng.process_block(&mut l, &mut r);
            for (&a, &b) in l.iter().zip(r.iter()) {
                assert!(a.is_finite() && b.is_finite());
                peak = peak.max(a.abs()).max(b.abs());
            }
        }
        peak
    }

    #[test]
    fn matrix_slot_params_roundtrip_and_reject_bad_dest() {
        let mut eng = BassSynthEngine::new(48_000.0);
        let base = 800 + 31 * 8;
        eng.set_param(base, 9.0);
        eng.set_param(base + 1, 138.0);
        eng.set_param(base + 2, -0.4);
        eng.set_param(base + 3, 1.0);
        eng.set_param(base + 4, 1.0);
        assert_eq!(eng.get_param(base), 9.0);
        assert_eq!(eng.get_param(base + 1), 138.0);
        assert_eq!(eng.get_param(base + 2), -0.4);
        assert_eq!(eng.get_param(base + 3), 1.0);
        assert_eq!(eng.get_param(base + 4), 1.0);
        eng.set_param(base + 1, 101.0); // osc mode is not a continuous destination
        assert_eq!(eng.get_param(base + 1), 0.0);
    }

    #[test]
    fn macro_mapped_to_osc_level_changes_loudness() {
        let run = |macro_val: f32, bypass: bool| {
            let mut eng = BassSynthEngine::new(48_000.0);
            for id in patch::patch_param_ids().filter(|id| (800..=1055).contains(id)) {
                eng.set_param(id, 0.0);
            }
            eng.set_param(160, 0.0);
            eng.set_param(120, 0.0);
            eng.set_param(140, 0.0);
            eng.set_param(118, 0.0);
            eng.set_param(800, 8.0);
            eng.set_param(801, 118.0);
            eng.set_param(802, 1.0);
            eng.set_param(804, if bypass { 1.0 } else { 0.0 });
            eng.set_param(10, macro_val);
            eng.note_on(33, 0.9);
            render_peak(&mut eng, 40)
        };
        assert!(run(0.0, false) < 0.01);
        assert!(run(1.0, false) > 0.05);
        assert!(run(1.0, true) < 0.01);
    }

    #[test]
    fn every_mod_dest_renders_finite() {
        let dests: Vec<u32> = (0..1500).filter(|&id| modulation::is_mod_dest(id)).collect();
        assert!(dests.len() > 60);
        for chunk in dests.chunks(NUM_MOD_SLOTS) {
            let mut eng = BassSynthEngine::new(48_000.0);
            for (i, &d) in chunk.iter().enumerate() {
                let base = modulation::mod_slot_param_id(i, 0);
                eng.set_param(base, 4.0 + (i % 4) as f32);
                eng.set_param(base + 1, d as f32);
                eng.set_param(base + 2, if i % 2 == 0 { 1.0 } else { -1.0 });
                eng.set_param(base + 3, 1.0);
                assert_eq!(eng.get_param(base + 1), d as f32);
            }
            eng.note_on(33, 1.0);
            assert!(render_peak(&mut eng, 30) <= 1.05);
        }
    }

    /// Render `blocks` and return (peak left, peak right, zero crossings of the left channel).
    fn render_stats(eng: &mut BassSynthEngine, blocks: usize) -> (f32, f32, usize) {
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        let (mut pl, mut pr, mut zc, mut prev) = (0.0_f32, 0.0_f32, 0usize, 0.0_f32);
        for _ in 0..blocks {
            eng.process_block(&mut l, &mut r);
            for (&a, &b) in l.iter().zip(r.iter()) {
                assert!(a.is_finite() && b.is_finite());
                pl = pl.max(a.abs());
                pr = pr.max(b.abs());
                if a != 0.0 && prev.signum() != a.signum() {
                    zc += 1;
                }
                prev = a;
            }
        }
        (pl, pr, zc)
    }

    /// Macro 1 fully up drives one row onto `dest`; `setup` sets the rest of the patch.
    fn mod_rig(setup: &[(u32, f32)], dest: u32, amount: f32) -> BassSynthEngine {
        let mut eng = BassSynthEngine::new(48_000.0);
        for &(id, v) in setup {
            eng.set_param(id, v);
        }
        eng.set_param(10, 1.0);
        eng.set_param(800, 8.0);
        eng.set_param(801, dest as f32);
        eng.set_param(802, amount);
        eng.note_on(45, 1.0);
        eng
    }

    #[test]
    fn new_destinations_move_octave_filter_level_and_noise_pan() {
        // 103 OSC A octave: 0.1 of the row is ~9.6 st up, so the waveform crosses zero more often
        let oct = |amount: f32| render_stats(&mut mod_rig(&[(118, 1.0)], 103, amount), 8).2;
        let (flat, up) = (oct(0.0), oct(0.1));
        assert!(up > flat * 3 / 2, "octave up raises the crossing rate: {flat} -> {up}");

        // 2330 Filter 1 level: a positive dB offset is louder, a negative one quieter
        let lvl = |amount: f32| render_stats(&mut mod_rig(&[(118, 0.3)], 2330, amount), 8).0;
        let (base, louder, quieter) = (lvl(0.0), lvl(0.1), lvl(-0.1));
        assert!(
            louder > base * 1.15 && quieter < base * 0.87,
            "{quieter} {base} {louder}"
        );

        // 177 NOISE pan: OSC A off, only the noise sounds and the row pushes it hard right
        let (pl, pr, _) = render_stats(
            &mut mod_rig(&[(100, 0.0), (170, 1.0), (172, 1.0), (174, 0.0), (175, 3.0)], 177, 1.0),
            8,
        );
        assert!(pr > pl * 20.0, "noise pans right: {pl} {pr}");
    }

    #[test]
    fn db_gain_is_twenty_log10_per_db() {
        assert_eq!(db_gain(0.0), 1.0);
        assert!((db_gain(20.0) - 10.0).abs() < 1e-4, "20 dB is x10: {}", db_gain(20.0));
        assert!(
            (db_gain(-6.0) - 0.501_187).abs() < 1e-4,
            "-6 dB is about half: {}",
            db_gain(-6.0)
        );
        assert_eq!(db_gain(1_000.0), db_gain(48.0), "stacks clamp at the knob span");
    }

    /// Render `blocks` and return the left channel.
    fn render_buf(eng: &mut BassSynthEngine, blocks: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(blocks * 256);
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        for _ in 0..blocks {
            eng.process_block(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        out
    }

    /// Distinct attacks in a buffer: loud after a quiet stretch.
    fn count_bursts(buf: &[f32]) -> usize {
        let (mut n, mut armed, mut quiet) = (0, true, 0);
        for &x in buf {
            if armed && x.abs() > 1e-3 {
                n += 1;
                armed = false;
                quiet = 0;
            } else if !armed {
                if x.abs() < 1e-4 {
                    quiet += 1;
                    if quiet > 256 {
                        armed = true;
                    }
                } else {
                    quiet = 0;
                }
            }
        }
        n
    }

    /// Mean absolute difference well above what two renders of the same texture show.
    fn texture_changed(a: &[f32], b: &[f32]) -> bool {
        let n = a.len().min(b.len()) as f32;
        let diff = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / n;
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / n).sqrt();
        diff > 0.25 * (rms(a) + rms(b))
    }

    #[test]
    fn granular_grain_controls_are_destinations() {
        // One oscillator in granular mode, a macro row on its density or length. The granular engine
        // normalises by grain overlap, so the level stays put and the *texture* is what must change.
        let grain = |o: u32, field: u32, amount: f32| {
            let mut eng = BassSynthEngine::new(48_000.0);
            for k in 0..3 {
                eng.set_param(100 + k * 20, if k == o { 1.0 } else { 0.0 });
            }
            eng.set_param(100 + o * 20 + 1, 2.0); // Granular
            eng.set_param(100 + o * 20 + 18, 0.8);
            eng.set_param(100 + o * 20 + 19, 3.0); // Main FX, so no filter is in the way
            eng.set_param(10, 1.0);
            eng.set_param(800, 8.0);
            eng.set_param(801, (2500 + o * 20 + field) as f32);
            eng.set_param(802, amount);
            eng.note_on(45, 1.0);
            render_buf(&mut eng, 40)
        };
        for o in 0..3u32 {
            let (low, high) = (grain(o, 8, -1.0), grain(o, 8, 1.0));
            assert!(
                texture_changed(&low, &high),
                "osc {o} grain density changes the texture"
            );
            let (short, long) = (grain(o, 9, -1.0), grain(o, 9, 1.0));
            assert!(
                texture_changed(&short, &long),
                "osc {o} grain length changes the texture"
            );
        }
    }

    #[test]
    fn arp_gate_and_rate_are_destinations() {
        // `pluck`: short percussive envelope, one burst per arp step; otherwise a sustained envelope
        let arp_rig = |dest: u32, amount: f32, pluck: bool| {
            let mut eng = BassSynthEngine::new(48_000.0);
            for (id, v) in [
                (1500, 1.0), // arp on
                (1900, 0.0), // shape UP
                (1901, 0.0), // BPM rate
                (1902, 4.0), // 1/4-note steps
                (1504, 0.1), // gate knob
                (118, 1.0),
                (10, 1.0), // Macro 1 fully up
                (800, 8.0),
                (801, dest as f32),
                (802, amount),
            ] {
                eng.set_param(id, v);
            }
            let (decay, sustain) = if pluck { (15.0, 0.0) } else { (300.0, 1.0) };
            for (id, v) in [(200, 0.5), (202, decay), (203, sustain), (204, 10.0)] {
                eng.set_param(id, v);
            }
            eng.note_on(45, 1.0);
            eng
        };
        let bursts = |dest: u32, amount: f32| {
            let mut eng = arp_rig(dest, amount, true);
            count_bursts(&render_buf(&mut eng, 200))
        };
        let slow = bursts(1902, -1.0); // rate index 4 -> 0: four beats per step
        let fast = bursts(1902, 0.0);
        assert!(
            fast > slow * 3,
            "rate modulation changes the step timing: {slow} vs {fast}"
        );
        assert_eq!(
            bursts(1502, -1.0),
            slow,
            "1502 is the legacy alias for the same rate index"
        );

        let active = |amount: f32| {
            let mut eng = arp_rig(1504, amount, false);
            let buf = render_buf(&mut eng, 200);
            buf.iter().filter(|x| x.abs() > 1e-3).count() as f32 / buf.len() as f32
        };
        let (short, long) = (active(0.0), active(0.45)); // gate 0.1 vs 1.0
        assert!(
            long > short * 2.0,
            "gate modulation lengthens the notes: {short} vs {long}"
        );
    }

    #[test]
    fn patch_export_import_roundtrip() {
        let mut a = BassSynthEngine::new(48_000.0);
        a.apply_preset(15);
        a.set_param(10, 0.37);
        let text = a.export_patch();
        let mut b = BassSynthEngine::new(48_000.0);
        assert!(!b.import_patch("not a patch"));
        assert!(b.import_patch(&text));
        for id in patch::patch_param_ids() {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
        assert_eq!(text, b.export_patch());
    }

    fn clear_matrix(eng: &mut BassSynthEngine) {
        for id in 800..=1055 {
            eng.set_param(id, 0.0);
        }
    }

    #[test]
    fn new_sources_drive_destinations() {
        // ENV 4, LFO 10 and Macro 8 each mapped to OSC A level with OSC A silent at rest
        for (src, extra) in [(14.0, None), (20.0, None), (24.0, Some((17u32, 1.0f32)))] {
            let mut eng = BassSynthEngine::new(48_000.0);
            clear_matrix(&mut eng);
            for id in [160, 120, 140, 170] {
                eng.set_param(id, 0.0);
            }
            eng.set_param(118, 0.0);
            eng.note_on(33, 0.9);
            assert!(render_peak(&mut eng, 20) < 0.01);
            eng.set_param(800, src);
            eng.set_param(801, 118.0);
            eng.set_param(802, 1.0);
            if let Some((id, v)) = extra {
                eng.set_param(id, v);
            }
            eng.note_on(33, 0.9);
            assert!(render_peak(&mut eng, 60) > 0.03, "source {src} did nothing");
        }
    }

    #[test]
    fn aux_source_scales_modulation() {
        let run = |aux_macro: f32| {
            let mut eng = BassSynthEngine::new(48_000.0);
            clear_matrix(&mut eng);
            for id in [160, 120, 140, 170] {
                eng.set_param(id, 0.0);
            }
            eng.set_param(118, 0.0);
            eng.set_param(10, 1.0);
            eng.set_param(11, aux_macro);
            eng.set_param(800, 8.0);
            eng.set_param(801, 118.0);
            eng.set_param(802, 1.0);
            eng.set_param(805, 9.0);
            eng.note_on(33, 0.9);
            render_peak(&mut eng, 40)
        };
        assert!(run(0.0) < 0.01);
        assert!(run(1.0) > 0.05);
    }

    #[test]
    fn custom_lfo_shape_follows_points() {
        let mut pts = [0.0; LFO_CUSTOM_POINTS];
        pts[4] = 1.0;
        assert_eq!(modulation::eval_custom_shape(&pts, 4.0 / 16.0), 1.0);
        assert!((modulation::eval_custom_shape(&pts, 4.5 / 16.0) - 0.5).abs() < 1e-4);
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(1200 + 9 * 16 + 3, 0.25);
        assert_eq!(eng.get_param(1200 + 9 * 16 + 3), 0.25);
        eng.set_param(modulation::lfo_param_id(9, 0), 5.0);
        assert_eq!(eng.lfo_params[9].mode, LfoMode::Custom);
    }

    #[test]
    fn every_fx_module_and_split_mode_is_finite_and_audible() {
        for module in 0..FX_MODULES {
            for split in 0..=4 {
                let mut eng = BassSynthEngine::new(48_000.0);
                eng.set_param(102, 3.0);
                eng.set_param(107, 4.0);
                const ON: [u32; FX_MODULES] = [
                    270, 275, 280, 283, 1440, 1445, 1450, 1455, 1460, 1470, 1480, 2053, 2054, 2176,
                ];
                for id in ON {
                    eng.set_param(id, 0.0);
                }
                eng.set_param(ON[module], 1.0);
                eng.set_param(
                    if module < 11 {
                        1420 + module as u32
                    } else {
                        2055 + module as u32 - 11
                    },
                    split as f32,
                );
                eng.set_param(1400, module as f32);
                eng.note_on(40, 1.0);
                let peak = render_peak(&mut eng, 60);
                assert!(peak > 0.02 && peak <= 1.05, "module {module} split {split} peak {peak}");
            }
        }
    }

    #[test]
    fn frequency_shifter_moves_a_sine_up() {
        let sr = 48_000.0;
        let mut rack = FxRack::new(sr);
        let mut p = FxParams::default();
        p.dist_enabled = false;
        p.hyper_enabled = false;
        p.ott_enabled = false;
        p.mono_below_hz = 20.0;
        p.ext[fx::X_SHF] = 1.0;
        p.ext[fx::X_SHF + 1] = 200.0;
        p.ext[fx::X_SHF + 3] = 1.0;
        let mut crossings = 0;
        let mut prev = 0.0;
        let n = 48_000;
        for i in 0..n + 4800 {
            let x = (TAU * 1000.0 * i as f32 / sr).sin() * 0.5;
            let (l, _) = rack.process_sample(x, x, &p, 0.0);
            if i >= 4800 {
                if prev <= 0.0 && l > 0.0 {
                    crossings += 1;
                }
                prev = l;
            }
        }
        assert!((1190..=1210).contains(&crossings), "measured {crossings} Hz");
    }

    #[test]
    fn arp_and_clip_produce_sound_through_engine() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(1500, 1.0);
        eng.note_on(36, 1.0);
        eng.note_on(43, 1.0);
        assert!(render_peak(&mut eng, 80) > 0.05);
        eng.note_off(36);
        eng.note_off(43);
        eng.set_param(1500, 0.0);

        let mut eng = BassSynthEngine::new(48_000.0);
        for slot in 0..60u32 {
            eng.set_param(1940 + slot, 0.0);
        }
        eng.set_param(1930, 3.0);
        eng.set_param(8, 1.0);
        assert!(render_peak(&mut eng, 200) < 0.01, "empty clip must be silent");
        let note = crate::clip::ClipNote::new(0, 2, 40, 1.0);
        eng.set_param(1940, note.pack());
        assert_eq!(eng.get_param(1940), note.pack());
        assert!(render_peak(&mut eng, 200) > 0.05);
        assert!(eng.current_step < 3);
        eng.set_param(1929, 0.0);
        render_peak(&mut eng, 400);
        assert!(render_peak(&mut eng, 200) < 0.01, "disabled clip must be silent");
    }

    #[test]
    fn default_clip_is_the_first_factory_bassline() {
        let mut eng = BassSynthEngine::new(48_000.0);
        let first = crate::clip::ClipNote::unpack(eng.get_param(1940));
        assert_eq!((first.start, first.pitch), (0, 29));
        assert_eq!(eng.get_param(1930), 16.0);
        eng.set_param(8, 1.0);
        assert!(render_peak(&mut eng, 100) > 0.05);
        assert_eq!(eng.get_param(8), 1.0);
        eng.set_param(1933, crate::clip::MODE_ONE_SHOT as f32);
        eng.set_param(1, 240.0);
        render_peak(&mut eng, 1000);
        assert_eq!(eng.get_param(8), 0.0, "a one-shot clip stops the transport");
    }

    #[test]
    fn keys_transpose_the_clip_when_kb_span_is_on() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(1931, 1.0);
        eng.note_on(55, 1.0);
        render_peak(&mut eng, 4);
        let mut t = vec![0.0; TELEMETRY_LEN];
        eng.write_telemetry(&mut t);
        assert_eq!(t[831], 36.0, "F1 clip note played from G3 is a fifth up");
        eng.note_off(55);
        render_peak(&mut eng, 4);
        eng.write_telemetry(&mut t);
        assert_eq!((t[830], t[831]), (-1.0, -1.0));
    }

    #[test]
    fn clip_feeds_the_arp_and_new_arp_params_roundtrip() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(1500, 1.0);
        eng.set_param(8, 1.0);
        assert!(render_peak(&mut eng, 100) > 0.05);
        for (id, v) in [
            (1900, 9.0),
            (1906, -7.0),
            (1907, 3.0),
            (1908, 12.0),
            (1912, 0.35),
            (1911, 4.0),
            (1903, 12.5),
            (1504, 1.5),
            (1923, 2.0),
            (1924, 7.0),
        ] {
            eng.set_param(id, v);
            assert_eq!(eng.get_param(id), v, "param {id}");
        }
        let text = eng.export_patch();
        let mut other = BassSynthEngine::new(48_000.0);
        assert!(other.import_patch(&text));
        for id in (1900..=1924).chain(1929..=1999) {
            assert_eq!(other.get_param(id), eng.get_param(id), "param {id}");
        }
    }

    #[test]
    fn patches_without_sequencer_lines_get_their_arp_and_clip_back() {
        let mut eng = BassSynthEngine::new(48_000.0);
        eng.set_param(1912, 0.2);
        eng.set_param(1940, 0.0);
        let old = "BSP8\n9=4\n1500=0\n1501=1\n1502=5\n1503=3\n1504=0.4\n1600=33\n1601=0.8\n1602=33\n1603=0\n1604=-1\n1664=4\n";
        assert!(eng.import_patch(old));
        assert_eq!(eng.get_param(1900), crate::arp::SHAPE_DOWN as f32);
        assert_eq!(
            (eng.get_param(1902), eng.get_param(1906), eng.get_param(1907)),
            (5.0, 12.0, 2.0)
        );
        assert_eq!(eng.get_param(1912), 1.0);
        let n = crate::clip::ClipNote::unpack(eng.get_param(1940));
        assert_eq!((n.start, n.len, n.pitch), (0, 4, 33));
        assert_eq!(eng.get_param(1942), 0.0);
        assert_eq!(eng.get_param(1930), 4.0);
        let factory = "BSP8\n9=1\n";
        assert!(eng.import_patch(factory));
        assert_eq!(crate::clip::ClipNote::unpack(eng.get_param(1940)).pitch, 26);
        assert_eq!(eng.get_param(1930), 16.0);
    }

    #[test]
    fn multisample_mode_renders() {
        for note in [28, 40, 52, 64] {
            let mut eng = BassSynthEngine::new(48_000.0);
            eng.set_param(101, 4.0);
            assert_eq!(eng.get_param(101), 4.0);
            eng.note_on(note, 1.0);
            assert!(render_peak(&mut eng, 40) > 0.05);
        }
    }

    #[test]
    fn patch_text_fits_host_buffer() {
        let eng = BassSynthEngine::new(48_000.0);
        assert!(eng.export_patch().len() < 32_768);
    }

    #[test]
    fn every_filter_type_is_bounded_and_passes_signal() {
        for kind in 0..20u8 {
            for (cut, res) in [(40.0, 0.98), (800.0, 0.5), (16_000.0, 0.98)] {
                let mut filt = StereoSynthFilter::new();
                let params = SynthFilterParams {
                    enabled: true,
                    kind: SynthFilterType::from_u8(kind),
                    cutoff_hz: cut,
                    resonance: res,
                    drive: 0.6,
                    fat: 0.5,
                    mix: 1.0,
                    keytrack: 0.0,
                };
                assert_eq!(params.kind as u8, kind);
                let mut peak = 0.0_f32;
                for i in 0..12_000 {
                    let ph = 110.0 * (i as f32) / 48_000.0;
                    let x = (ph.fract() * 2.0 - 1.0) * 0.8;
                    let (yl, yr) = filt.process_sample(x, x, &params, 0.0, 0.0, 45.0, 48_000.0);
                    assert!(yl.is_finite() && yr.is_finite(), "filter {kind} non-finite");
                    peak = peak.max(yl.abs()).max(yr.abs());
                }
                assert!(peak <= 4.0, "filter {kind} cut {cut} peak {peak}");
                if cut == 800.0 {
                    assert!(peak > 0.02, "filter {kind} silent: {peak}");
                }
            }
        }
    }

    #[test]
    fn envelope_stages_delay_curve_and_loop() {
        let sr = 48_000.0;
        let run = |p: &EnvParams, on_ms: f32, total_ms: f32| -> Vec<f32> {
            let mut e = modulation::EnvState::default();
            e.note_on(true);
            let off = (on_ms * 48.0) as usize;
            (0..(total_ms * 48.0) as usize)
                .map(|i| {
                    if i == off {
                        e.note_off();
                    }
                    e.process(p, sr, false)
                })
                .collect()
        };
        let at = |v: &Vec<f32>, ms: f32| v[(ms * 48.0) as usize];
        let base = EnvParams {
            attack_ms: 10.0,
            hold_ms: 20.0,
            decay_ms: 100.0,
            sustain: 0.4,
            release_ms: 50.0,
            ..Default::default()
        };
        let v = run(&base, 400.0, 700.0);
        assert!(
            (at(&v, 5.0) - 0.5).abs() < 0.03,
            "linear attack midpoint {}",
            at(&v, 5.0)
        );
        assert!(at(&v, 20.0) > 0.999, "hold");
        assert!((at(&v, 350.0) - 0.4).abs() < 1e-3, "sustain");
        assert!(at(&v, 420.0) < 0.2 && at(&v, 420.0) > 0.0, "release in progress");
        assert_eq!(at(&v, 690.0), 0.0, "idle after release");

        let delayed = EnvParams {
            delay_ms: 100.0,
            ..base
        };
        let v = run(&delayed, 400.0, 700.0);
        assert_eq!(at(&v, 90.0), 0.0);
        assert!((at(&v, 105.0) - 0.5).abs() < 0.03);

        let snappy = run(&EnvParams { curve: -1.0, ..base }, 1500.0, 1600.0);
        let bulgy = run(&EnvParams { curve: 1.0, ..base }, 1500.0, 1600.0);
        let lin = run(&base, 400.0, 700.0);
        assert!(
            at(&snappy, 60.0) < at(&lin, 60.0) && at(&lin, 60.0) < at(&bulgy, 60.0),
            "decay curve ordering"
        );
        assert!(
            (at(&snappy, 1400.0) - 0.4).abs() < 1e-3 && (at(&bulgy, 1400.0) - 0.4).abs() < 1e-3,
            "curve keeps sustain"
        );

        let looped = run(
            &EnvParams {
                looping: true,
                sustain: 0.0,
                hold_ms: 0.0,
                ..base
            },
            2000.0,
            1500.0,
        );
        let peaks = looped.windows(2).filter(|w| w[0] < 0.999 && w[1] >= 0.999).count();
        assert!(peaks >= 3, "looping env retriggers, got {peaks}");

        let mut eng = BassSynthEngine::new(sr);
        for (id, val) in [
            (215, 250.0),
            (216, -0.5),
            (217, 1.0),
            (295, 30.0),
            (296, 0.25),
            (297, 1.0),
        ] {
            eng.set_param(id, val);
            assert_eq!(eng.get_param(id), val, "env param {id}");
        }
    }

    #[test]
    fn lfo_modes_shapes_and_extras_behave() {
        let mut rng = math::Rng::new(7);
        let dt = 1.0 / 3000.0;
        let run = |p: &LfoParams, rng: &mut math::Rng, secs: f32| -> Vec<f32> {
            let mut st = modulation::LfoState::default();
            st.note_on(p);
            (0..(secs / dt) as usize)
                .map(|_| st.tick(p, 120.0, dt, 1.0, rng))
                .collect()
        };
        let free = LfoParams {
            bpm_sync: false,
            rate_hz: 2.0,
            smooth: 0.0,
            ..Default::default()
        };
        for mode in 0..6u8 {
            let p = LfoParams {
                mode: LfoMode::from_u8(mode),
                ..free
            };
            let v = run(&p, &mut rng, 4.0);
            let (lo, hi) = v.iter().fold((1.0_f32, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
            assert!(
                v.iter().all(|x| x.is_finite() && (-0.001..=1.001).contains(x)),
                "mode {mode} range {lo}..{hi}"
            );
            assert!(hi - lo > 0.3, "mode {mode} barely moves: {lo}..{hi}");
        }
        for shape in 0..14u8 {
            for i in 0..=64 {
                let y = modulation::eval_lfo_shape(shape, i as f32 / 64.0);
                assert!((0.0..=1.0).contains(&y), "shape {shape} out of range: {y}");
            }
        }
        let tri = run(&free, &mut rng, 1.0);
        assert!(
            (tri[750] - 1.0).abs() < 0.01 && tri[1499] < 0.01,
            "2 Hz triangle peaks at 0.25 s"
        );

        let synced = run(
            &LfoParams {
                bpm_sync: true,
                sync_div: 4,
                smooth: 0.0,
                ..Default::default()
            },
            &mut rng,
            1.0,
        );
        assert!((synced[750] - 1.0).abs() < 0.01, "1/4 at 120 bpm is 2 Hz");

        let env_mode = run(
            &LfoParams {
                trig: LfoTrig::Envelope,
                shape: 3,
                ..free
            },
            &mut rng,
            2.0,
        );
        assert!((env_mode[5990] - 1.0).abs() < 1e-3, "envelope trig holds the end value");

        let late = run(
            &LfoParams {
                delay_ms: 500.0,
                rise_ms: 500.0,
                shape: 7,
                ..free
            },
            &mut rng,
            1.5,
        );
        assert_eq!(late[1400], 1.0, "delay holds the left-most graph value");
        assert!(late[2100] > 0.4 && late[4400] < 0.05, "rise blends the shape in");

        let half = run(&LfoParams { depth: 0.5, ..free }, &mut rng, 1.0);
        assert!((half[750] - 0.5).abs() < 0.01, "depth scales output");
        let inv = run(&LfoParams { invert: true, ..free }, &mut rng, 1.0);
        assert!(inv[750] < 0.01, "invert flips");
        let stepped = run(&LfoParams { steps: 4, ..free }, &mut rng, 1.0);
        assert!(
            stepped.iter().all(|x| ((x * 3.0).round() - x * 3.0).abs() < 1e-4),
            "steps quantise"
        );
        let skewed = run(&LfoParams { skew: 0.2, ..free }, &mut rng, 1.0);
        assert!((skewed[300] - 1.0).abs() < 0.02, "skew moves the peak earlier");
        let smooth = run(
            &LfoParams {
                shape: 7,
                smooth: 0.8,
                ..free
            },
            &mut rng,
            1.0,
        );
        let max_jump = smooth.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0_f32, f32::max);
        assert!(max_jump < 0.05, "smooth removes square edges: {max_jump}");

        let mut eng = BassSynthEngine::new(48_000.0);
        for (id, val) in [
            (1360, 0.4),
            (1361, 0.7),
            (1362, 8.0),
            (1363, 1.0),
            (1396, 0.25),
            (231, 13.0),
        ] {
            eng.set_param(id, val);
            assert_eq!(eng.get_param(id), val, "lfo param {id}");
        }
    }

    fn reference_init() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in [
            (120, 0.0),
            (140, 0.0),
            (160, 0.0),
            (170, 0.0),
            (107, 1.0),
            (112, 0.0),
            (180, 0.0),
            (270, 0.0),
            (274, 0.0),
            (280, 0.0),
            (283, 0.0),
            (400, 0.0),
        ] {
            e.set_param(id, v);
        }
        for s in 0..NUM_MOD_SLOTS as u32 {
            e.set_param(800 + s * 8, 0.0);
        }
        e
    }

    fn run_rms(e: &mut BassSynthEngine, secs: f32) -> f32 {
        let mut l = vec![0.0_f32; 96];
        let mut r = vec![0.0_f32; 96];
        let mut acc = 0.0_f64;
        let blocks = (secs * 500.0) as usize;
        for _ in 0..blocks {
            e.process_block(&mut l, &mut r);
            acc += l.iter().map(|&x| (x * x) as f64).sum::<f64>();
        }
        (acc / (blocks * 96) as f64).sqrt() as f32
    }

    #[test]
    fn free_lfo_keeps_running_between_notes() {
        let mut e = reference_init();
        e.set_param(2, 1.0);
        for (id, v) in [
            (231, 9.0),
            (232, 0.0),
            (234, 0.0),
            (233, 1.0),
            (236, 0.0),
            (204, 5.0),
            (118, 0.0),
        ] {
            e.set_param(id, v);
        }
        e.set_param(800, 4.0);
        e.set_param(801, 118.0);
        e.set_param(802, 1.0);
        e.set_param(803, 0.0);
        e.note_on(45, 1.0);
        let early = run_rms(&mut e, 0.1);
        e.note_off(45);
        run_rms(&mut e, 0.5);
        e.note_on(45, 1.0);
        let late = run_rms(&mut e, 0.1);
        assert!(
            late > early * 5.0,
            "saw-up LFO at 0.6 s should be ~12x its level at 0.05 s: early {early} late {late}"
        );
    }

    #[test]
    fn mono_retriggers_unless_legato_and_poly_glides() {
        let pluck = |legato: f32| {
            let mut e = reference_init();
            e.set_param(2, 1.0);
            e.set_param(18, legato);
            e.set_param(203, 0.0);
            e.set_param(202, 100.0);
            e.note_on(45, 1.0);
            run_rms(&mut e, 0.8);
            e.note_on(52, 1.0);
            run_rms(&mut e, 0.05)
        };
        assert!(
            pluck(0.0) > 0.01,
            "the reference synth default: an overlapping mono note retriggers the envelopes"
        );
        assert!(pluck(1.0) < 1e-3, "LEGATO on: overlapping notes do not retrigger");
        assert_eq!(
            BassSynthEngine::new(48_000.0).get_param(19),
            reference_init().get_param(19),
            "PORTA ALWAYS boots as Init has it"
        );

        let zero_crossings = |always: f32| {
            let mut e = reference_init();
            e.set_param(2, 0.0);
            e.set_param(3, 300.0);
            e.set_param(19, always);
            e.note_on(45, 1.0);
            run_rms(&mut e, 0.2);
            e.note_off(45);
            run_rms(&mut e, 1.5);
            e.note_on(69, 1.0);
            let mut l = vec![0.0_f32; 2400];
            let mut r = vec![0.0_f32; 2400];
            e.process_block(&mut l, &mut r);
            l.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
        };
        let (direct, glided) = (zero_crossings(0.0), zero_crossings(1.0));
        assert!(
            (20..=24).contains(&direct),
            "no glide: 440 Hz for 50 ms = 22 cycles, got {direct}"
        );
        assert!(
            glided < direct - 6,
            "PORTA ALWAYS glides in poly too: {glided} vs {direct}"
        );
    }

    #[test]
    fn full_amount_modulates_the_whole_knob_range() {
        let mut e = reference_init();
        e.set_param(106, 0.5);
        for (id, v) in [(180, 1.0), (181, 3.0), (182, 20.0), (183, 0.0), (187, 0.0), (10, 1.0)] {
            e.set_param(id, v);
        }
        e.set_param(800, 8.0);
        e.set_param(801, 182.0);
        e.set_param(802, 1.0);
        e.set_param(803, 0.0);
        e.note_on(93, 1.0);
        let modded = run_rms(&mut e, 0.4);
        let mut open = reference_init();
        open.set_param(106, 0.5);
        for (id, v) in [(180, 1.0), (181, 3.0), (182, 20000.0), (183, 0.0), (187, 0.0)] {
            open.set_param(id, v);
        }
        open.note_on(93, 1.0);
        let wide = run_rms(&mut open, 0.4);
        assert!(
            modded > wide * 0.9,
            "cutoff 20 Hz + 100% macro should open like 20 kHz: {modded} vs {wide}"
        );
    }
}

#[cfg(test)]
mod reference_fn_tests {
    use super::*;

    fn init() -> BassSynthEngine {
        let mut e = BassSynthEngine::new(48_000.0);
        for (id, v) in [
            (120, 0.0),
            (140, 0.0),
            (160, 0.0),
            (170, 0.0),
            (107, 1.0),
            (110, 0.0),
            (111, 0.0),
            (112, 0.0),
            (180, 0.0),
            (270, 0.0),
            (274, 0.0),
            (280, 0.0),
            (283, 0.0),
            (400, 0.0),
            (203, 1.0),
            (2, 1.0),
            (18, 0.0),
            (0, 0.25),
        ] {
            e.set_param(id, v);
        }
        for id in 800..=1055 {
            e.set_param(id, 0.0);
        }
        e
    }

    fn render(e: &mut BassSynthEngine, samples: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(samples);
        let mut l = [0.0_f32; 96];
        let mut r = [0.0_f32; 96];
        while out.len() < samples {
            let n = (samples - out.len()).min(96);
            e.process_block(&mut l[..n], &mut r[..n]);
            out.extend_from_slice(&l[..n]);
        }
        out
    }

    fn rms(buf: &[f32]) -> f32 {
        (buf.iter().map(|&x| (x * x) as f64).sum::<f64>() / buf.len() as f64).sqrt() as f32
    }

    fn power(buf: &[f32], freq_hz: f32) -> f32 {
        let omega = TAU * freq_hz / 48_000.0;
        let coeff = 2.0 * omega.cos();
        let (mut q1, mut q2) = (0.0_f64, 0.0_f64);
        for &x in buf {
            let q0 = coeff as f64 * q1 - q2 + x as f64;
            q2 = q1;
            q1 = q0;
        }
        (q1 * q1 + q2 * q2 - q1 * q2 * coeff as f64).max(0.0) as f32
    }

    fn st(ratio_from: f32, st: f32) -> f32 {
        ratio_from * 2.0_f32.powf(st / 12.0)
    }

    /// One second of a held A3 (220 Hz) after the attack has settled.
    fn steady(setup: &[(u32, f32)]) -> Vec<f32> {
        let mut e = init();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.note_on(57, 1.0);
        render(&mut e, 9600);
        render(&mut e, 48_000)
    }

    /// One second of OSC output at 220 Hz, straight from the oscillator.
    fn osc_steady(unison: usize, detune: f32, blend: f32) -> Vec<f32> {
        let wt = WavetableLibrary::new();
        let samples = SampleLibrary::new();
        let mut rng = Rng::new(1);
        let p = OscParams {
            unison,
            detune,
            blend,
            spread: 0.0,
            phase_rand: 0.0,
            level: 1.0,
            ..Default::default()
        };
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        (0..48_000)
            .map(|_| {
                osc.process_sample(
                    &p, 220.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, &wt, &samples, 48_000.0, &mut rng,
                )
                .0
            })
            .collect()
    }

    #[test]
    fn reference_unison_stacks_up_to_16_voices() {
        let mut e = init();
        e.set_param(107, 16.0);
        assert_eq!(e.get_param(107), 16.0);
        e.set_param(107, 40.0);
        assert_eq!(e.get_param(107), 16.0);
        e.note_on(45, 1.0);
        let buf = render(&mut e, 9600);
        assert!(buf.iter().all(|x| x.is_finite()) && rms(&buf) > 0.01);
    }

    #[test]
    fn reference_blend_is_a_dry_wet_mix_that_is_even_at_75_percent() {
        let three = |blend: f32| osc_steady(3, 1.0, blend);
        let (lo, mid) = (st(220.0, -2.0), 220.0);
        let even = three(0.75);
        let ratio = power(&even, lo) / power(&even, mid);
        assert!(
            (0.9..1.1).contains(&ratio),
            "75% is an even blend, side/center power {ratio}"
        );
        let dry = three(0.0);
        assert!(power(&dry, lo) < 1e-3 * power(&dry, mid), "0% is the center voice only");
        let wet = three(1.0);
        assert!(
            power(&wet, mid) < 1e-3 * power(&wet, lo),
            "100% is the unison voices only"
        );

        let four = osc_steady(4, 1.0, 0.0);
        assert!(
            power(&four, st(220.0, 2.0 / 3.0)) > 100.0 * power(&four, st(220.0, 2.0)),
            "an even voice count has two center voices"
        );

        let two_dry = rms(&osc_steady(2, 0.3, 0.0));
        let two_even = rms(&osc_steady(2, 0.3, 0.75));
        assert!(
            (two_dry / two_even - 1.0).abs() < 0.02,
            "blend needs more than two voices: {two_dry} vs {two_even}"
        );
    }

    #[test]
    fn reference_unison_stack_transposes_voices() {
        let base = [(107, 3.0), (108, 0.0), (109, 0.0)];
        let with = |stack: f32, blend: f32| {
            let mut s = base.to_vec();
            s.push((1810, stack));
            s.push((109, blend));
            steady(&s)
        };
        let off = with(0.0, 0.0);
        let c12 = with(7.0, 0.0);
        assert!(
            power(&c12, 110.0) > 100.0 * power(&off, 110.0),
            "Center-12 drops the center voice an octave"
        );
        let c24 = with(8.0, 0.0);
        assert!(
            power(&c24, 55.0) > 100.0 * power(&off, 55.0),
            "Center-24 drops the center voice two octaves"
        );
        let fifth = st(220.0, 7.0);
        let s127 = with(4.0, 0.75);
        let off_even = with(0.0, 0.75);
        assert!(
            power(&s127, fifth) > 100.0 * power(&off_even, fifth),
            "12+7 puts a voice on the fifth"
        );
        let mut e = init();
        e.set_param(1811, 99.0);
        assert_eq!(e.get_param(1811), 8.0);
    }

    fn glide_semitones(setup: &[(u32, f32)], to: u8, ms: f32) -> f32 {
        let mut e = init();
        e.set_param(18, 1.0);
        e.set_param(3, 200.0);
        e.set_param(1803, 0.0);
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        render(&mut e, 14_400);
        e.note_on(to, 1.0);
        render(&mut e, (ms * 48.0) as usize);
        12.0 * (e.last_pitch_hz / 110.0).log2()
    }

    #[test]
    fn reference_porta_is_a_timed_glide_with_curve_and_scaled() {
        let half = glide_semitones(&[], 57, 100.0);
        assert!(
            (half - 6.0).abs() < 0.3,
            "linear glide is halfway at half the PORTA time: {half}"
        );
        let done = glide_semitones(&[], 57, 205.0);
        assert!(
            (done - 12.0).abs() < 0.01,
            "glide lands when the PORTA time is up: {done}"
        );
        let convex = glide_semitones(&[(1803, 1.0)], 57, 100.0);
        let concave = glide_semitones(&[(1803, -1.0)], 57, 100.0);
        assert!(
            convex > 8.0 && concave < 4.0,
            "convex leaves fast, concave leaves slow: {convex} / {concave}"
        );

        let two_oct = glide_semitones(&[(1804, 1.0)], 69, 200.0);
        assert!(
            (two_oct - 12.0).abs() < 0.5,
            "SCALED: two octaves take twice the PORTA time: {two_oct}"
        );
        let tritone = glide_semitones(&[(1804, 1.0)], 51, 105.0);
        assert!(
            (tritone - 6.0).abs() < 0.01,
            "SCALED: half an octave takes half the time: {tritone}"
        );
        let one_oct = glide_semitones(&[(1804, 1.0)], 57, 100.0);
        assert!(
            (one_oct - 6.0).abs() < 0.3,
            "SCALED: one octave uses the PORTA time: {one_oct}"
        );
    }

    #[test]
    fn reference_porta_without_always_needs_a_held_note_in_poly_too() {
        let second_voice_pitch = |release_first: bool| {
            let mut e = init();
            e.set_param(2, 0.0);
            e.set_param(3, 300.0);
            e.set_param(19, 0.0);
            e.note_on(45, 1.0);
            render(&mut e, 4800);
            if release_first {
                e.note_off(45);
            }
            e.note_on(57, 1.0);
            render(&mut e, 960);
            e.voices.iter().find(|v| v.note == 57).map(|v| v.current_midi).unwrap()
        };
        assert!(second_voice_pitch(false) < 56.0, "a held note lets the next one glide");
        assert_eq!(second_voice_pitch(true), 57.0, "no held note, no glide");
    }

    /// RMS of OSC A when `src` drives its level from zero.
    fn level_from(src: f32, setup: &[(u32, f32)]) -> f32 {
        let mut e = init();
        e.set_param(118, 0.0);
        e.set_param(800, src);
        e.set_param(801, 118.0);
        e.set_param(802, 1.0);
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        rms(&render(&mut e, 9600))
    }

    #[test]
    fn reference_mod_wheel_aftertouch_pitch_bend_and_fixed_are_sources() {
        assert!(level_from(25.0, &[(1800, 1.0)]) > 0.02, "mod wheel up");
        assert!(level_from(25.0, &[(1800, 0.0)]) < 1e-4, "mod wheel down");
        assert!(level_from(26.0, &[(1801, 1.0)]) > 0.02, "aftertouch pressed");
        assert!(level_from(26.0, &[(1801, 0.0)]) < 1e-4, "aftertouch released");
        let (up, half, down) = (
            level_from(27.0, &[(1512, 1.0)]),
            level_from(27.0, &[(1512, 0.5)]),
            level_from(27.0, &[(1512, -1.0)]),
        );
        assert!(
            up > 0.02 && down < 1e-4 && half > up * 0.3 && half < up * 0.7,
            "wheel position, not the 2 st bend: {down} / {half} / {up}"
        );
        let (up, half, rest, down) = (
            level_from(27.0, &[(4, 24.0)]),
            level_from(27.0, &[(4, 12.0)]),
            level_from(27.0, &[(4, 0.0)]),
            level_from(27.0, &[(4, -24.0)]),
        );
        assert!(
            up > 0.02 && down < 1e-4 && rest < 1e-4 && half > up * 0.3 && half < up * 0.7,
            "pitch bend {down} / {rest} / {half} / {up}"
        );
        assert!(level_from(34.0, &[]) > 0.02, "fixed source is always 1");
        let mut e = init();
        e.set_param(800, 35.0);
        assert_eq!(e.get_param(800), 35.0);
        e.set_param(800, modulation::NUM_MOD_SOURCES as f32);
        assert_eq!(e.get_param(800), 0.0);
    }

    fn rising_crossings(setup: &[(u32, f32)]) -> usize {
        let mut e = init();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e.note_on(33, 1.0);
        let x = render(&mut e, 24_000);
        x[4800..].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    #[test]
    fn coarse_pitch_shifts_by_semitones_and_is_a_mod_destination() {
        let base = rising_crossings(&[]) as f32;
        let up = rising_crossings(&[(3700, 12.0)]) as f32;
        let down = rising_crossings(&[(3700, -12.0)]) as f32;
        assert!((up / base - 2.0).abs() < 0.1, "coarse +12: {base} -> {up}");
        assert!((down / base - 0.5).abs() < 0.05, "coarse -12: {base} -> {down}");
        let modded = rising_crossings(&[(800, 34.0), (801, 3700.0), (802, 12.0 / 128.0)]) as f32;
        assert!((modded / base - 2.0).abs() < 0.1, "coarse mod +12: {base} -> {modded}");
        let mut e = init();
        e.set_param(3700, 99.0);
        assert_eq!(e.get_param(3700), 64.0);
        e.set_param(3702, -99.0);
        assert_eq!(e.get_param(3702), -64.0);
    }

    #[test]
    fn octave_and_semitone_are_stepped_mod_destinations() {
        let base = rising_crossings(&[]) as f32;
        let oct = rising_crossings(&[(800, 34.0), (801, 103.0), (802, 1.0 / 8.0)]) as f32;
        assert!((oct / base - 2.0).abs() < 0.1, "OCT mod +1 octave: {base} -> {oct}");
        let semi = rising_crossings(&[(800, 34.0), (801, 104.0), (802, 12.0 / 24.0)]) as f32;
        assert!((semi / base - 2.0).abs() < 0.1, "SEM mod +12: {base} -> {semi}");
        let stepped = rising_crossings(&[(800, 34.0), (801, 104.0), (802, 0.4 / 24.0)]) as f32;
        assert_eq!(stepped, base, "SEM moves in whole semitones");
        let capped = rising_crossings(&[(103, 4.0), (800, 34.0), (801, 103.0), (802, 1.0)]) as f32;
        assert_eq!(capped, rising_crossings(&[(103, 4.0)]) as f32, "OCT stays within +4");
    }

    fn per_note_levels(setup: &[(u32, f32)], notes: usize) -> Vec<f32> {
        let mut e = init();
        e.set_param(118, 0.0);
        e.set_param(204, 5.0);
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        (0..notes)
            .map(|_| {
                e.note_on(45, 1.0);
                let level = rms(&render(&mut e, 2400));
                e.note_off(45);
                render(&mut e, 4800);
                level
            })
            .collect()
    }

    #[test]
    fn reference_note_on_alt_and_rand_sources_change_per_note() {
        let to_level = |src: f32| [(800, src), (801, 118.0), (802, 1.0)];
        let alt1 = per_note_levels(&to_level(31.0), 4);
        let alt2 = per_note_levels(&to_level(32.0), 4);
        for i in 0..4 {
            let (a, b) = (alt1[i] > 0.02, alt2[i] > 0.02);
            assert!(
                a != b,
                "Alt 2 is the inverse of Alt 1 (note {i}: {} / {})",
                alt1[i],
                alt2[i]
            );
            if i > 0 {
                assert!(a != (alt1[i - 1] > 0.02), "Alt 1 flips at every note-on");
            }
        }
        for src in [28.0, 29.0, 30.0] {
            let levels = per_note_levels(&to_level(src), 8);
            let (lo, hi) = levels
                .iter()
                .fold((f32::MAX, 0.0_f32), |(a, b), &x| (a.min(x), b.max(x)));
            assert!(
                hi > 0.02 && hi - lo > 0.3 * hi,
                "source {src} gives a new value per note: {levels:?}"
            );
        }
        // +x and -x on one destination cancel when both slots read the same value
        let opposed = |src: f32| {
            [
                (800, src),
                (801, 118.0),
                (802, 1.0),
                (808, src),
                (809, 118.0),
                (810, -1.0),
            ]
        };
        let shared = per_note_levels(&opposed(28.0), 8);
        assert!(
            shared.iter().all(|&x| x < 1e-4),
            "Note-On Rand 1 is one value for every destination: {shared:?}"
        );
        let discrete = per_note_levels(&opposed(30.0), 8);
        assert!(
            discrete.iter().any(|&x| x > 0.01),
            "Note-On Rand (Discrete) differs per slot: {discrete:?}"
        );
    }

    #[test]
    fn reference_active_voices_source_scales_with_polyphony() {
        let mono = level_from(35.0, &[]);
        let poly_one = level_from(35.0, &[(2, 0.0)]);
        assert!(
            mono > 0.02 && poly_one > 0.0 && mono > 3.0 * poly_one,
            "1 of 4 voices: {poly_one} vs mono {mono}"
        );
    }

    #[test]
    fn reference_aux_invert_and_slot_output_scale_the_modulation() {
        let aux = |macro2: f32, inv: f32| level_from(8.0, &[(10, 1.0), (11, macro2), (805, 9.0), (807, inv)]);
        assert!(aux(1.0, 0.0) > 0.02 && aux(0.0, 0.0) < 1e-4, "aux multiplies");
        assert!(aux(1.0, 1.0) < 1e-4 && aux(0.0, 1.0) > 0.02, "INV flips the aux source");
        let e = init();
        assert_eq!(e.get_param(1820), 1.0, "OUTPUT defaults to full");
        let out = |o: f32| level_from(8.0, &[(10, 1.0), (1820, o)]);
        let (full, half, none) = (out(1.0), out(0.5), out(0.0));
        assert!(
            none < 1e-4 && half < full * 0.75 && half > full * 0.35,
            "OUTPUT scales the slot: {none} {half} {full}"
        );
    }

    #[test]
    fn reference_macro_can_be_a_destination() {
        assert!(modulation::is_mod_dest(10) && modulation::is_mod_dest(17));
        let chained = |amount: f32| level_from(8.0, &[(10, 0.0), (808, 12.0), (809, 10.0), (810, amount)]);
        assert!(chained(0.0) < 1e-4, "macro 1 at zero");
        assert!(chained(1.0) > 0.02, "velocity pushes macro 1, which opens the level");
    }

    #[test]
    fn reference_envelope_legato_inverted_flips_retrigger() {
        let second_note = |legato: f32, env1_inverted: f32| {
            let mut e = init();
            e.set_param(18, legato);
            e.set_param(203, 0.0);
            e.set_param(202, 100.0);
            e.set_param(1806, env1_inverted);
            e.note_on(45, 1.0);
            render(&mut e, 38_400);
            e.note_on(52, 1.0);
            rms(&render(&mut e, 2400))
        };
        assert!(second_note(1.0, 0.0) < 1e-3, "LEGATO: no retrigger");
        assert!(second_note(1.0, 1.0) > 0.01, "LEGATO + Legato Inverted: retriggers");
        assert!(second_note(0.0, 0.0) > 0.01, "no LEGATO: retriggers");
        assert!(
            second_note(0.0, 1.0) < 1e-3,
            "no LEGATO + Legato Inverted: no retrigger"
        );
    }

    #[test]
    fn reference_stolen_voice_keeps_its_wavetable_phase() {
        let run = |retrigger: bool| {
            let mut e = init();
            e.set_param(3, 0.0);
            e.note_on(45, 1.0);
            render(&mut e, 1000);
            if retrigger {
                e.note_on(45, 1.0);
            }
            render(&mut e, 2000)
        };
        let (a, b) = (run(true), run(false));
        let diff = a
            .iter()
            .zip(b.iter())
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            diff < 1e-3,
            "retriggering a sounding mono voice must not reset the phase: {diff}"
        );
    }

    #[test]
    fn reference_note_source_only_glides_when_asked() {
        let jump_level = |follow: f32| {
            let mut e = init();
            e.set_param(18, 1.0);
            e.set_param(3, 1000.0);
            e.set_param(1803, 0.0);
            e.set_param(1805, follow);
            e.set_param(118, 0.0);
            e.set_param(800, 13.0);
            e.set_param(801, 118.0);
            e.set_param(802, 1.0);
            e.note_on(24, 1.0);
            render(&mut e, 4800);
            e.note_on(84, 1.0);
            rms(&render(&mut e, 2400))
        };
        let (direct, gliding) = (jump_level(0.0), jump_level(1.0));
        assert!(
            direct > 0.01 && direct > 3.0 * gliding,
            "NOTE jumps unless it follows portamento: {direct} vs {gliding}"
        );
    }

    #[test]
    fn reference_release_velocity_is_a_source() {
        let tail = |rel_vel: f32| {
            let mut e = init();
            e.set_param(118, 0.0);
            e.set_param(204, 4000.0);
            e.set_param(800, 33.0);
            e.set_param(801, 118.0);
            e.set_param(802, 1.0);
            e.note_on(45, 1.0);
            let held = rms(&render(&mut e, 4800));
            e.note_off_velocity(45, rel_vel);
            (held, rms(&render(&mut e, 4800)))
        };
        let (held, hard) = tail(1.0);
        assert!(
            held < 1e-4 && hard > 0.01,
            "release velocity arrives at note-off: {held} / {hard}"
        );
        assert!(tail(0.0).1 < 1e-4);
    }

    #[test]
    fn reference_patches_and_presets_keep_their_glide_and_blend() {
        let mut e = init();
        assert!(e.export_patch().starts_with(crate::patch::PATCH_MAGIC));
        assert!(e.import_patch("BSP8\n3=100\n109=1\n"));
        assert_eq!((e.get_param(3), e.get_param(109)), (100.0, 1.0));
        for glide in [0.0, 35.0, 120.0] {
            let p = presets::FactoryPreset {
                name: "Glide",
                category: "Bass",
                params: Vec::leak(if glide > 0.0 {
                    vec![(3, glide), (2, 1.0)]
                } else {
                    vec![(2, 1.0)]
                }),
                mods: &[],
                graphs: &[],
                macros: ["", "", "", ""],
            };
            e.apply_factory(&p);
            assert_eq!(e.get_param(3), glide, "glide {glide}");
        }

        let mut a = init();
        for (id, v) in [
            (1803, -0.25),
            (1804, 1.0),
            (1805, 1.0),
            (1807, 1.0),
            (1811, 7.0),
            (1825, 0.5),
            (807, 1.0),
        ] {
            a.set_param(id, v);
            assert_eq!(a.get_param(id), v, "param {id}");
        }
        let mut b = init();
        assert!(b.import_patch(&a.export_patch()));
        for id in patch::patch_param_ids() {
            assert_eq!(a.get_param(id), b.get_param(id), "param {id}");
        }
    }

    fn render_blocks(e: &mut BassSynthEngine, samples: usize, block: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(samples);
        let mut l = vec![0.0_f32; block];
        let mut r = vec![0.0_f32; block];
        while out.len() < samples {
            let n = (samples - out.len()).min(block);
            e.process_block(&mut l[..n], &mut r[..n]);
            out.extend_from_slice(&l[..n]);
        }
        out
    }

    fn crossings(buf: &[f32]) -> usize {
        buf.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    fn engine_with(setup: &[(u32, f32)]) -> BassSynthEngine {
        let mut e = init();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e
    }

    #[test]
    fn stepped_and_coarse_pitch_mod_holds_its_pitch_through_a_long_render() {
        let fixed = ModSource::Fixed as u8 as f32;
        let oct = init().get_param(103);
        let semi = init().get_param(104);
        // (label, modulated setup, the same pitch set on the knobs)
        let cases: [(&str, Vec<(u32, f32)>, Vec<(u32, f32)>); 5] = [
            ("OCT +1", vec![(801, 103.0), (802, 1.0 / 8.0)], vec![(103, oct + 1.0)]),
            ("SEM +7", vec![(801, 104.0), (802, 7.0 / 24.0)], vec![(104, semi + 7.0)]),
            ("SEM +0.4 stays put", vec![(801, 104.0), (802, 0.4 / 24.0)], vec![]),
            ("OCT +0.4 stays put", vec![(801, 103.0), (802, 0.4 / 8.0)], vec![]),
            ("COARSE +7", vec![(801, 3700.0), (802, 7.0 / 128.0)], vec![(3700, 7.0)]),
        ];
        for (label, modded, fixed_knobs) in cases {
            for block in [96, 4096] {
                let mut m = engine_with(&modded);
                m.set_param(800, fixed);
                let mut k = engine_with(&fixed_knobs);
                m.note_on(45, 1.0);
                k.note_on(45, 1.0);
                let x = render_blocks(&mut m, 144_000, block);
                let want = crossings(&render_blocks(&mut k, 144_000, block)[4800..28_800]) as i64;
                let early = crossings(&x[4800..28_800]) as i64;
                let late = crossings(&x[120_000..144_000]) as i64;
                assert!(
                    (early - want).abs() <= 1,
                    "{label}, block {block}: {early} cycles, knob gives {want}"
                );
                assert!(
                    (late - early).abs() <= 1,
                    "{label}, block {block}: drifted {early} -> {late}"
                );
            }
        }
    }

    #[test]
    fn removing_or_retargeting_a_slot_mid_note_restores_the_destination() {
        let fixed = ModSource::Fixed as u8 as f32;
        // OSC A on the saw of Basic Shapes through its own 24 dB ladder, so the cutoff has harmonics to cut
        let filter = [
            (106, 0.5),
            (180, 1.0),
            (181, 90.0),
            (182, 300.0),
            (183, 0.0),
            (187, 0.0),
        ];
        let measure = |e: &mut BassSynthEngine| {
            render(e, 9600);
            let x = render(e, 24_000);
            (crossings(&x) as i64, rms(&x))
        };
        let close = |a: (i64, f32), b: (i64, f32)| (a.0 - b.0).abs() <= 1 && (a.1 / b.1 - 1.0).abs() < 0.02;

        let mut plain = engine_with(&filter);
        plain.note_on(45, 1.0);
        let plain = measure(&mut plain);
        let mut opened = engine_with(&filter);
        for (id, v) in [(800, fixed), (801, 182.0), (802, 0.5)] {
            opened.set_param(id, v);
        }
        opened.note_on(45, 1.0);
        let opened = measure(&mut opened);
        assert!(
            opened.1 > plain.1 * 1.3,
            "cutoff mod must be audible: {plain:?} vs {opened:?}"
        );

        // New destination (OCT), then re-target the row to an old one (cutoff), then silence the row
        let mut e = engine_with(&filter);
        for (id, v) in [(800, fixed), (801, 103.0), (802, 1.0 / 8.0)] {
            e.set_param(id, v);
        }
        e.note_on(45, 1.0);
        let up = measure(&mut e);
        assert!((up.0 - 2 * plain.0).abs() <= 2, "OCT +1: {plain:?} -> {up:?}");
        e.set_param(801, 182.0);
        e.set_param(802, 0.5);
        let got = measure(&mut e);
        assert!(
            close(got, opened),
            "OCT -> cutoff: {got:?}, a cutoff-only row gives {opened:?}"
        );
        e.set_param(802, 0.0);
        let got = measure(&mut e);
        assert!(close(got, plain), "amount 0: {got:?}, no row gives {plain:?}");

        // Bypass and an empty destination both drop the row
        for (drop_id, drop_v) in [(804, 1.0), (801, 0.0)] {
            for (dest, amount) in [
                (104.0, 12.0 / 24.0),
                (3700.0, 12.0 / 128.0),
                (118.0, -0.5),
                (182.0, 0.5),
            ] {
                let mut e = engine_with(&filter);
                for (id, v) in [(800, fixed), (801, dest), (802, amount)] {
                    e.set_param(id, v);
                }
                e.note_on(45, 1.0);
                let modded = measure(&mut e);
                assert!(!close(modded, plain), "dest {dest} must be audible: {modded:?}");
                e.set_param(drop_id, drop_v);
                let got = measure(&mut e);
                assert!(
                    close(got, plain),
                    "dest {dest} after {drop_id}={drop_v}: {got:?}, want {plain:?}"
                );
            }
        }
    }

    /// The `ModTargets` field a matrix destination adds to in `process_block`, if it adds to one.
    fn mt_field(m: &ModTargets, id: u32) -> Option<f32> {
        Some(match id {
            4 => m.pitch_st,
            3700..=3702 => m.osc_coarse_st[(id - 3700) as usize],
            100..=159 => {
                let oi = ((id - 100) / 20) as usize;
                match (id - 100) % 20 {
                    3 => m.osc_oct[oi],
                    4 => m.osc_semi[oi],
                    5 => m.osc_pitch_st[oi],
                    6 => m.osc_wt[oi],
                    14 => m.osc_w1[oi],
                    16 => m.osc_w2[oi],
                    18 => m.osc_level[oi],
                    _ => return None,
                }
            }
            182 => m.f1_cutoff_oct,
            183 => m.f1_res,
            192 => m.f2_cutoff_oct,
            193 => m.f2_res,
            230..=269 | 1100..=1159 if id % 10 == 3 => m.lfo_rate_knob[lfo_field(id).0],
            1502 | 1902 => m.arp_rate,
            1504 => m.arp_gate,
            1505 | 1903 | 1912 | 1921 | 1922 | 5017 => m.arp_extra[modulation::arp_extra_slot(id)?],
            2330 | 2331 => m.f_level_db[(id - 2330) as usize],
            402 => m.eq_shift_st,
            500..=709 => {
                let bi = ((id - 500) / 30) as usize;
                match (id - 500) % 30 {
                    2 => m.eq_band_freq_st[bi],
                    3 => m.eq_band_gain_db[bi],
                    8 => m.eq_band_dyn_db[bi],
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    #[test]
    fn every_mod_target_field_is_cleared_by_the_group_of_the_destination_that_writes_it() {
        let dirty = ModTargets {
            osc_wt: [1.0; 3],
            osc_w1: [1.0; 3],
            osc_w2: [1.0; 3],
            osc_level: [1.0; 3],
            osc_pitch_st: [1.0; 3],
            osc_coarse_st: [1.0; 3],
            osc_oct: [1.0; 3],
            osc_semi: [1.0; 3],
            f1_cutoff_oct: 1.0,
            f1_res: 1.0,
            f2_cutoff_oct: 1.0,
            f2_res: 1.0,
            pitch_st: 1.0,
            lfo_rate_knob: [1.0; NUM_LFOS],
            eq_shift_st: 1.0,
            eq_band_freq_st: [1.0; NUM_EQ_BANDS],
            eq_band_gain_db: [1.0; NUM_EQ_BANDS],
            eq_band_dyn_db: [1.0; NUM_EQ_BANDS],
            f_level_db: [1.0; 2],
            arp_rate: 1.0,
            arp_gate: 1.0,
            arp_extra: [1.0; modulation::ARP_EXTRA],
        };
        let mut writers = 0;
        for id in 0..6000 {
            let field = mt_field(&dirty, id);
            assert_eq!(
                field.is_some(),
                mt_group(id).is_some(),
                "dest {id}: field and clear group disagree"
            );
            if field.is_none() {
                continue;
            }
            assert!(is_mod_dest(id), "dest {id} has a group but the matrix rejects it");
            let mut m = dirty;
            mt_clear(&mut m, mt_group(id).unwrap());
            assert_eq!(mt_field(&m, id), Some(0.0), "dest {id}: its group leaves its field set");
            writers += 1;
        }
        assert!(writers > 60, "{writers} destinations checked");

        let mut m = dirty;
        for g in 0..MT_GROUPS {
            mt_clear(&mut m, g);
        }
        assert!(
            !format!("{m:?}").contains("1.0"),
            "a field belongs to no clear group: {m:?}"
        );
        assert!(MT_GROUPS as u32 <= u32::BITS, "group mask overflows");
    }

    /// Everything the voice destinations touch is switched on, so each one is audible.
    fn busy_engine(dest: u32) -> BassSynthEngine {
        let mut e = init();
        for (id, v) in [
            (2, 0.0),
            (5, 1.0),
            (120, 1.0),
            (140, 1.0),
            (180, 1.0),
            (182, 900.0),
            (190, 1.0),
            (192, 2500.0),
            (400, 1.0),
            (800, ModSource::Fixed as u8 as f32),
            (801, dest as f32),
            (802, 0.03),
        ] {
            e.set_param(id, v);
        }
        for o in 0..3 {
            e.set_param(113 + 20 * o, WarpMode::Sync as u8 as f32);
            e.set_param(115 + 20 * o, WarpMode::Pwm as u8 as f32);
        }
        for li in 0..NUM_LFOS as u32 {
            let (src, rate) = if li < 4 {
                (4 + li, 233 + 10 * li)
            } else {
                (11 + li, 1063 + 10 * li)
            };
            e.set_param(rate, 0.5);
            for (k, v) in [src as f32, 118.0, 0.05].into_iter().enumerate() {
                e.set_param(808 + 8 * li + k as u32, v);
            }
        }
        for b in 0..NUM_EQ_BANDS as u32 {
            e.set_param(500 + 30 * b, 1.0);
            e.set_param(503 + 30 * b, 6.0);
            e.set_param(507 + 30 * b, 1.0);
        }
        e.note_on(40, 1.0);
        e.note_on(47, 0.7);
        e
    }

    #[test]
    fn a_small_fixed_modulation_does_not_build_up_within_a_block() {
        // The targets start clean every block, so a field that is not cleared between samples shows up as a
        // difference between one-sample blocks and long ones.
        let voice_dest = |id: u32| {
            is_mod_dest(id)
                && fx_mod_spec(id).is_none()
                && fx_switch_spec(id).is_none()
                && sidechain::mod_range(id).is_none()
                && (eq_mod_spec(id).is_none() || is_eq_voice_dest(id))
        };
        let mut checked = 0;
        for dest in (0..6000).filter(|&id| voice_dest(id)) {
            let a = render_blocks(&mut busy_engine(dest), 768, 1);
            let b = render_blocks(&mut busy_engine(dest), 768, 256);
            let worst = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0_f32, f32::max);
            // an envelope delay can outlast this short render
            let env_dest = matches!(dest, 200..=229 | 290..=297);
            assert!(env_dest || rms(&a) > 0.05, "dest {dest}: silent render");
            assert!(worst <= 1e-6, "dest {dest}: block size changes the output by {worst:e}");
            checked += 1;
        }
        assert!(checked > 150, "{checked} destinations checked");
    }

    #[track_caller]
    fn assert_voice_books(e: &BassSynthEngine, when: &str) {
        let live = e.voices.iter().filter(|v| v.active).count();
        assert_eq!(e.active_voice_count(), live, "{when}: cached voice count");
        if !e.newest_dirty {
            let newest = e
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active)
                .max_by_key(|(_, v)| v.age)
                .map_or(usize::MAX, |(i, _)| i);
            assert_eq!(e.newest_voice, newest, "{when}: newest voice");
        }
    }

    fn render_checking_voices(e: &mut BassSynthEngine, samples: usize, when: &str) {
        for _ in 0..samples / 48 {
            render(e, 48);
            assert_voice_books(e, when);
        }
    }

    #[test]
    fn voice_count_and_newest_voice_follow_steals_retriggers_and_releases() {
        let mut e = engine_with(&[(2, 0.0), (204, 30.0), (2401, 4.0)]);
        assert_voice_books(&e, "idle");
        for n in [36, 40, 43, 47] {
            e.note_on(n, 0.9);
            assert_voice_books(&e, "poly note on");
        }
        assert_eq!(e.active_voice_count(), 4);
        for (prio, n) in [(0.0, 50), (1.0, 52), (2.0, 53), (3.0, 55), (4.0, 57)] {
            e.set_param(2403, prio);
            e.note_on(n, 0.5);
            assert_voice_books(&e, "steal");
            assert_eq!(e.active_voice_count(), 4, "a steal keeps the count at POLY");
            assert_eq!(e.voices[e.newest_voice].note, n, "the stolen voice is the newest");
            render_checking_voices(&mut e, 480, "after steal");
        }
        let held = e.active_notes();
        e.set_param(2402, 1.0);
        e.note_on(held[0], 0.9);
        assert_voice_books(&e, "same-note retrigger");
        assert_eq!(e.active_voice_count(), 4);
        assert_eq!(e.voices[e.newest_voice].note, held[0]);

        // The newest voice releases first: the next newest takes over once it has ended
        e.note_off(held[0]);
        render_checking_voices(&mut e, 24_000, "newest released");
        assert_eq!(e.active_voice_count(), 3);
        assert!(!e.newest_dirty && e.voices[e.newest_voice].active && e.voices[e.newest_voice].note != held[0]);

        e.all_notes_off();
        assert_voice_books(&e, "all notes off");
        render_checking_voices(&mut e, 24_000, "all notes off");
        assert_eq!((e.active_voice_count(), e.newest_voice), (0, usize::MAX));

        // Poly voices still releasing while mono takes over voice 0
        for n in [36, 40, 43] {
            e.note_on(n, 0.9);
        }
        render_checking_voices(&mut e, 480, "poly chord");
        e.set_param(2, 1.0);
        assert_voice_books(&e, "poly -> mono");
        e.note_on(48, 0.9);
        assert_voice_books(&e, "mono note over releasing poly voices");
        assert_eq!(e.newest_voice, 0);
        for legato in [0.0, 1.0] {
            e.set_param(18, legato);
            e.note_on(50, 0.9);
            assert_voice_books(&e, "mono retrigger");
            render_checking_voices(&mut e, 480, "mono retrigger");
            e.note_on(53, 0.9);
            e.note_off(53);
            assert_voice_books(&e, "mono falls back to the held note");
            render_checking_voices(&mut e, 480, "mono fallback");
        }
        assert_eq!(e.active_voice_count(), 1);
        e.note_off(50);
        e.note_off(48);
        render_checking_voices(&mut e, 24_000, "mono release");
        assert_eq!((e.active_voice_count(), e.newest_voice), (0, usize::MAX));

        // Patch changes drop every voice at once
        e.set_param(2, 0.0);
        for reset in 0..3 {
            for n in [36, 40, 43] {
                e.note_on(n, 0.9);
            }
            render_checking_voices(&mut e, 480, "before reset");
            match reset {
                0 => e.init_patch(),
                1 => assert!(e.apply_preset(3)),
                _ => assert!(e.import_patch(&init().export_patch())),
            }
            assert_voice_books(&e, "after patch change");
            render_checking_voices(&mut e, 480, "after patch change");
            e.all_notes_off();
            render_checking_voices(&mut e, 96_000, "tail after patch change");
        }
    }

    #[test]
    fn voice_books_survive_a_random_note_stream() {
        let mut e = engine_with(&[(204, 15.0)]);
        let mut seed = 0x2545_f491_u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % n
        };
        for step in 0..3000 {
            let note = 36 + next(10) as u8;
            let when = format!("step {step}");
            match next(24) {
                0..=9 => e.note_on(note, 0.3 + next(7) as f32 * 0.1),
                10..=17 => e.note_off(note),
                18 => e.set_param(2401, 1.0 + next(6) as f32),
                19 => e.set_param(2, next(2) as f32),
                20 => e.set_param(18, next(2) as f32),
                21 => e.set_param(2403, next(5) as f32),
                22 => e.set_param(2402, next(2) as f32),
                _ => e.all_notes_off(),
            }
            assert_voice_books(&e, &when);
            let n = 1 + next(400) as usize;
            render(&mut e, n);
            assert_voice_books(&e, &when);
        }
        e.all_notes_off();
        render_checking_voices(&mut e, 48_000, "end");
        assert_eq!((e.active_voice_count(), e.newest_voice), (0, usize::MAX));
    }

    fn worst_diff(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0_f32, f32::max)
    }

    #[test]
    fn matrix_cutoff_mod_sounds_like_the_same_cutoff_on_the_knob() {
        let fixed = ModSource::Fixed as u8 as f32;
        for (on, cut, series) in [(180, 182, 0.0), (190, 192, 1.0)] {
            let base = [
                (180, 1.0),
                (182, 4000.0),
                (5, series),
                (on, 1.0),
                (cut, 200.0),
                (cut + 1, 0.3),
                (cut + 5, 0.0),
            ];
            let window = |extra: &[(u32, f32)]| {
                let mut e = engine_with(&base);
                for &(id, v) in extra {
                    e.set_param(id, v);
                }
                e.note_on(45, 1.0);
                render(&mut e, 9600);
                render(&mut e, 24_000)
            };
            let closed = window(&[]);
            for amount in [0.25, 0.5, -0.2] {
                let hz = 200.0 * 2.0_f32.powf(amount * modulation::CUTOFF_MOD_OCT);
                let knob = window(&[(cut, hz.max(20.0))]);
                let modded = window(&[(800, fixed), (801, cut as f32), (802, amount)]);
                let (d, level) = (worst_diff(&modded, &knob), rms(&knob));
                assert!(
                    d < level * 0.01,
                    "filter {on} amount {amount}: off the knob sound by {d} (rms {level})"
                );
                assert!(
                    worst_diff(&modded, &closed) > level * 0.1,
                    "filter {on} amount {amount}: no effect"
                );
            }
        }
    }

    #[test]
    fn slow_cutoff_movement_is_followed_all_the_way() {
        // Per-sample steps far below the coefficient cache tolerance must still add up
        let filter = [(180, 1.0), (182, 150.0), (183, 0.2), (187, 0.0)];
        let fixed = ModSource::Fixed as u8 as f32;
        let env2 = ModSource::Env2 as u8 as f32;
        let mut swept = engine_with(&filter);
        for (id, v) in [(210, 2500.0), (213, 1.0), (800, env2), (801, 182.0), (802, 0.5)] {
            swept.set_param(id, v);
        }
        let mut still = engine_with(&filter);
        for (id, v) in [(800, fixed), (801, 182.0), (802, 0.5)] {
            still.set_param(id, v);
        }
        let mut shut = engine_with(&filter);
        let [a, b, c] = [&mut swept, &mut still, &mut shut].map(|e| {
            e.note_on(45, 1.0);
            render(e, 168_000);
            render(e, 24_000)
        });
        let level = rms(&b);
        assert!(worst_diff(&b, &c) > level * 0.2, "the sweep must be audible");
        assert!(
            worst_diff(&a, &b) < level * 0.01,
            "ENV 2 sweep ends {} off (rms {level})",
            worst_diff(&a, &b)
        );

        // Keytracked cutoff rides a slow glide
        let tracked = [
            (180, 1.0),
            (182, 150.0),
            (183, 0.2),
            (187, 1.0),
            (18, 1.0),
            (3, 1500.0),
            (1803, 0.0),
        ];
        let mut glided = engine_with(&tracked);
        glided.note_on(33, 1.0);
        render(&mut glided, 9600);
        glided.note_on(57, 1.0);
        glided.note_off(33);
        render(&mut glided, 96_000);
        let mut direct = engine_with(&tracked);
        direct.note_on(57, 1.0);
        render(&mut direct, 9600);
        let (g, d) = (rms(&render(&mut glided, 24_000)), rms(&render(&mut direct, 24_000)));
        let mut untracked = engine_with(&tracked);
        untracked.set_param(187, 0.0);
        untracked.note_on(57, 1.0);
        render(&mut untracked, 9600);
        let u = rms(&render(&mut untracked, 24_000));
        assert!(d > u * 1.3, "keytrack must be audible: {u} -> {d}");
        assert!(
            (g / d - 1.0).abs() < 0.02,
            "cutoff after the glide: rms {g}, played directly {d}"
        );
    }

    #[test]
    fn filter_edits_mid_note_take_effect() {
        // SVF low-pass and Morph, whose response also depends on FAT
        for kind in [SynthFilterType::SvfLp24, SynthFilterType::Morph12] {
            let kind = kind as u8 as f32;
            let run = |at_start: &[(u32, f32)], mid: &[(u32, f32)]| {
                let mut e = engine_with(&[(180, 1.0), (181, kind), (182, 400.0), (183, 0.2), (187, 0.0)]);
                for &(id, v) in at_start {
                    e.set_param(id, v);
                }
                e.note_on(45, 1.0);
                render(&mut e, 24_000);
                for &(id, v) in mid {
                    e.set_param(id, v);
                }
                render(&mut e, 24_000);
                render(&mut e, 24_000)
            };
            let unchanged = run(&[], &[]);
            let level = rms(&unchanged);
            for edit in [
                (182, 2500.0),
                (183, 0.85),
                (184, 0.8),
                (185, 0.9),
                (186, 0.4),
                (187, 1.0),
                (188, 0.9),
                (181, SynthFilterType::SvfHp12 as u8 as f32),
            ] {
                let from_start = run(&[edit], &[]);
                let edited = run(&[], &[edit]);
                let audible = worst_diff(&from_start, &unchanged);
                assert!(
                    audible > level * 0.02,
                    "kind {kind}: param {} = {} must be audible",
                    edit.0,
                    edit.1
                );
                let d = worst_diff(&edited, &from_start);
                assert!(
                    d < level * 0.01,
                    "kind {kind}: param {} edited mid-note is {d} off (rms {level})",
                    edit.0
                );
            }
        }
    }
}

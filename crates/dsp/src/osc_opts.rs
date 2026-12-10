//! Oscillator options beyond the panel knobs: the cross-mod source and FM law of each warp slot, phase memory and
//! phase legato, pitch and pitch-bend tracking, the OCT/SEM pitch mode, and the unison settings rows.
//!
//! Ids: `OPT_BASE + OPT_STRIDE * osc + K_*`.

use crate::math::midi_to_hz;
use crate::osc::{OscMode, OscParams, WarpMode, MAX_UNISON};

pub const OPT_BASE: u32 = 6200;
pub const OPT_STRIDE: u32 = 11;
pub const OPT_END: u32 = OPT_BASE + 3 * OPT_STRIDE - 1;

pub const K_SRC1: u32 = 0;
pub const K_SRC2: u32 = 1;
pub const K_FM1: u32 = 2;
pub const K_FM2: u32 = 3;
pub const K_PHASE_MEM: u32 = 4;
pub const K_PHASE_LEGATO: u32 = 5;
pub const K_PITCH_TRACK: u32 = 6;
pub const K_BEND_TRACK: u32 = 7;
pub const K_PITCH_MODE: u32 = 8;
pub const K_RATIO_SRC: u32 = 9;
pub const K_RATIO: u32 = 10;
pub const K_COUNT: u32 = 11;

/// Cross-mod sources: OSC A-C (its own oscillator is Self: its previous output), Noise, Sub, Filter 1, Filter 2.
pub const XSRC_NOISE: u8 = 3;
pub const XSRC_SUB: u8 = 4;
pub const XSRC_F1: u8 = 5;
pub const XSRC_F2: u8 = 6;
pub const NUM_XSRC: usize = 7;

pub const FM_LINEAR: u8 = 0;
pub const FM_THRU_ZERO: u8 = 1;
pub const FM_EXP: u8 = 2;
pub const NUM_FM_LAWS: u8 = 3;

pub const PHASE_ALL_VOICES: u8 = 0;
pub const PHASE_CONTIGUOUS: u8 = 1;
pub const PHASE_PER_VOICE: u8 = 2;
pub const NUM_PHASE_MEMORY: u8 = 3;

pub const PITCH_SEMITONES: u8 = 0;
pub const PITCH_HARMONICS: u8 = 1;
pub const PITCH_RATIO: u8 = 2;
pub const NUM_PITCH_MODES: u8 = 3;

pub const RATIO_MIN: f32 = 0.0625;
pub const RATIO_MAX: f32 = 16.0;

/// Lowest pitch of a tracked oscillator, and of one that plays a fixed note (an untracked wavetable runs as slow
/// as an LFO).
pub const TRACKED_MIN_HZ: f32 = 12.0;
pub const UNTRACKED_MIN_HZ: f32 = 0.01;

/// Fixed MIDI notes an untracked oscillator plays: wavetables play note 0, sample-type sources note 60.
pub const UNTRACKED_WAVETABLE_NOTE: f32 = 0.0;
pub const UNTRACKED_SAMPLE_NOTE: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OscOpts {
    pub src: [u8; 2],
    pub fm_law: [u8; 2],
    pub phase_mem: u8,
    pub phase_legato: bool,
    pub pitch_track: bool,
    pub bend_track: bool,
    pub pitch_mode: u8,
    pub ratio_src: u8,
    pub ratio: f32,
    /// Per Voice phase memory: each unison voice's start, as an offset from PHASE.
    pub captured: [f32; MAX_UNISON],
}

impl Default for OscOpts {
    fn default() -> Self {
        Self::for_osc(0)
    }
}

/// The oscillator a cross-mod warp read before sources could be chosen: B reads A, A and C read B.
pub fn partner(o: usize) -> u8 {
    if o == 1 {
        0
    } else {
        1
    }
}

impl OscOpts {
    pub fn for_osc(o: usize) -> Self {
        Self {
            src: [partner(o); 2],
            fm_law: [FM_LINEAR; 2],
            phase_mem: PHASE_ALL_VOICES,
            phase_legato: false,
            pitch_track: true,
            bend_track: true,
            pitch_mode: PITCH_SEMITONES,
            ratio_src: partner(o),
            ratio: 1.0,
            captured: [0.0; MAX_UNISON],
        }
    }

    /// Lowest frequency the oscillator plays.
    #[inline(always)]
    pub fn min_hz(&self) -> f32 {
        if self.pitch_track {
            TRACKED_MIN_HZ
        } else {
            UNTRACKED_MIN_HZ
        }
    }

    pub fn set(&mut self, k: u32, v: f32) {
        let pick = |n: u8| (v.max(0.0) as u8).min(n - 1);
        match k {
            K_SRC1 | K_SRC2 => self.src[k as usize] = pick(NUM_XSRC as u8),
            K_FM1 | K_FM2 => self.fm_law[(k - K_FM1) as usize] = pick(NUM_FM_LAWS),
            K_PHASE_MEM => self.phase_mem = pick(NUM_PHASE_MEMORY),
            K_PHASE_LEGATO => self.phase_legato = v >= 0.5,
            K_PITCH_TRACK => self.pitch_track = v >= 0.5,
            K_BEND_TRACK => self.bend_track = v >= 0.5,
            K_PITCH_MODE => self.pitch_mode = pick(NUM_PITCH_MODES),
            K_RATIO_SRC => self.ratio_src = pick(3),
            K_RATIO => self.ratio = v.clamp(RATIO_MIN, RATIO_MAX),
            _ => {}
        }
    }

    pub fn get(&self, k: u32) -> f32 {
        match k {
            K_SRC1 | K_SRC2 => self.src[k as usize] as f32,
            K_FM1 | K_FM2 => self.fm_law[(k - K_FM1) as usize] as f32,
            K_PHASE_MEM => self.phase_mem as f32,
            K_PHASE_LEGATO => self.phase_legato as u8 as f32,
            K_PITCH_TRACK => self.pitch_track as u8 as f32,
            K_BEND_TRACK => self.bend_track as u8 as f32,
            K_PITCH_MODE => self.pitch_mode as f32,
            K_RATIO_SRC => self.ratio_src as f32,
            K_RATIO => self.ratio,
            _ => 0.0,
        }
    }
}

/// OSC A-C at their defaults, each with its own cross-mod partner.
pub fn default_osc_params() -> [OscParams; 3] {
    core::array::from_fn(|o| OscParams {
        opts: OscOpts::for_osc(o),
        ..OscParams::default()
    })
}

pub fn opt_id(o: usize, k: u32) -> u32 {
    OPT_BASE + OPT_STRIDE * o as u32 + k
}

/// (oscillator, field) of an option id.
pub fn opt_slot(id: u32) -> Option<(usize, u32)> {
    if !(OPT_BASE..=OPT_END).contains(&id) {
        return None;
    }
    let off = id - OPT_BASE;
    Some(((off / OPT_STRIDE) as usize, off % OPT_STRIDE)).filter(|&(_, k)| k < K_COUNT)
}

fn is_cross_mod(m: WarpMode) -> bool {
    matches!(
        m,
        WarpMode::FmFromOther | WarpMode::PdFromOther | WarpMode::AmFromOther | WarpMode::RmFromOther
    )
}

/// Which cross-mod sources an enabled oscillator reads, as bits `1 << source`. A source read this way keeps
/// rendering at LEVEL 0; it still has to be switched on.
pub fn xmod_taps(p: &[OscParams; 3]) -> u8 {
    let mut bits = 0u8;
    for o in p.iter().filter(|o| o.enabled) {
        for (slot, m) in [o.warp1_mode, o.warp2_mode].into_iter().enumerate() {
            if is_cross_mod(m) {
                bits |= 1 << o.opts.src[slot];
            }
        }
    }
    bits
}

/// What WARP 1 and WARP 2 read from `bus`: the last output of OSC A-C, Noise, Sub, Filter 1, Filter 2.
#[inline(always)]
pub fn slot_inputs(opts: &OscOpts, bus: &[f32; NUM_XSRC]) -> [f32; 2] {
    [bus[opts.src[0] as usize], bus[opts.src[1] as usize]]
}

/// Frequency multiplier of the FM warps. Linear is thru-zero clamped at zero, Thru-Zero runs the phase backwards
/// below zero, Exp moves the pitch by `depth` octaves at full modulation.
#[inline(always)]
pub fn fm_ratio(p: &OscParams, amt: [f32; 2], m: [f32; 2], depth: f32) -> f32 {
    let mut lin = 0.0_f32;
    let mut tz = 0.0_f32;
    let mut oct = 0.0_f32;
    let mut any_lin = false;
    let mut any_tz = false;
    for (slot, mode) in [p.warp1_mode, p.warp2_mode].into_iter().enumerate() {
        if mode != WarpMode::FmFromOther {
            continue;
        }
        let x = m[slot] * amt[slot] * depth;
        match p.opts.fm_law[slot] {
            FM_THRU_ZERO => {
                tz += x;
                any_tz = true;
            }
            FM_EXP => oct += x,
            _ => {
                lin += x;
                any_lin = true;
            }
        }
    }
    let mut r = 1.0 + lin + tz;
    if any_lin && !any_tz {
        r = r.max(0.0);
    }
    if oct != 0.0 {
        r *= oct.clamp(-8.0, 3.0).exp2();
    }
    r.clamp(-8.0, 8.0)
}

/// Whether a re-noted oscillator keeps its running phase. By default a stolen (still sounding) voice keeps it;
/// Phase Legato turns that round: a stolen voice restarts, and with LEGATO on every note carries on.
#[inline]
pub fn keep_phase(opts: &OscOpts, was_active: bool, legato: bool) -> bool {
    if opts.phase_legato {
        legato
    } else {
        was_active
    }
}

/// Start phases of a new note under Phase Memory: Contiguous continues `previous` (the phases of the voice that
/// played last), Per Voice starts from PHASE plus the captured offsets, All Voices leaves PHASE and RAND to the
/// oscillator (None).
pub fn note_phases(p: &OscParams, previous: Option<[f32; MAX_UNISON]>) -> Option<[f32; MAX_UNISON]> {
    match p.opts.phase_mem {
        PHASE_CONTIGUOUS => previous,
        PHASE_PER_VOICE => Some(core::array::from_fn(|v| (p.phase + p.opts.captured[v]).rem_euclid(1.0))),
        _ => None,
    }
}

/// Per Voice offsets captured from the phases of the most recent note.
pub fn capture_offsets(phase: f32, phases: &[f32; MAX_UNISON]) -> [f32; MAX_UNISON] {
    core::array::from_fn(|v| (phases[v] - phase).rem_euclid(1.0))
}

/// Base frequency of oscillator `p`: the played note (`tracked_midi` with pitch bend and global pitch) when it
/// tracks pitch, otherwise its fixed note. Wavetable and multisample sources always follow the bend.
pub fn base_freq(p: &OscParams, tracked_midi: f32, bend_st: f32, global_st: f32) -> f32 {
    if p.opts.pitch_track {
        return midi_to_hz(tracked_midi + bend_st + global_st);
    }
    let (note, bend) = match p.mode {
        OscMode::Wavetable => (UNTRACKED_WAVETABLE_NOTE, true),
        OscMode::Multisample => (UNTRACKED_SAMPLE_NOTE, true),
        _ => (UNTRACKED_SAMPLE_NOTE, p.opts.bend_track),
    };
    midi_to_hz(note + if bend { bend_st } else { 0.0 } + global_st)
}

/// Semitones of a harmonic number set by SEM: 0 the base, +n the (n+1)th harmonic, -n the (n+1)th subharmonic.
pub fn harmonic_st(sem: i32) -> f32 {
    let h = (sem.unsigned_abs() + 1) as f32;
    12.0 * h.log2() * sem.signum() as f32
}

/// OCT and SEM in semitones under the pitch mode, Ratio left out.
fn coarse_st(p: &OscParams) -> f32 {
    let oct = (p.octave * 12) as f32;
    match p.opts.pitch_mode {
        PITCH_HARMONICS => oct + harmonic_st(p.semitone),
        _ => oct + p.semitone as f32,
    }
}

/// Semitones each oscillator's pitch moves by on top of OCT, SEM, FIN and its pitch modulation `pitch_st`, so OCT
/// and SEM follow its pitch mode: Harmonics multiplies by whole harmonics, Ratio sets the pitch to the source
/// oscillator's pitch times RATIO (OCT and SEM unused; a source in Ratio mode counts at its OCT and SEM).
pub fn pitch_offsets(p: &[OscParams; 3], bases: &[f32; 3], pitch_st: &[f32; 3]) -> [f32; 3] {
    core::array::from_fn(|o| {
        let me = &p[o];
        let plain = (me.octave * 12 + me.semitone) as f32;
        match me.opts.pitch_mode {
            PITCH_HARMONICS => coarse_st(me) - plain,
            PITCH_RATIO => {
                let s = (me.opts.ratio_src as usize).min(2);
                let src = if s == o {
                    0.0
                } else {
                    let sp = &p[s];
                    coarse_st(sp) + sp.fine_cents * 0.01 + pitch_st[s] + 12.0 * (bases[s] / bases[o]).log2()
                };
                src + 12.0 * me.opts.ratio.log2() - plain
            }
            _ => 0.0,
        }
    })
}

/// How a settings row is drawn: a knob, a menu of `ROW_LISTS[list]`, or an on/off switch.
pub const W_KNOB: u8 = 0;
pub const W_SELECT: u8 = 1;
pub const W_TOGGLE: u8 = 2;

/// Settings panels of an oscillator: the unison settings, and the cross-mod / phase / pitch options.
pub const PANEL_UNISON: u32 = 0;
pub const PANEL_OPTIONS: u32 = 1;

/// One control of a settings panel: param id, label (`ROW_LABELS`), widget (`W_*`), option list (`ROW_LISTS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u32,
    pub label: u8,
    pub widget: u8,
    pub list: u8,
}

pub const ROW_FIELDS: usize = 4;

pub const ROW_LABELS: [&str; 20] = [
    "MODE",
    "STACK",
    "WIDTH",
    "RANGE",
    "WT POS",
    "WARP 1",
    "WARP 2",
    "START",
    "SPAN",
    "WARP 1 SOURCE",
    "WARP 1 FM TYPE",
    "WARP 2 SOURCE",
    "WARP 2 FM TYPE",
    "PHASE MEMORY",
    "PHASE LEGATO",
    "PITCH TRACKING",
    "PITCH BEND TRACKING",
    "OCT / SEM MODE",
    "RATIO SOURCE",
    "RATIO",
];

/// Label lists (`labels::LISTS` keys) the menus of the rows offer.
pub const ROW_LISTS: [&str; 9] = [
    "UNISON_MODE",
    "UNISON_STACK",
    "XMOD_SOURCE_A",
    "XMOD_SOURCE_B",
    "XMOD_SOURCE_C",
    "FM_TYPE",
    "PHASE_MEMORY",
    "PITCH_MODE",
    "RATIO_SOURCE",
];

const fn knob(id: u32, label: u8) -> Row {
    Row {
        id,
        label,
        widget: W_KNOB,
        list: 0,
    }
}

const fn select(id: u32, label: u8, list: u8) -> Row {
    Row {
        id,
        label,
        widget: W_SELECT,
        list,
    }
}

const fn toggle(id: u32, label: u8) -> Row {
    Row {
        id,
        label,
        widget: W_TOGGLE,
        list: 0,
    }
}

/// Unison settings: MODE, STACK, WIDTH, RANGE and the WT POS / WARP spreads; START and SPAN only place
/// sample-type sources.
pub fn unison_rows(o: usize, plays_sample: bool) -> Vec<Row> {
    let b = 2500 + 20 * o as u32;
    let mut rows = vec![
        select(b + 1, 0, 0),
        select(1810 + o as u32, 1, 1),
        knob(110 + 20 * o as u32, 2),
        knob(b + 2, 3),
        knob(b + 3, 4),
        knob(b + 4, 5),
        knob(b + 5, 6),
    ];
    if plays_sample {
        rows.extend([knob(b + 6, 7), knob(b + 7, 8)]);
    }
    rows
}

/// Options of oscillator `o` as its params stand: a warp slot's source only while it is a cross-mod warp and its
/// FM type only while it is FM; pitch-bend tracking only for an untracked sample, granular or spectral source;
/// ratio source and RATIO only in Ratio mode.
pub fn option_rows(p: &OscParams, o: usize) -> Vec<Row> {
    let id = |k| opt_id(o, k);
    let mut rows = Vec::new();
    for (slot, mode) in [p.warp1_mode, p.warp2_mode].into_iter().enumerate() {
        let k = slot as u32;
        if is_cross_mod(mode) {
            rows.push(select(id(K_SRC1 + k), 9 + 2 * slot as u8, 2 + o.min(2) as u8));
        }
        if mode == WarpMode::FmFromOther {
            rows.push(select(id(K_FM1 + k), 10 + 2 * slot as u8, 5));
        }
    }
    rows.push(select(id(K_PHASE_MEM), 13, 6));
    rows.push(toggle(id(K_PHASE_LEGATO), 14));
    rows.push(toggle(id(K_PITCH_TRACK), 15));
    let sample_type = matches!(p.mode, OscMode::Sample | OscMode::Granular | OscMode::Spectral);
    if !p.opts.pitch_track && sample_type {
        rows.push(toggle(id(K_BEND_TRACK), 16));
    }
    rows.push(select(id(K_PITCH_MODE), 17, 7));
    if p.opts.pitch_mode == PITCH_RATIO {
        rows.push(select(id(K_RATIO_SRC), 18, 8));
        rows.push(knob(id(K_RATIO), 19));
    }
    rows
}

impl crate::BassSynthEngine {
    /// OSC "Init Module": every parameter of oscillator `o` but its enable back to the default, and the matrix rows
    /// that modulate it removed. Returns the rows removed.
    pub fn osc_init(&mut self, o: usize) -> usize {
        let ids = crate::matrix::osc_param_ids(o);
        let enable = 100 + 20 * o as u32;
        for &id in ids.iter().filter(|&&id| id != enable) {
            if let Some(m) = crate::param_meta::meta(id) {
                self.set_param(id, m.default);
            }
        }
        if let Some(p) = self.params.osc_params.get_mut(o) {
            p.opts.captured = [0.0; MAX_UNISON];
        }
        self.osc_mods_clear(o)
    }

    /// Settings panel `panel` (`PANEL_*`) of oscillator `o` into `out` as `Row`s of `ROW_FIELDS` numbers; returns
    /// the number of rows.
    pub fn osc_panel_view(&self, o: usize, panel: u32, out: &mut [f32]) -> usize {
        let o = o.min(2);
        let rows = match panel {
            PANEL_UNISON => unison_rows(o, self.osc_plays_sample(o)),
            _ => option_rows(&self.params.osc_params[o], o),
        };
        let n = rows.len().min(out.len() / ROW_FIELDS);
        for (r, dst) in rows.iter().zip(out.chunks_exact_mut(ROW_FIELDS)).take(n) {
            dst.copy_from_slice(&[r.id as f32, r.label as f32, r.widget as f32, r.list as f32]);
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Rng;
    use crate::osc::{OscState, SampleLibrary};
    use crate::wavetable::WavetableLibrary;
    use crate::BassSynthEngine;

    const SR: f32 = 48_000.0;

    fn fm(law: u8, depth_mod: f32) -> f32 {
        let mut p = OscParams {
            warp1_mode: WarpMode::FmFromOther,
            ..Default::default()
        };
        p.opts.fm_law[0] = law;
        fm_ratio(&p, [1.0, 0.0], [depth_mod, 0.0], 1.0)
    }

    #[test]
    fn fm_linear_clamps_at_zero_frequency() {
        assert_eq!(fm(FM_LINEAR, -3.0), 0.0);
        assert!((fm(FM_LINEAR, 0.5) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn fm_thru_zero_runs_below_zero() {
        assert!((fm(FM_THRU_ZERO, -3.0) + 2.0).abs() < 1e-6);
        assert!((fm(FM_THRU_ZERO, 0.5) - 1.5).abs() < 1e-6);
    }

    #[test]
    fn fm_exp_shifts_pitch_with_depth() {
        assert!((fm(FM_EXP, 1.0) - 2.0).abs() < 1e-5);
        assert!((fm(FM_EXP, -1.0) - 0.5).abs() < 1e-5);
        assert!(fm(FM_EXP, -20.0) > 0.0);
    }

    /// Mean of the oscillator's phase increments over `n` samples of FM from a sine at `mod_hz`.
    fn mean_pitch(law: u8, amt: f32) -> f32 {
        let mut p = OscParams {
            warp1_mode: WarpMode::FmFromOther,
            warp1_amt: amt,
            phase_rand: 0.0,
            ..Default::default()
        };
        p.opts.fm_law[0] = law;
        let (wt, lib) = (WavetableLibrary::new(), SampleLibrary::new());
        let mut rng = Rng::new(3);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        let n = 48_000;
        let mut unwrapped = 0.0_f64;
        let mut last = osc.phases()[0];
        for i in 0..n {
            let m = (core::f32::consts::TAU * 110.0 * i as f32 / SR).sin();
            osc.process_sample_x(&p, 220.0, 0.0, 0.0, 0.0, 0.0, 0.0, [m, m], &wt, &lib, SR, &mut rng);
            let now = osc.phases()[0];
            let mut d = now - last;
            if d > 0.5 {
                d -= 1.0;
            } else if d < -0.5 {
                d += 1.0;
            }
            unwrapped += d as f64;
            last = now;
        }
        (unwrapped * SR as f64 / n as f64) as f32
    }

    #[test]
    fn fm_thru_zero_keeps_mean_pitch() {
        let hz = mean_pitch(FM_THRU_ZERO, 1.0);
        assert!((hz - 220.0).abs() < 2.0, "{hz}");
        let lin = mean_pitch(FM_LINEAR, 1.0);
        assert!(
            lin > hz + 20.0,
            "linear clamps the negative swing and goes sharp: {lin}"
        );
    }

    #[test]
    fn cross_mod_sources_default_to_the_old_partners() {
        assert_eq!(OscOpts::for_osc(0).src, [1, 1]);
        assert_eq!(OscOpts::for_osc(1).src, [0, 0]);
        assert_eq!(OscOpts::for_osc(2).src, [1, 1]);
        let e = {
            let mut e = BassSynthEngine::new(SR);
            e.init_patch();
            e
        };
        for o in 0..3 {
            assert_eq!(e.get_param(opt_id(o, K_SRC1)), partner(o) as f32);
            assert_eq!(e.get_param(opt_id(o, K_FM2)), FM_LINEAR as f32);
            assert_eq!(e.get_param(opt_id(o, K_PITCH_TRACK)), 1.0);
        }
    }

    #[test]
    fn cross_mod_taps_follow_the_chosen_sources() {
        let mut p = [OscParams::default(); 3];
        assert_eq!(xmod_taps(&p), 0);
        p[0].warp2_mode = WarpMode::AmFromOther;
        p[0].opts.src[1] = XSRC_NOISE;
        assert_eq!(xmod_taps(&p), 1 << XSRC_NOISE);
        p[2].warp1_mode = WarpMode::PdFromOther;
        p[2].opts.src[0] = 2;
        assert_eq!(xmod_taps(&p), 1 << XSRC_NOISE | 1 << 2);
        p[2].enabled = false;
        assert_eq!(xmod_taps(&p), 1 << XSRC_NOISE);
        let bus = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7];
        assert_eq!(slot_inputs(&p[0].opts, &bus), [0.2, 0.4]);
    }

    #[test]
    fn options_round_trip_and_clamp() {
        let mut o = OscOpts::for_osc(2);
        for (k, v, want) in [
            (K_SRC2, 9.0, 6.0),
            (K_FM1, 2.0, 2.0),
            (K_PHASE_MEM, 5.0, 2.0),
            (K_PHASE_LEGATO, 1.0, 1.0),
            (K_PITCH_TRACK, 0.0, 0.0),
            (K_BEND_TRACK, 0.0, 0.0),
            (K_PITCH_MODE, 2.0, 2.0),
            (K_RATIO_SRC, 7.0, 2.0),
            (K_RATIO, 100.0, RATIO_MAX),
        ] {
            o.set(k, v);
            assert_eq!(o.get(k), want, "field {k}");
        }
        assert_eq!(opt_slot(opt_id(2, K_RATIO)), Some((2, K_RATIO)));
        assert_eq!(opt_slot(OPT_END + 1), None);
        assert_eq!(opt_id(2, K_RATIO), OPT_END);
    }

    #[test]
    fn phase_legato_inverts_phase_reset_on_steal_and_legato() {
        let mut o = OscOpts::default();
        assert!(keep_phase(&o, true, false), "a stolen voice keeps its phase");
        assert!(!keep_phase(&o, false, true), "a new legato voice starts from PHASE");
        o.phase_legato = true;
        assert!(!keep_phase(&o, true, false), "Phase Legato: a stolen voice restarts");
        assert!(keep_phase(&o, false, true), "Phase Legato: legato notes carry on");
    }

    #[test]
    fn pitch_tracking_off_plays_note_0_for_wavetable_and_note_60_for_samples() {
        let mut p = OscParams::default();
        assert!((base_freq(&p, 45.0, 2.0, 0.0) - midi_to_hz(47.0)).abs() < 1e-3);
        p.opts.pitch_track = false;
        assert!((base_freq(&p, 45.0, 0.0, 0.0) - midi_to_hz(0.0)).abs() < 1e-4);
        assert!(
            (base_freq(&p, 45.0, 2.0, 0.0) - midi_to_hz(2.0)).abs() < 1e-4,
            "wavetables follow the bend"
        );
        p.mode = OscMode::Sample;
        assert!((base_freq(&p, 45.0, 2.0, 0.0) - midi_to_hz(62.0)).abs() < 1e-2);
        p.opts.bend_track = false;
        assert!(
            (base_freq(&p, 45.0, 2.0, 0.0) - midi_to_hz(60.0)).abs() < 1e-2,
            "bend tracking off"
        );
        p.mode = OscMode::Multisample;
        assert!(
            (base_freq(&p, 45.0, 2.0, 0.0) - midi_to_hz(62.0)).abs() < 1e-2,
            "multisamples follow the bend"
        );
    }

    #[test]
    fn wavetable_runs_below_12_hz_when_untracked() {
        let mut p = OscParams {
            phase_rand: 0.0,
            ..Default::default()
        };
        p.opts.pitch_track = false;
        let (wt, lib) = (WavetableLibrary::new(), SampleLibrary::new());
        let mut rng = Rng::new(1);
        let mut osc = OscState::new();
        osc.note_on(&p, &mut rng, false);
        for _ in 0..4800 {
            osc.process_sample(
                &p,
                midi_to_hz(0.0),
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
        }
        let cycles = osc.phases()[0];
        assert!((cycles - midi_to_hz(0.0) * 0.1).abs() < 1e-3, "{cycles}");
        p.opts.pitch_track = true;
        assert_eq!(p.opts.min_hz(), TRACKED_MIN_HZ);
    }

    #[test]
    fn harmonic_mode_multiplies_base_frequency() {
        let mut p = [OscParams::default(); 3];
        p[0].opts.pitch_mode = PITCH_HARMONICS;
        p[0].semitone = 2;
        let off = pitch_offsets(&p, &[100.0; 3], &[0.0; 3]);
        let st = 2.0 + off[0];
        assert!(
            (2.0_f32.powf(st / 12.0) - 3.0).abs() < 1e-4,
            "SEM 2 is the third harmonic"
        );
        p[0].semitone = -1;
        let st = -1.0 + pitch_offsets(&p, &[100.0; 3], &[0.0; 3])[0];
        assert!((2.0_f32.powf(st / 12.0) - 0.5).abs() < 1e-4);
        assert_eq!(off[1], 0.0);
    }

    #[test]
    fn ratio_mode_tracks_source_osc_frequency() {
        let mut p = [OscParams::default(); 3];
        p[1].octave = 1;
        p[1].semitone = 7;
        p[0].opts.pitch_mode = PITCH_RATIO;
        p[0].opts.ratio_src = 1;
        p[0].opts.ratio = 1.5;
        p[0].octave = -2;
        let bases = [100.0, 200.0, 100.0];
        let pm = [0.0, 3.0, 0.0];
        let st = -24.0 + pitch_offsets(&p, &bases, &pm)[0];
        let a = 100.0 * 2.0_f32.powf(st / 12.0);
        let b = 200.0 * 2.0_f32.powf((19.0 + 3.0) / 12.0);
        assert!((a / b - 1.5).abs() < 1e-3, "{a} {b}");
    }

    #[test]
    fn unison_panel_lists_mode_stack_width_range_and_spreads() {
        let rows = unison_rows(1, false);
        let labels: Vec<&str> = rows.iter().map(|r| ROW_LABELS[r.label as usize]).collect();
        assert_eq!(
            labels,
            ["MODE", "STACK", "WIDTH", "RANGE", "WT POS", "WARP 1", "WARP 2"]
        );
        let table = crate::param_meta::param_table();
        let name = |id| table.iter().find(|m| m.id == id).map(|m| m.name.clone()).unwrap();
        assert_eq!(
            rows.iter().map(|r| name(r.id)).collect::<Vec<_>>(),
            [
                "OSC B Unison Mode",
                "OSC B Unison Stack",
                "OSC B Spread",
                "OSC B Unison Range",
                "OSC B Unison WT Pos",
                "OSC B Unison Warp 1",
                "OSC B Unison Warp 2"
            ]
        );
        assert_eq!(
            (ROW_LISTS[rows[0].list as usize], ROW_LISTS[rows[1].list as usize]),
            ("UNISON_MODE", "UNISON_STACK")
        );
        let s = unison_rows(2, true);
        assert_eq!(s.len(), 9);
        assert_eq!(name(s[8].id), "OSC C Unison Span");
    }

    /// Every menu row offers exactly the values its param takes, every switch is a bool param.
    fn check_rows(rows: &[Row]) {
        use crate::labels::LISTS;
        for r in rows {
            let m = crate::param_meta::meta(r.id).unwrap();
            match r.widget {
                W_SELECT => {
                    let key = ROW_LISTS[r.list as usize];
                    let list = LISTS.iter().find(|l| l.key == key).unwrap();
                    assert_eq!(m.max as usize + 1, list.labels.len(), "{} {key}", m.name);
                }
                W_TOGGLE => assert_eq!(m.kind, crate::param_meta::Kind::Bool, "{}", m.name),
                _ => assert_eq!(m.kind, crate::param_meta::Kind::Float, "{}", m.name),
            }
        }
    }

    #[test]
    fn option_rows_follow_the_warp_modes_tracking_and_pitch_mode() {
        let mut p = OscParams::default();
        let labels = |p: &OscParams, o| {
            option_rows(p, o)
                .iter()
                .map(|r| ROW_LABELS[r.label as usize])
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&p, 0),
            ["PHASE MEMORY", "PHASE LEGATO", "PITCH TRACKING", "OCT / SEM MODE"]
        );
        p.warp1_mode = WarpMode::FmFromOther;
        p.warp2_mode = WarpMode::PdFromOther;
        p.mode = OscMode::Granular;
        p.opts.pitch_track = false;
        p.opts.pitch_mode = PITCH_RATIO;
        let rows = option_rows(&p, 2);
        assert_eq!(
            labels(&p, 2),
            [
                "WARP 1 SOURCE",
                "WARP 1 FM TYPE",
                "WARP 2 SOURCE",
                "PHASE MEMORY",
                "PHASE LEGATO",
                "PITCH TRACKING",
                "PITCH BEND TRACKING",
                "OCT / SEM MODE",
                "RATIO SOURCE",
                "RATIO"
            ]
        );
        assert_eq!(rows[0].id, opt_id(2, K_SRC1));
        assert_eq!(ROW_LISTS[rows[0].list as usize], "XMOD_SOURCE_C");
        check_rows(&rows);
        for o in 0..3 {
            check_rows(&unison_rows(o, true));
        }
        p.mode = OscMode::Wavetable;
        assert!(
            !labels(&p, 0).contains(&"PITCH BEND TRACKING"),
            "wavetables always follow the bend"
        );
    }

    fn engine(setup: &[(u32, f32)]) -> BassSynthEngine {
        let mut e = BassSynthEngine::new(SR);
        e.init_patch();
        for &(id, v) in setup {
            e.set_param(id, v);
        }
        e
    }

    fn render(e: &mut BassSynthEngine, blocks: usize) -> Vec<f32> {
        let (mut l, mut r) = ([0.0_f32; 256], [0.0_f32; 256]);
        let mut out = Vec::new();
        for _ in 0..blocks {
            e.process_block(&mut l, &mut r);
            out.extend_from_slice(&l);
        }
        out
    }

    fn note(setup: &[(u32, f32)], midi: u8) -> Vec<f32> {
        let mut e = engine(setup);
        e.note_on(midi, 1.0);
        render(&mut e, 16)
    }

    fn diff(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).fold(0.0, |m, (x, y)| m.max((x - y).abs()))
    }

    /// OSC A with WARP 1 set to `mode` from `src` at `amt`.
    fn warp_a(mode: f32, src: u8, amt: f32) -> Vec<(u32, f32)> {
        vec![(113, mode), (114, amt), (opt_id(0, K_SRC1), src as f32), (112, 0.0)]
    }

    #[test]
    fn fm_source_noise_reaches_carrier() {
        let mut on = warp_a(11.0, XSRC_NOISE, 1.0);
        on.extend([(170, 1.0), (172, 0.0)]);
        let mut off = on.clone();
        off.push((170, 0.0));
        let heard = note(&on, 45);
        assert!(
            diff(&heard, &note(&off, 45)) > 1e-2,
            "noise at LEVEL 0 still drives the FM"
        );
    }

    #[test]
    fn fm_from_filter1_uses_the_filter_output() {
        // SUB into FILTER 1; OSC A to Main, frequency modulated from FILTER 1 or the silent FILTER 2
        let base = [(160, 1.0), (163, 1.0), (2404, 0.0), (119, 3.0)];
        let with = |src, amt| {
            let mut s = base.to_vec();
            s.extend(warp_a(11.0, src, amt));
            note(&s, 45)
        };
        let dry = with(XSRC_F1, 0.0);
        assert!(diff(&with(XSRC_F1, 1.0), &dry) > 1e-2);
        assert!(diff(&with(XSRC_F2, 1.0), &dry) < 1e-6, "FILTER 2 gets no input");
    }

    fn hf_ratio(x: &[f32]) -> f32 {
        let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        let e: f32 = x.iter().map(|v| v * v).sum();
        d / e.max(1e-12)
    }

    #[test]
    fn pd_self_feedback_brightens_sine() {
        let sine = |amt| {
            let mut s = warp_a(12.0, 0, amt);
            s.push((106, 0.0));
            note(&s, 45)
        };
        let (plain, fed) = (sine(0.0), sine(1.0));
        assert!(diff(&plain, &fed) > 1e-2);
        assert!(
            hf_ratio(&fed) > hf_ratio(&plain) * 1.2,
            "{} {}",
            hf_ratio(&fed),
            hf_ratio(&plain)
        );
    }

    #[test]
    fn am_and_rm_read_their_chosen_source() {
        for mode in [13.0, 14.0] {
            let mut on = warp_a(mode, 2, 1.0);
            on.push((140, 1.0));
            let mut off = warp_a(mode, 1, 1.0);
            off.push((140, 1.0));
            // OSC B is off: reading it is silence, reading the switched-on OSC C is not
            assert!(diff(&note(&on, 45), &note(&off, 45)) > 1e-2, "mode {mode}");
        }
    }

    #[test]
    fn osc_pitch_tracking_off_ignores_the_played_note() {
        let fixed = [(opt_id(0, K_PITCH_TRACK), 0.0), (112, 0.0)];
        assert!(diff(&note(&fixed, 40), &note(&fixed, 52)) < 1e-6);
        let tracked = [(112, 0.0)];
        assert!(diff(&note(&tracked, 40), &note(&tracked, 52)) > 1e-2);
    }

    #[test]
    fn phase_memory_contiguous_continues_previous_note_phase() {
        let mut e = engine(&[(opt_id(0, K_PHASE_MEM), PHASE_CONTIGUOUS as f32), (112, 0.0)]);
        e.note_on(45, 1.0);
        render(&mut e, 3);
        let first = e.newest_voice;
        let was = e.voices[first].oscs[0].phases();
        assert!(was[0] > 1e-3);
        e.note_on(52, 1.0);
        assert_ne!(e.newest_voice, first);
        assert_eq!(e.voices[e.newest_voice].oscs[0].phases(), was);

        let mut all = engine(&[(112, 0.0), (111, 0.25)]);
        all.note_on(45, 1.0);
        render(&mut all, 3);
        all.note_on(52, 1.0);
        assert_eq!(
            all.voices[all.newest_voice].oscs[0].phases()[0],
            0.25,
            "All Voices starts at PHASE"
        );
    }

    #[test]
    fn phase_memory_per_voice_captures_phase_of_newest_note() {
        let mut e = engine(&[(112, 0.0), (111, 0.1)]);
        e.note_on(45, 1.0);
        render(&mut e, 5);
        let at = e.voices[e.newest_voice].oscs[0].phases();
        e.set_param(opt_id(0, K_PHASE_MEM), PHASE_PER_VOICE as f32);
        render(&mut e, 2);
        for n in [52, 57] {
            e.note_on(n, 1.0);
            let got = e.voices[e.newest_voice].oscs[0].phases();
            assert!((got[0] - at[0]).abs() < 1e-5, "{} vs {}", got[0], at[0]);
            render(&mut e, 1);
        }
    }

    #[test]
    fn patches_without_osc_options_get_the_defaults() {
        let mut e = engine(&[
            (opt_id(1, K_SRC2), 6.0),
            (opt_id(2, K_FM1), 2.0),
            (opt_id(0, K_PITCH_TRACK), 0.0),
        ]);
        let saved = e.export_patch();
        let mut back = engine(&[]);
        assert!(back.import_patch(&saved));
        assert_eq!(back.get_param(opt_id(1, K_SRC2)), 6.0);
        assert_eq!(back.get_param(opt_id(2, K_FM1)), 2.0);
        assert!(e.import_patch("BSP8\n0=0.5\n"));
        for o in 0..3 {
            assert_eq!(e.params.osc_params[o].opts, OscOpts::for_osc(o));
        }
    }

    #[test]
    fn osc_init_resets_every_osc_param_and_drops_its_rows() {
        let mut e = engine(&[(120, 1.0)]);
        let fresh = engine(&[(120, 1.0)]);
        let ids = crate::matrix::osc_param_ids(1);
        for (id, v) in [
            (2522, 12.0),
            (2521, 3.0),
            (1811, 4.0),
            (3701, 5.0),
            (opt_id(1, K_SRC1), 4.0),
            (124, 7.0),
        ] {
            assert!(ids.contains(&id));
            e.set_param(id, v);
        }
        e.set_param(103, 3.0);
        assert!(e.mod_assign(crate::modulation::ModSource::Lfo1, 126).is_ok());
        assert!(e.mod_assign(crate::modulation::ModSource::Lfo1, 106).is_ok());
        assert_eq!(e.osc_init(1), 1);
        for &id in &ids {
            assert_eq!(e.get_param(id), fresh.get_param(id), "{id}");
        }
        assert_eq!(e.get_param(120), 1.0, "the enable stays");
        assert_eq!(e.get_param(103), 3.0, "OSC A is untouched");
        assert!(e.mod_find(crate::modulation::ModSource::Lfo1, 106).is_some());
    }

    #[test]
    fn panel_view_lists_start_and_span_for_sample_sources() {
        let mut e = engine(&[]);
        let mut buf = [0.0_f32; 64];
        assert_eq!(e.osc_panel_view(0, PANEL_UNISON, &mut buf), 7);
        assert_eq!(&buf[..4], &[2501.0, 0.0, W_SELECT as f32, 0.0]);
        e.set_param(101, 1.0);
        assert_eq!(e.osc_panel_view(0, PANEL_UNISON, &mut buf), 9);
        assert_eq!(buf[8 * ROW_FIELDS], 2507.0);
        e.set_param(113, 11.0);
        assert_eq!(e.osc_panel_view(0, PANEL_OPTIONS, &mut buf), 6);
        assert_eq!(buf[0], opt_id(0, K_SRC1) as f32);
    }

    fn crossings(x: &[f32]) -> usize {
        x.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count()
    }

    #[test]
    fn ratio_is_a_per_voice_matrix_destination() {
        use crate::modulation::{is_mod_dest, ModSource};
        for o in 0..3 {
            assert!(is_mod_dest(opt_id(o, K_RATIO)));
            assert_eq!(crate::matrix::dest_kind(opt_id(o, K_RATIO)), 1);
            assert!(!is_mod_dest(opt_id(o, K_RATIO_SRC)));
        }
        let ratio_mode = [
            (opt_id(0, K_PITCH_MODE), PITCH_RATIO as f32),
            (opt_id(0, K_RATIO_SRC), 0.0),
        ];
        let count = |row: bool, vel: f32| {
            let mut e = engine(&ratio_mode);
            if row {
                assert!(e.mod_set_depth(ModSource::Velocity, opt_id(0, K_RATIO), 1.0).is_ok());
            }
            e.note_on(60, vel);
            crossings(&render(&mut e, 16)[2048..])
        };
        let (lo, hi) = (count(false, 0.1), count(false, 1.0));
        assert!(lo.abs_diff(hi) * 10 <= hi, "velocity alone keeps the pitch: {lo} {hi}");
        let (lo, hi) = (count(true, 0.1), count(true, 1.0));
        assert!(hi > 3 * lo, "a louder note gets a higher ratio: {lo} {hi}");
    }
}

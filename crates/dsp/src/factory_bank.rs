//! The bass bank of the PR #29-#33 builds: parameter values, matrix routings and LFO graphs, voiced on that
//! build's Init. Macro layout: M1 WT position, M2 warp/detune/FM, M3 cutoff, M4 resonance, M5-M7 drive/character, M8 width.

use super::{FactoryPreset, Mod};
use crate::modulation::ModSource as S;

const MACROS: [&str; 4] = ["WT Pos", "Warp", "Cutoff", "Reso"];

const fn m(src: S, dest: u32, amt: f32) -> Mod {
    Mod { src, dest, amt, bipolar: false, aux: S::None, curve: 0.0 }
}
/// Bipolar rows were voiced when a bipolar row swept +/-amt; the sweep is now +/-amt/2, so they store twice that.
const fn mb(src: S, dest: u32, amt: f32) -> Mod {
    Mod { src, dest, amt: (2.0 * amt).clamp(-1.0, 1.0), bipolar: true, aux: S::None, curve: 0.0 }
}
const fn ma(src: S, aux: S, dest: u32, amt: f32) -> Mod {
    Mod { src, dest, amt, bipolar: false, aux, curve: 0.0 }
}

/// The Init these presets were voiced on, where it differs from today's, ahead of each preset's own values.
macro_rules! lp {
    ($($t:expr),* $(,)?) => {
        &[
            (A + DET, 0.22), (B + DET, 0.22), (C + DET, 0.22),
            (F1 + TYPE, MG_LOW6), (F1 + CUT, 1400.0), (F1 + RES, 0.25), (F1 + DRV, 0.15), (F1 + FAT, 0.2), (F1 + KEY, 0.25),
            (F2 + TYPE, MG_LOW24), (F2 + CUT, 1400.0), (F2 + RES, 0.25), (F2 + DRV, 0.15), (F2 + FAT, 0.2), (F2 + KEY, 0.25),
            $($t),*
        ]
    };
}

const MG_LOW6: f32 = 20.0;

const MASTER: u32 = 0;
const MONO: u32 = 2;
const GLIDE: u32 = 3;
const SERIES: u32 = 5;
const LEGATO: u32 = 18;
const ALWAYS: u32 = 19;
const VELO: u32 = 2400;
const POLY: u32 = 2401;
const SUB_ROUTE: u32 = 2404;
const PORTA_CURVE: u32 = 1803;
const STACK_A: u32 = 1810;
const M1: u32 = 10;
const M2: u32 = 11;
const M3: u32 = 12;
const M4: u32 = 13;
const M5: u32 = 14;

const A: u32 = 100;
const B: u32 = 120;
const C: u32 = 140;
const ON: u32 = 0;
const BANK: u32 = 2;
const OCT: u32 = 3;
const SEMI: u32 = 4;
const FINE: u32 = 5;
const POS: u32 = 6;
const UNI: u32 = 7;
const DET: u32 = 8;
const SPREAD: u32 = 10;
const W1: u32 = 13;
const W1A: u32 = 14;
const W2: u32 = 15;
const W2A: u32 = 16;
const LVL: u32 = 18;
const ROUTE: u32 = 19;

const SUB: u32 = 160;
const SUB_SHAPE: u32 = 161;
const SUB_OCT: u32 = 162;
const SUB_LVL: u32 = 163;
const NOISE: u32 = 170;
const NOISE_TYPE: u32 = 171;
const NOISE_LVL: u32 = 172;
const NOISE_ROUTE: u32 = 175;

const F1: u32 = 180;
const F2: u32 = 190;
const TYPE: u32 = 1;
const CUT: u32 = 2;
const RES: u32 = 3;
const DRV: u32 = 4;
const FAT: u32 = 5;
const MIX: u32 = 6;
const KEY: u32 = 7;

const E1: u32 = 200;
const E2: u32 = 210;
const E3: u32 = 220;
const ATK: u32 = 0;
const DEC: u32 = 2;
const SUS: u32 = 3;
const REL: u32 = 4;
const E1_CURVES: u32 = 2410;
const E2_CURVES: u32 = 2413;

const L1: u32 = 230;
const L2: u32 = 240;
const L3: u32 = 250;
const MODE: u32 = 0;
const SHAPE: u32 = 1;
const TRIG: u32 = 2;
const RATE: u32 = 3;
const SYNC: u32 = 4;
const DIV: u32 = 5;
const L1_TRIPDOT: u32 = 1703;

const PITCH: u32 = 4;

// Enum values as stored in the patch.
const MG_LOW12: f32 = 0.0;
const MG_LOW24: f32 = 1.0;
const LP24: f32 = 3.0;
const HP12: f32 = 4.0;
const NOTCH: f32 = 6.0;
const PHASER: f32 = 10.0;
const FORMANT: f32 = 11.0;
const ACID: f32 = 14.0;
const RESONATOR: f32 = 18.0;
const SCREAM: f32 = 19.0;
const MG_LOW18: f32 = 21.0;
const NOTCH24: f32 = 26.0;

const BEND_P: f32 = 2.0;
const BEND_PM: f32 = 4.0;
const PWM: f32 = 5.0;
const ASYM_P: f32 = 6.0;
const MIRROR: f32 = 9.0;
const FM: f32 = 11.0;
const AM: f32 = 13.0;

const R_F1: f32 = 0.0;
const R_F2: f32 = 1.0;
const R_DIRECT: f32 = 4.0;
const R_NONE: f32 = 5.0;

const ANALOG: f32 = 1.0;
const GROWL: f32 = 2.0;
const REESE: f32 = 3.0;
const FM_METAL: f32 = 4.0;
const ACID_WT: f32 = 5.0;
const SUB_HARM: f32 = 6.0;
const BRUTAL: f32 = 7.0;

const CHAOS_LORENZ: f32 = 1.0;
const CHAOS_ROSSLER: f32 = 2.0;
const FREE: f32 = 0.0;
const ENV_MODE: f32 = 2.0;
const SINE_SHAPE: f32 = 1.0;
const DIV_2BAR: f32 = 1.0;
const DIV_HALF: f32 = 3.0;
const DIV_QUARTER: f32 = 4.0;
const DIV_BAR: f32 = 2.0;

const GUNSHOT: &[(f32, f32, f32)] = &[(0.0, 1.0, 0.0), (0.02, 1.0, 0.7), (0.62, 0.07, 0.35), (1.0, 0.0, 0.0)];
const WUB: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.45), (0.5, 1.0, -0.45), (1.0, 0.0, 0.0)];
const TWIN_WUB: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.5), (0.25, 1.0, -0.5), (0.5, 0.05, 0.5), (0.75, 0.8, -0.5), (1.0, 0.0, 0.0)];
const GROWL_BUMPS: &[(f32, f32, f32)] = &[
    (0.0, 0.15, 0.4),
    (0.17, 1.0, -0.3),
    (0.33, 0.3, 0.3),
    (0.5, 0.85, -0.3),
    (0.68, 0.1, 0.2),
    (0.85, 0.6, 0.0),
    (1.0, 0.15, 0.0),
];
const TALK_GATE: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.0), (0.08, 1.0, 0.0), (0.38, 0.9, 0.4), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)];
const VOWEL_SWEEP: &[(f32, f32, f32)] = &[(0.0, 0.1, 0.3), (0.3, 0.9, 0.0), (0.55, 0.35, -0.3), (0.8, 1.0, 0.3), (1.0, 0.1, 0.0)];
const STEPS_8: &[(f32, f32, f32)] = &[
    (0.0, 0.9, 0.0),
    (0.125, 0.9, 0.0),
    (0.125, 0.2, 0.0),
    (0.25, 0.2, 0.0),
    (0.25, 0.65, 0.0),
    (0.375, 0.65, 0.0),
    (0.375, 0.0, 0.0),
    (0.5, 0.0, 0.0),
    (0.5, 1.0, 0.0),
    (0.625, 1.0, 0.0),
    (0.625, 0.35, 0.0),
    (0.75, 0.35, 0.0),
    (0.75, 0.75, 0.0),
    (0.875, 0.75, 0.0),
    (0.875, 0.1, 0.0),
    (1.0, 0.1, 0.0),
];
const PUMP: &[(f32, f32, f32)] = &[(0.0, 0.0, -0.6), (0.85, 1.0, 0.0), (1.0, 0.0, 0.0)];

pub(crate) static PRESETS: [FactoryPreset; 129] = [
    // Sub
    FactoryPreset {
        name: "Floor Sine",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.55), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 45.0), (ALWAYS, 1.0), (VELO, 0.25),
            (A + POS, 0.03), (A + LVL, 0.95), (A + W1, ASYM_P),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 300.0), (F1 + RES, 0.0), (F1 + DRV, 0.1), (F1 + KEY, 1.0),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 30.0),
            (L1 + MODE, 0.0), (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 3.6),
            (M1, 0.0), (M3, 0.45), (M4, 0.2),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.05),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Rounded Floor",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.54), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + POS, 0.25), (A + LVL, 0.6), (A + W1, BEND_P), (A + W1A, 0.15),
            (SUB + ON, 1.0), (SUB_SHAPE, 5.0), (SUB_OCT, 0.0), (SUB_LVL, 0.75), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 110.0), (F1 + RES, 0.05), (F1 + DRV, 0.2), (F1 + FAT, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 1.5), (E1 + SUS, 1.0), (E1 + REL, 60.0),
            (M3, 0.4), (M5, 0.2),
        ],
        mods: &[
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, A + W1A, 0.6),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.6),
            m(S::Macro7, SUB_LVL, -0.32),
        ],
        graphs: &[],
    },
    // 808
    FactoryPreset {
        name: "Drop 808",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.73), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 90.0), (VELO, 0.3),
            (A + BANK, SUB_HARM), (A + POS, 0.1), (A + LVL, 0.95), (A + W1, ASYM_P), (A + W1A, 0.3), (A + W2, BEND_P), (A + W2A, 0.05),
            (F1 + ON, 1.0), (F1 + TYPE, ACID), (F1 + CUT, 70.0), (F1 + RES, 0.0), (F1 + DRV, 0.25), (F1 + KEY, 0.3),
            (E1 + ATK, 2.0), (E1 + DEC, 2200.0), (E1 + SUS, 0.15), (E1 + REL, 450.0),
            (E2 + ATK, 0.5), (E2 + DEC, 85.0), (E2 + SUS, 0.0), (E2 + REL, 50.0),
            (M3, 0.75),
        ],
        mods: &[
            m(S::Env2, PITCH, 0.125),
            m(S::Velocity, F1 + CUT, 0.12),
            m(S::Velocity, F1 + DRV, 0.15),
            m(S::NotePitch, F1 + CUT, -0.169),
            m(S::Fixed, F1 + CUT, 0.032),
            mb(S::NoteOnRand1, A + FINE, 0.03),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.55),
            m(S::Macro4, F1 + RES, 0.7),
            m(S::Macro5, F1 + DRV, 0.6),
            m(S::Macro6, A + W2A, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Gravel Slide 808",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.96), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 140.0), (PORTA_CURVE, 0.4), (VELO, 0.3),
            (A + POS, 0.0), (A + LVL, 1.1), (A + W1, BEND_P), (A + W1A, 0.25),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, ANALOG), (B + POS, 0.3), (B + LVL, 0.0), (B + FINE, -3.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 90.0), (F1 + RES, 0.05), (F1 + DRV, 0.6), (F1 + FAT, 0.4), (F1 + KEY, 0.3),
            (E1 + ATK, 2.0), (E1 + DEC, 1800.0), (E1 + SUS, 0.35), (E1 + REL, 600.0),
            (E2 + ATK, 0.5), (E2 + DEC, 110.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (M3, 0.7), (M5, 0.3),
        ],
        mods: &[
            m(S::Env2, PITCH, 0.0625),
            m(S::ModWheel, B + LVL, 0.32),
            m(S::Velocity, F1 + DRV, 0.15),
            m(S::Macro1, B + POS, 0.5),
            m(S::Macro2, A + W1A, 0.6),
            m(S::Macro3, F1 + CUT, 0.5),
            m(S::Macro4, F1 + RES, 0.7),
            m(S::Macro5, F1 + DRV, 0.4),
            m(S::Macro6, B + LVL, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Knock 808",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.37), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 70.0), (VELO, 0.2),
            (A + BANK, SUB_HARM), (A + POS, 0.25), (A + LVL, 0.75), (A + W1, ASYM_P), (A + W1A, 0.4),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, 0.0), (SUB_LVL, 0.3), (SUB_ROUTE, R_DIRECT),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.3), (174, 1.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 70.0), (F1 + RES, 0.0), (F1 + DRV, 0.25), (F1 + FAT, 1.0),
            (E1 + ATK, 3.0), (E1 + DEC, 260.0), (E1 + SUS, 0.7), (E1 + REL, 900.0),
            (E2 + ATK, 15.0), (E2 + DEC, 1600.0), (E2 + SUS, 0.0), (E2 + REL, 45.0),
            (E3 + ATK, 0.5), (E3 + DEC, 60.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (M3, 0.6),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.5),
            m(S::Env3, PITCH, 0.075),
            m(S::Velocity, SUB_LVL, 0.4),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.6),
            m(S::Macro7, NOISE_LVL, 0.5),
        ],
        graphs: &[],
    },
    // Reese
    FactoryPreset {
        name: "Steel Reese",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.49), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 110.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 6.0), (A + DET, 0.14), (A + SPREAD, 0.6), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + FINE, 9.0), (B + UNI, 2.0), (B + DET, 0.1), (B + LVL, 0.45),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 150.0), (F1 + RES, 0.12), (F1 + DRV, 0.35), (F1 + FAT, 0.3),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 120.0),
            (L1 + TRIG, FREE), (L1 + DIV, DIV_HALF),
            (M3, 0.5), (M2, 0.2),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.22),
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, A + DET, 0.35),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.1012),
            m(S::Macro8, A + SPREAD, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Tidal Reese",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.50), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 130.0), (VELO, 0.3),
            (A + BANK, REESE), (A + POS, 0.3), (A + UNI, 3.0), (A + DET, 0.18), (A + LVL, 0.7), (A + W1, AM), (A + W1A, 0.1),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, -1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 220.0), (F1 + RES, 0.1), (F1 + DRV, 0.3),
            (F2 + ON, 1.0), (F2 + TYPE, NOTCH), (F2 + CUT, 900.0), (F2 + RES, 0.45), (SERIES, 1.0),
            (E1 + ATK, 4.0), (E1 + SUS, 1.0), (E1 + REL, 150.0),
            (E3 + ATK, 600.0), (E3 + DEC, 400.0), (E3 + SUS, 1.0), (E3 + REL, 200.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.22),
            (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.13),
            (L3 + SHAPE, SINE_SHAPE), (L3 + TRIG, FREE), (L3 + SYNC, 0.0), (L3 + RATE, 0.37),
            (M3, 0.5),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.4),
            mb(S::Lfo2, F2 + CUT, 0.25),
            mb(S::Lfo3, F2 + CUT, 0.08),
            m(S::Env3, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, F2 + RES, 0.4),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Drift Phase Reese",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.52), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 90.0), (VELO, 0.3),
            (A + BANK, ANALOG), (A + POS, 0.2), (A + UNI, 4.0), (A + DET, 0.1), (A + LVL, 0.6), (A + W1, PWM), (A + W1A, 0.2),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, REESE), (B + POS, 0.6), (B + FINE, -7.0), (B + UNI, 2.0), (B + DET, 0.08), (B + LVL, 0.45),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW18), (F1 + CUT, 170.0), (F1 + RES, 0.1), (F1 + DRV, 0.4),
            (F2 + ON, 1.0), (F2 + TYPE, PHASER), (F2 + CUT, 700.0), (F2 + RES, 0.5), (F2 + MIX, 0.6), (SERIES, 1.0),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 130.0),
            (L1 + MODE, CHAOS_LORENZ), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.15),
            (L2 + MODE, CHAOS_ROSSLER), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.11),
            (M3, 0.5),
        ],
        mods: &[
            mb(S::Lfo1, F2 + CUT, 0.3),
            mb(S::Lfo2, A + FINE, 0.04),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, F2 + MIX, 0.4),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    // Growl / Neuro
    FactoryPreset {
        name: "Gunshot Neuro",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.48), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 250.0), (VELO, 0.3),
            (A + BANK, ANALOG), (A + POS, 0.42), (A + LVL, 0.75), (A + W1, MIRROR), (A + W1A, 0.1),
            (SUB + ON, 1.0), (SUB_SHAPE, 5.0), (SUB_OCT, -1.0), (SUB_LVL, 0.6), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 260.0), (F1 + RES, 0.15), (F1 + DRV, 0.4),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 120.0),
            (E2 + ATK, 1700.0), (E2 + DEC, 200.0), (E2 + SUS, 1.0), (E2 + REL, 100.0),
            (L1 + DIV, DIV_2BAR),
            (M3, 0.5),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.55),
            m(S::Lfo1, SUB_LVL, -0.32),
            m(S::Env2, A + W1A, 0.8),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.6),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
        ],
        graphs: &[(0, GUNSHOT)],
    },
    FactoryPreset {
        name: "Yawn Growl",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.44), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 80.0), (VELO, 0.3),
            (A + BANK, GROWL), (A + POS, 0.43), (A + LVL, 0.7), (A + W1, BEND_PM), (A + W1A, 0.06),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, BRUTAL), (B + POS, 0.48), (B + LVL, 0.4), (B + W1, BEND_PM), (B + W1A, 0.45),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.55), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT), (F1 + CUT, 260.0), (F1 + RES, 0.3), (F1 + DRV, 0.2), (F1 + MIX, 0.7),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (L1 + DIV, DIV_HALF),
            (M3, 0.5),
        ],
        mods: &[
            m(S::Lfo1, A + W1A, 0.4),
            m(S::Lfo1, A + POS, 0.27),
            m(S::Lfo1, B + W1A, 0.2),
            m(S::Lfo1, B + POS, 0.38),
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, B + LVL, 0.32),
        ],
        graphs: &[(0, GROWL_BUMPS)],
    },
    FactoryPreset {
        name: "Circuit Talker",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.56), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + POS, 0.03), (A + OCT, 1.0), (A + LVL, 1.0), (A + ROUTE, R_NONE),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.03), (B + LVL, 0.8), (B + W1, FM), (B + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, HP12), (F1 + CUT, 41.0), (F1 + RES, 0.47),
            (F2 + ON, 1.0), (F2 + TYPE, FORMANT), (F2 + CUT, 300.0), (F2 + RES, 0.3), (F2 + MIX, 0.6), (SERIES, 1.0),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 90.0),
            (L1 + DIV, DIV_HALF),
            (L2 + DIV, 5.0),
            (M3, 0.5),
        ],
        mods: &[
            m(S::Lfo1, B + W1A, 0.45),
            m(S::Lfo1, F1 + CUT, 0.42),
            m(S::Lfo1, F2 + CUT, 0.3),
            m(S::Lfo2, B + LVL, -0.4),
            m(S::Macro1, B + POS, 0.4),
            m(S::Macro2, B + W1A, 0.5),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
        ],
        graphs: &[(0, VOWEL_SWEEP), (1, TALK_GATE)],
    },
    FactoryPreset {
        name: "Twin Notch Tear",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.44), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + BANK, BRUTAL), (A + POS, 0.6), (A + UNI, 2.0), (A + DET, 0.08), (A + LVL, 0.7), (A + W1, AM), (A + W1A, 0.4),
            (B + ON, 1.0), (B + BANK, FM_METAL), (B + POS, 0.3), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.05), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, NOTCH), (F1 + CUT, 500.0), (F1 + RES, 0.4), (F1 + DRV, 0.3),
            (F2 + ON, 1.0), (F2 + TYPE, NOTCH24), (F2 + CUT, 1300.0), (F2 + RES, 0.3), (SERIES, 1.0),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 110.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.3),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.47),
            (M3, 0.0),
        ],
        mods: &[
            mb(S::Lfo1, F1 + CUT, 0.3),
            mb(S::Lfo2, F2 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.35),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, NOISE_LVL, 0.12),
            m(S::Macro8, A + SPREAD, 0.4),
        ],
        graphs: &[],
    },
    // Wobble
    FactoryPreset {
        name: "Half Note Wub",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.42), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + POS, 0.62), (A + UNI, 2.0), (A + DET, 0.08), (A + LVL, 0.75),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 120.0), (F1 + RES, 0.4), (F1 + DRV, 0.3),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 80.0),
            (L1 + DIV, DIV_HALF),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.5),
            m(S::Velocity, F1 + RES, 0.2),
            m(S::Velocity, F1 + DRV, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.25),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.1417),
            m(S::Macro8, A + SPREAD, 0.4),
        ],
        graphs: &[(0, WUB)],
    },
    FactoryPreset {
        name: "Triplet Gobble",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.62), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + BANK, ACID_WT), (A + POS, 0.5), (A + LVL, 0.65),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, GROWL), (B + POS, 0.3), (B + LVL, 0.4),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 100.0), (F1 + RES, 0.4), (F1 + DRV, 0.45),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 80.0),
            (L1 + DIV, DIV_QUARTER), (L1_TRIPDOT, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.55),
            m(S::Lfo1, A + POS, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + POS, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.1417),
        ],
        graphs: &[(0, TWIN_WUB)],
    },
    FactoryPreset {
        name: "Step Wob",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.61), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + BANK, BRUTAL), (A + POS, 0.35), (A + UNI, 2.0), (A + DET, 0.06), (A + LVL, 0.7),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 110.0), (F1 + RES, 0.35), (F1 + DRV, 0.35),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 80.0),
            (L1 + DIV, DIV_BAR),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.5),
            m(S::Lfo1, A + POS, 0.2),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.45),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
            m(S::Macro8, A + SPREAD, 0.4),
        ],
        graphs: &[(0, STEPS_8)],
    },
    // Acid
    FactoryPreset {
        name: "Acid Slide",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.17), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 200.0), (VELO, 0.4),
            (A + BANK, ACID_WT), (A + POS, 0.0), (A + LVL, 1.1),
            (F1 + ON, 1.0), (F1 + TYPE, ACID), (F1 + CUT, 110.0), (F1 + RES, 0.72), (F1 + DRV, 0.25), (F1 + FAT, 0.6), (F1 + KEY, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 600.0), (E1 + SUS, 0.55), (E1 + REL, 40.0),
            (E2 + ATK, 3.0), (E2 + DEC, 240.0), (E2 + SUS, 0.0), (E2 + REL, 40.0), (E2_CURVES + 1, -0.4),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.25),
            ma(S::Env2, S::Velocity, F1 + CUT, 0.35),
            m(S::Velocity, F1 + DRV, 0.15),
            m(S::Aftertouch, F1 + RES, 0.2),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.25),
            m(S::Macro5, F1 + DRV, 0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Square Squelch",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.81), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 160.0), (VELO, 0.4),
            (A + BANK, ACID_WT), (A + POS, 1.0), (A + LVL, 0.75), (A + W1, PWM),
            (F1 + ON, 1.0), (F1 + TYPE, SCREAM), (F1 + CUT, 140.0), (F1 + RES, 0.6), (F1 + DRV, 0.45), (F1 + KEY, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 500.0), (E1 + SUS, 0.5), (E1 + REL, 40.0),
            (E2 + ATK, 2.0), (E2 + DEC, 160.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.2),
            ma(S::Env2, S::Velocity, F1 + CUT, 0.3),
            m(S::Velocity, F1 + DRV, 0.18),
            m(S::Macro1, A + POS, -0.5),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.3),
            m(S::Macro5, F1 + DRV, 0.5),
        ],
        graphs: &[],
    },
    // Pluck
    FactoryPreset {
        name: "Rubber Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.10), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.05), (A + LVL, 0.85), (STACK_A, 1.0),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, ANALOG), (B + POS, 0.25), (B + FINE, 2.0), (B + LVL, 0.55), (B + W1, PWM), (B + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_SHAPE, 5.0), (SUB_OCT, -1.0), (SUB_LVL, 0.25), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW18), (F1 + CUT, 120.0), (F1 + RES, 0.05), (F1 + DRV, 0.13), (F1 + FAT, 0.34),
            (E1 + ATK, 1.0), (E1 + DEC, 360.0), (E1 + SUS, 0.5), (E1 + REL, 145.0),
            (E2 + ATK, 0.5), (E2 + DEC, 360.0), (E2 + SUS, 0.0), (E2 + REL, 45.0),
            (E3 + ATK, 0.5), (E3 + DEC, 20.0), (E3 + SUS, 0.0), (E3 + REL, 20.0),
            (M3, 0.35),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.55),
            m(S::Env2, F1 + RES, 0.13),
            m(S::Env3, PITCH, 0.03),
            m(S::Velocity, F1 + CUT, 0.11),
            m(S::Velocity, F1 + DRV, 0.13),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Wood Knock",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.50), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.02), (A + LVL, 1.1), (A + W1, FM), (A + W1A, 0.05),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 120.0), (F1 + RES, 0.2), (F1 + FAT, 0.4),
            (F2 + ON, 1.0), (F2 + TYPE, RESONATOR), (F2 + CUT, 260.0), (F2 + RES, 0.4), (F2 + MIX, 0.2), (SERIES, 1.0),
            (E2 + ATK, 0.5), (E2 + DEC, 140.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E1 + ATK, 0.5), (E1 + DEC, 320.0), (E1 + SUS, 0.0), (E1 + REL, 70.0), (E1_CURVES + 1, -0.3),
            (E3 + ATK, 0.5), (E3 + DEC, 110.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (M3, 0.3),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.5),
            ma(S::Env3, S::Velocity, A + W1A, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Env2, F1 + CUT, 0.45),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, F2 + MIX, 0.5),
        ],
        graphs: &[],
    },
    // FM
    FactoryPreset {
        name: "Wow Bassline",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.12), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.35),
            (A + POS, 0.02), (A + LVL, 1.1), (A + W1, FM), (A + W1A, 0.0),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 3.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 45.0), (F1 + RES, 0.35), (F1 + DRV, 0.2), (F1 + FAT, 0.4),
            (E1 + ATK, 65.0), (E1 + DEC, 368.0), (E1 + SUS, 0.0), (E1 + REL, 52.0),
            (E2 + ATK, 215.0), (E2 + DEC, 170.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (M3, 0.3),
        ],
        mods: &[
            m(S::Env2, A + W1A, 0.5),
            m(S::Env2, F1 + CUT, 0.5),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Velvet FM House",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.43), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.35),
            (A + POS, 0.0), (A + LVL, 1.1), (A + W1, FM), (A + W1A, 0.18),
            (B + ON, 1.0), (B + POS, 0.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 260.0), (F1 + RES, 0.1), (F1 + DRV, 0.2), (F1 + FAT, 0.4),
            (E1 + ATK, 2.0), (E1 + DEC, 260.0), (E1 + SUS, 0.25), (E1 + REL, 80.0),
            (E3 + ATK, 1.0), (E3 + DEC, 200.0), (E3 + SUS, 0.1), (E3 + REL, 80.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.25),
            m(S::Velocity, A + W1A, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Rumble FM",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.76), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + BANK, FM_METAL), (A + POS, 0.15), (A + OCT, -1.0), (A + LVL, 0.8), (A + W1, FM), (A + W1A, 0.15),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, -1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.04), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 200.0), (F1 + RES, 0.1), (F1 + DRV, 0.3),
            (E1 + ATK, 2.0), (E1 + DEC, 500.0), (E1 + SUS, 0.6), (E1 + REL, 90.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.4),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + W1A, 0.2),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, NOISE_LVL, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bounce Donk",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.97), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.1), (A + W1, FM), (A + W1A, 0.05),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 110.0), (F1 + RES, 0.4), (F1 + DRV, 0.2), (F1 + FAT, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 250.0), (E1 + SUS, 0.0), (E1 + REL, 50.0),
            (E2 + ATK, 0.5), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E3 + ATK, 0.5), (E3 + DEC, 90.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (M3, 0.35),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.45),
            m(S::Env2, F1 + CUT, 0.55),
            m(S::Env2, F1 + RES, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.55),
            m(S::Macro4, F1 + RES, 0.2),
            m(S::Macro5, F1 + DRV, 0.5),
        ],
        graphs: &[],
    },
    // Stab
    FactoryPreset {
        name: "Brass Hit Bass",
        macros: MACROS,
        category: "Brass",
        params: lp![
            (MASTER, 0.71), (POLY, 4.0), (VELO, 0.4),
            (A + BANK, ANALOG), (A + POS, 0.9), (A + UNI, 3.0), (A + DET, 0.12), (A + LVL, 0.55),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + UNI, 4.0), (B + DET, 0.2), (B + LVL, 0.4),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + BANK, ANALOG), (C + POS, 0.3), (C + OCT, -1.0), (C + UNI, 2.0), (C + LVL, 0.4),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 200.0), (F1 + RES, 0.15), (F1 + DRV, 0.3),
            (E1 + ATK, 6.0), (E1 + DEC, 900.0), (E1 + SUS, 0.5), (E1 + REL, 300.0),
            (E2 + ATK, 5.0), (E2 + DEC, 450.0), (E2 + SUS, 0.25), (E2 + REL, 200.0),
            (L2 + TRIG, ENV_MODE), (L2 + SHAPE, 8.0), (L2 + DIV, DIV_HALF),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Lfo2, B + POS, -0.3),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, B + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Swoop Hoover",
        macros: MACROS,
        category: "Synth",
        params: lp![
            (MASTER, 0.72), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 140.0), (VELO, 0.35),
            (A + POS, 0.78), (A + UNI, 4.0), (A + DET, 0.15), (A + LVL, 0.55), (A + W1, PWM), (A + W1A, 0.2), (STACK_A, 1.0),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + OCT, -1.0), (B + UNI, 3.0), (B + DET, 0.12), (B + LVL, 0.45),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 500.0), (F1 + RES, 0.1), (F1 + DRV, 0.2),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 200.0),
            (E3 + ATK, 0.5), (E3 + DEC, 300.0), (E3 + SUS, 0.0), (E3 + REL, 100.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.6),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + W1A, 0.35),
            m(S::Env3, PITCH, -0.1),
            m(S::Macro1, A + POS, -0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Two-Step Fifth",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 0.77), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.35),
            (A + POS, 0.25), (A + OCT, -1.0), (A + LVL, 0.75),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.25), (B + SEMI, 7.0), (B + UNI, 2.0), (B + DET, 0.06), (B + LVL, 0.5), (B + ROUTE, R_F2),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.03), (174, 0.0), (NOISE_ROUTE, R_F2),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 300.0), (F1 + RES, 0.05), (F1 + DRV, 0.3),
            (F2 + ON, 1.0), (F2 + TYPE, MG_LOW24), (F2 + CUT, 300.0), (F2 + RES, 0.45), (F2 + DRV, 0.2),
            (E1 + ATK, 2.0), (E1 + DEC, 600.0), (E1 + SUS, 0.6), (E1 + REL, 90.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 5.0),
            (L2 + DIV, DIV_BAR),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, B + FINE, 0.04),
            m(S::Lfo2, F2 + CUT, 0.3),
            m(S::Macro1, B + POS, 0.3),
            m(S::Macro2, B + DET, 0.3),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, NOISE_LVL, 0.2),
            m(S::Macro8, B + SPREAD, 0.4),
        ],
        graphs: &[],
    },
    // Arp
    FactoryPreset {
        name: "Octave Roller Arp",
        macros: MACROS,
        category: "Arp",
        params: lp![
            (MASTER, 1.18), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.55), (A + UNI, 2.0), (A + DET, 0.06), (A + LVL, 1.0),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 140.0), (F1 + RES, 0.25), (F1 + DRV, 0.25),
            (E1 + ATK, 1.0), (E1 + DEC, 200.0), (E1 + SUS, 0.4), (E1 + REL, 40.0),
            (E2 + ATK, 0.5), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (1500, 1.0), (1900, 0.0), (1902, 4.0), (1504, 0.55), (1906, 12.0), (1907, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.45),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Acid Run",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.29), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 120.0), (VELO, 0.4),
            (A + BANK, ACID_WT), (A + POS, 0.0), (A + LVL, 1.1),
            (F1 + ON, 1.0), (F1 + TYPE, ACID), (F1 + CUT, 120.0), (F1 + RES, 0.7), (F1 + DRV, 0.3), (F1 + FAT, 0.6), (F1 + KEY, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 400.0), (E1 + SUS, 0.5), (E1 + REL, 30.0),
            (E2 + ATK, 2.0), (E2 + DEC, 200.0), (E2 + SUS, 0.0), (E2 + REL, 30.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.2),
            ma(S::Env2, S::Velocity, F1 + CUT, 0.35),
            m(S::Velocity, F1 + DRV, 0.15),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.25),
            m(S::Macro5, F1 + DRV, 0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Shuffle Pump Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.32), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.1), (A + W1, FM), (A + W1A, 0.1),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 160.0), (F1 + RES, 0.15), (F1 + DRV, 0.2), (F1 + FAT, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 220.0), (E1 + SUS, 0.3), (E1 + REL, 50.0),
            (E3 + ATK, 0.5), (E3 + DEC, 100.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (L1 + DIV, DIV_QUARTER),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.35),
            m(S::Lfo1, F1 + CUT, 0.12),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
        ],
        graphs: &[(0, PUMP)],
    },
    // Organic House
    FactoryPreset {
        name: "Clay Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.267), (POLY, 6.0), (VELO, 0.5),
            (A + POS, 0.38), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 1.1), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 380.0), (F1 + RES, 0.22), (F1 + DRV, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 420.0), (E1 + SUS, 0.0), (E1 + REL, 300.0),
            (E2 + ATK, 0.5), (E2 + DEC, 260.0), (E2 + SUS, 0.0), (E2 + REL, 200.0),
            (E3 + ATK, 0.5), (E3 + DEC, 90.0), (E3 + SUS, 0.0), (E3 + REL, 60.0),
            (REV_ON, 1.0), (REV_SIZE, 0.42), (REV_DAMP, 0.55), (REV_MIX, 0.16),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.12),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Env3, A + W1A, 0.25),
            ma(S::Env3, S::Velocity, A + W1A, 0.15),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.3),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, DLY_MIX, 0.35),
            m(S::Macro8, A + SPREAD, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Kalimba Tine",
        macros: MACROS,
        category: "Bell",
        params: lp![
            (MASTER, 0.739), (POLY, 6.0), (VELO, 0.6),
            (A + POS, 0.0), (A + LVL, 0.95), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 2.0), (B + SEMI, 5.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 300.0), (F1 + RES, 0.1), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 900.0), (E1 + SUS, 0.0), (E1 + REL, 500.0), (E1_CURVES + 1, -0.4),
            (E3 + ATK, 0.5), (E3 + DEC, 60.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.3),
            ma(S::Env3, S::Velocity, A + W1A, 0.15),
            mb(S::NoteOnRand1, A + FINE, 0.02),
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, A + W1A, 0.35),
            m(S::Macro3, F1 + CUT, 0.6),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Hollow Mallet",
        macros: MACROS,
        category: "Bell",
        params: lp![
            (MASTER, 1.329), (POLY, 6.0), (VELO, 0.55),
            (A + POS, 0.25), (A + LVL, 0.9),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 2.0), (B + LVL, 0.3),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.12), (174, 1.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, PZ_SVF), (F1 + CUT, 520.0), (F1 + RES, 0.35), (F1 + DRV, 0.1), (F1 + KEY, 0.7),
            (F2 + ON, 1.0), (F2 + TYPE, RESONATOR), (F2 + CUT, 440.0), (F2 + RES, 0.3), (F2 + MIX, 0.25), (F2 + KEY, 1.0), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 340.0), (E1 + SUS, 0.0), (E1 + REL, 250.0), (E1_CURVES + 1, -0.3),
            (E2 + ATK, 0.5), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 80.0),
            (REV_ON, 1.0), (REV_SIZE, 0.35), (REV_DAMP, 0.6), (REV_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + CUT, 0.12),
            m(S::Env2, B + LVL, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, F2 + MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Dust Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.550), (POLY, 6.0), (VELO, 0.2),
            (A + BANK, ANALOG), (A + POS, 0.2), (A + UNI, 5.0), (A + DET, 0.12), (A + SPREAD, 0.8), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.3), (B + OCT, 1.0), (B + UNI, 3.0), (B + DET, 0.08), (B + LVL, 0.35),
            (F1 + ON, 1.0), (F1 + TYPE, PZ_SVF), (F1 + CUT, 420.0), (F1 + RES, 0.15), (F1 + DRV, 0.1), (F1 + KEY, 0.4),
            (E1 + ATK, 220.0), (E1 + DEC, 1500.0), (E1 + SUS, 0.85), (E1 + REL, 1600.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.11),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.07),
            (CHO_ON, 1.0), (CHO_RATE, 0.3), (CHO_DEPTH, 0.5), (CHO_MIX, 0.35),
            (REV_ON, 1.0), (REV_SIZE, 0.62), (REV_DAMP, 0.5), (REV_MIX, 0.28),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.35),
            mb(S::Lfo2, F1 + CUT, 0.08),
            m(S::Lfo1, B + POS, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.4),
            m(S::Macro8, A + SPREAD, 0.2),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Breath Swell",
        macros: MACROS,
        category: "Atmosphere",
        params: lp![
            (MASTER, 0.604), (POLY, 6.0), (VELO, 0.2),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.07), (A + LVL, 0.6),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.25), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT2), (F1 + CUT, 600.0), (F1 + RES, 0.4), (F1 + MIX, 0.8),
            (F2 + ON, 1.0), (F2 + TYPE, LOW12), (F2 + CUT, 2400.0), (F2 + RES, 0.05), (SERIES, 1.0),
            (E1 + ATK, 220.0), (E1 + DEC, 1200.0), (E1 + SUS, 0.8), (E1 + REL, 1200.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_2BAR), (L1 + TRIG, FREE),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 4.5), (L2 + 8, 400.0),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.45), (REV_MIX, 0.25),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, F1 + CUT, 0.15),
            mb(S::Lfo2, A + FINE, 0.03),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, NOISE_LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.1),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Round Sub House",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.658), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + BANK, SUB_HARM), (A + POS, 0.18), (A + LVL, 0.9),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, 0.0), (SUB_LVL, 0.35), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 160.0), (F1 + RES, 0.1), (F1 + DRV, 0.35), (F1 + KEY, 0.6),
            (E1 + ATK, 2.0), (E1 + DEC, 500.0), (E1 + SUS, 0.7), (E1 + REL, 90.0),
            (E2 + ATK, 0.5), (E2 + DEC, 140.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 140.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 1.0), (sc(12, 12), 0.45), (sc(12, 13), 0.55),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + DRV, 0.15),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, SUB_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, sc(12, 12), 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Airy Arp",
        macros: MACROS,
        category: "Arp",
        params: lp![
            (MASTER, 1.117), (POLY, 8.0), (VELO, 0.4),
            (A + POS, 0.6), (A + UNI, 3.0), (A + DET, 0.06), (A + LVL, 0.7), (A + W1, PWM), (A + W1A, 0.2),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.25), (B + OCT, 1.0), (B + LVL, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, LOW18), (F1 + CUT, 300.0), (F1 + RES, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 220.0), (E1 + SUS, 0.1), (E1 + REL, 180.0),
            (E2 + ATK, 0.5), (E2 + DEC, 150.0), (E2 + SUS, 0.0), (E2 + REL, 100.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_BAR), (L1 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 2.0), (ARP_RATE, 4.0), (ARP_GATE, 0.6), (ARP_SHIFT, 12.0), (ARP_RANGE, 2.0), (ARP_RSHAPE, 0.0),
            (ARP_VEL_ON, 1.0), (ARP_VEL_DECAY, 0.15), (ARP_VEL_TARGET, 0.35), (ARP_VEL_RETRIG, 1.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.35), (DLY_MIX, 0.2),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.35), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + CUT, 0.2),
            m(S::Lfo1, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.55),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Felt Keys",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 0.658), (POLY, 6.0), (VELO, 0.6),
            (A + POS, 0.0), (A + LVL, 0.9), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.0), (C + OCT, 1.0), (C + LVL, 0.18),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 700.0), (F1 + RES, 0.05), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 1400.0), (E1 + SUS, 0.25), (E1 + REL, 450.0), (E1_CURVES + 1, -0.3),
            (E3 + ATK, 0.5), (E3 + DEC, 400.0), (E3 + SUS, 0.1), (E3 + REL, 300.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 4.2),
            (CHO_ON, 1.0), (CHO_RATE, 0.6), (CHO_DEPTH, 0.35), (CHO_MIX, 0.25),
            (REV_ON, 1.0), (REV_SIZE, 0.4), (REV_DAMP, 0.5), (REV_MIX, 0.16),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.22),
            m(S::Velocity, A + W1A, 0.12),
            mb(S::Lfo1, A + LVL, 0.08),
            m(S::Macro1, A + POS, 0.2),
            m(S::Macro2, A + W1A, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Glass Chord",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 0.800), (POLY, 6.0), (VELO, 0.4),
            (A + POS, 0.5), (A + UNI, 4.0), (A + DET, 0.09), (A + LVL, 0.55),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + SEMI, 3.0), (B + UNI, 2.0), (B + DET, 0.05), (B + LVL, 0.45),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.5), (C + SEMI, 7.0), (C + UNI, 2.0), (C + DET, 0.05), (C + LVL, 0.45),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 380.0), (F1 + RES, 0.2), (F1 + DRV, 0.1), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 600.0), (E1 + SUS, 0.0), (E1 + REL, 350.0),
            (E2 + ATK, 0.5), (E2 + DEC, 350.0), (E2 + SUS, 0.0), (E2 + REL, 200.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.18),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, DLY_MIX, 0.4),
            m(S::Macro8, A + SPREAD, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Night Drive Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.119), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 70.0), (VELO, 0.35),
            (A + BANK, ANALOG), (A + POS, 0.45), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, EMS_LADDER), (F1 + CUT, 220.0), (F1 + RES, 0.3), (F1 + DRV, 0.25), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 300.0), (E1 + SUS, 0.4), (E1 + REL, 80.0),
            (E2 + ATK, 0.5), (E2 + DEC, 200.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (L1 + DIV, DIV_2BAR), (L1 + SHAPE, SINE_SHAPE),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 150.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 1.0), (sc(12, 12), 0.6), (sc(12, 13), 0.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Lfo1, A + POS, 0.2),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, 0.35),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, sc(12, 12), 0.4),
        ],
        graphs: &[],
    },
    // Techno
    FactoryPreset {
        name: "Rumble Floor",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.05), (A + LVL, 1.2), (A + W1, ASYM_P), (A + W1A, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 200.0), (F1 + RES, 0.1), (F1 + DRV, 0.5), (F1 + KEY, 0.3),
            (E1 + ATK, 1.0), (E1 + DEC, 250.0), (E1 + SUS, 0.0), (E1 + REL, 100.0),
            (E3 + ATK, 0.5), (E3 + DEC, 50.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (DIST_ON, 1.0), (DIST_TYPE, 0.0), (DIST_DRIVE, 0.55), (DIST_MIX, 0.8),
            (REV_ON, 1.0), (REV_SIZE, 0.6), (REV_DAMP, 0.85), (REV_MIX, 0.45),
            (FXF_ON, 1.0), (FXF_TYPE, MG_LOW24), (FXF_CUT, 500.0), (FXF_RES, 0.15),
            (sc(7, 0), 2.0), (sc(7, 7), 0.0), (sc(7, 2), -1.0), (sc(7, 10), 2.0), (sc(7, 11), 1.0), (sc(7, 12), 0.9), (sc(7, 13), 0.7),
            (UTIL_ON, 1.0), (UTIL_LVL, 5.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.08),
            m(S::Velocity, DIST_DRIVE, 0.15),
            m(S::Macro1, A + W1A, 0.4),
            m(S::Macro2, DIST_DRIVE, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, FXF_CUT, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Acid Walker",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.839), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 70.0), (VELO, 0.3),
            (A + BANK, ACID_WT), (A + POS, 0.0), (A + LVL, 1.0),
            (F1 + ON, 1.0), (F1 + TYPE, ACID_LADDER), (F1 + CUT, 180.0), (F1 + RES, 0.75), (F1 + DRV, 0.35), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 300.0), (E1 + SUS, 0.6), (E1 + REL, 30.0),
            (E2 + ATK, 1.0), (E2 + DEC, 180.0), (E2 + SUS, 0.0), (E2 + REL, 30.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 1.3), (ARP_SHIFT, 12.0), (ARP_RANGE, 1.0), (ARP_RSHAPE, 15.0), (ARP_CHANCE, 0.85),
            (DIST_ON, 1.0), (DIST_TYPE, 3.0), (DIST_DRIVE, 0.35), (DIST_MIX, 0.5),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.12),
            (M3, 0.35),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.25),
            ma(S::Env2, S::NoteOnRand1, F1 + CUT, 0.25),
            m(S::NoteOnRand2, F1 + DRV, 0.2),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, DIST_DRIVE, 0.5),
            m(S::Macro3, F1 + CUT, 0.45),
            m(S::Macro4, F1 + RES, 0.22),
            m(S::Macro5, E2 + DEC, 0.3),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Dub Chord Stab",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.55), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.55), (B + SEMI, 3.0), (B + LVL, 0.5),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.55), (C + SEMI, 10.0), (C + LVL, 0.45),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 500.0), (F1 + RES, 0.3), (F1 + KEY, 0.3),
            (F2 + ON, 1.0), (F2 + TYPE, HP12), (F2 + CUT, 120.0), (F2 + RES, 0.0), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 260.0), (E1 + SUS, 0.0), (E1 + REL, 120.0),
            (E2 + ATK, 0.5), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 80.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.55), (DLY_MIX, 0.35),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.6), (REV_MIX, 0.22),
            (UTIL_ON, 1.0), (UTIL_LVL, 5.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.2),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, C + LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_FB, 0.3),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Metal Hit",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.5),
            (A + BANK, FM_METAL), (A + POS, 0.7), (A + LVL, 1.2), (A + W1, FM), (A + W1A, 0.25),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + SEMI, 6.0), (B + FINE, 33.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.15), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, RING_MOD_I), (F1 + CUT, 900.0), (F1 + RES, 0.3), (F1 + MIX, 0.35),
            (F2 + ON, 1.0), (F2 + TYPE, HP12), (F2 + CUT, 90.0), (F2 + RES, 0.2), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 260.0), (E1 + SUS, 0.0), (E1 + REL, 120.0), (E1_CURVES + 1, -0.5),
            (E3 + ATK, 0.5), (E3 + DEC, 40.0), (E3 + SUS, 0.0), (E3 + REL, 30.0),
            (REV_ON, 1.0), (REV_SIZE, 0.3), (REV_DAMP, 0.3), (REV_MIX, 0.18),
            (UTIL_ON, 1.0), (UTIL_LVL, 8.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.4),
            m(S::Env3, PITCH, 0.05),
            m(S::Velocity, A + W1A, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + FINE, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro7, NOISE_LVL, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Hypnotic Pulse",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 1.267), (MONO, 1.0), (VELO, 0.3),
            (A + BANK, DIGITAL), (A + POS, 0.3), (A + LVL, 1.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.6), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, EXP_BPF), (F1 + CUT, 400.0), (F1 + RES, 0.6), (F1 + KEY, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 180.0), (E1 + SUS, 0.0), (E1 + REL, 60.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 0.0), (L1 + TRIG, FREE),
            (L2 + MODE, 3.0), (L2 + DIV, 7.0), (L2 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.5), (ARP_CHANCE, 0.8), (ARP_SHIFT, 7.0), (ARP_RANGE, 1.0), (ARP_RSHAPE, 14.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.45), (DLY_MIX, 0.22),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.25),
            mb(S::Lfo2, A + POS, 0.15),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, F1 + DRV, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, DLY_FB, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Iron Drone",
        macros: MACROS,
        category: "Atmosphere",
        params: lp![
            (MASTER, 0.720), (MONO, 1.0), (VELO, 0.2),
            (A + BANK, ANALOG), (A + POS, 0.6), (A + UNI, 4.0), (A + DET, 0.1), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, REESE), (B + POS, 0.4), (B + OCT, -1.0), (B + FINE, 6.0), (B + LVL, 0.5),
            (F1 + ON, 1.0), (F1 + TYPE, COMB2), (F1 + CUT, 300.0), (F1 + RES, 0.5), (F1 + MIX, 0.6),
            (F2 + ON, 1.0), (F2 + TYPE, MG_LOW24), (F2 + CUT, 900.0), (F2 + RES, 0.1), (SERIES, 1.0),
            (E1 + ATK, 300.0), (E1 + SUS, 1.0), (E1 + REL, 900.0),
            (L1 + MODE, CHAOS_LORENZ), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.2),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.09),
            (FLG_ON, 1.0), (FLG_RATE, 0.1), (FLG_DEPTH, 0.6), (FLG_FB, 0.4), (FLG_MIX, 0.35),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, F1 + CUT, 0.15),
            m(S::Lfo2, A + POS, 0.3),
            m(S::Lfo2, F2 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, F1 + MIX, 0.4),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, FLG_MIX, 0.5),
            m(S::Macro8, A + SPREAD, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Warehouse Stab",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.75), (A + UNI, 2.0), (A + DET, 0.04), (A + LVL, 1.0),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + SEMI, 7.0), (B + LVL, 0.45),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.08), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_DIRTY), (F1 + CUT, 400.0), (F1 + RES, 0.35), (F1 + DRV, 0.4), (F1 + KEY, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 240.0), (E1 + SUS, 0.0), (E1 + REL, 200.0),
            (E2 + ATK, 0.5), (E2 + DEC, 90.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.5), (REV_MIX, 0.3),
            (sc(7, 0), 2.0), (sc(7, 7), 0.0), (sc(7, 2), -1.0), (sc(7, 10), 2.0), (sc(7, 11), 1.0), (sc(7, 12), 0.7), (sc(7, 13), 0.6),
            (UTIL_ON, 1.0), (UTIL_LVL, 7.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro7, NOISE_LVL, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Pipe Perc",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.5),
            (A + POS, 0.0), (A + LVL, 0.9),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.6), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, RESONATOR), (F1 + CUT, 300.0), (F1 + RES, 0.7), (F1 + KEY, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 400.0), (E1 + SUS, 0.0), (E1 + REL, 200.0), (E1_CURVES + 1, -0.4),
            (E2 + ATK, 0.5), (E2 + DEC, 25.0), (E2 + SUS, 0.0), (E2 + REL, 20.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 1.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (UTIL_ON, 1.0), (UTIL_LVL, 9.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, NOISE_LVL, 0.4),
            m(S::Velocity, F1 + RES, 0.1),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.3),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.3),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Sample Hold Seq",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 1.018), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.5), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.75), (B + FINE, -8.0), (B + LVL, 0.5),
            (F1 + ON, 1.0), (F1 + TYPE, LOW18), (F1 + CUT, 260.0), (F1 + RES, 0.5), (F1 + DRV, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 160.0), (E1 + SUS, 0.2), (E1 + REL, 60.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 2.0), (ARP_RATE, 4.0), (ARP_GATE, 0.7), (ARP_SHIFT, 7.0), (ARP_RANGE, 2.0), (ARP_RSHAPE, 2.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.4), (DLY_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Lfo1, A + POS, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.1),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Offbeat Grit",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.369), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + BANK, BRUTAL), (A + POS, 0.2), (A + LVL, 0.8), (A + W1, BEND_PM), (A + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.4), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_DIRTY), (F1 + CUT, 200.0), (F1 + RES, 0.3), (F1 + DRV, 0.5), (F1 + KEY, 0.4),
            (E1 + ATK, 1.0), (E1 + DEC, 200.0), (E1 + SUS, 0.3), (E1 + REL, 60.0),
            (E2 + ATK, 0.5), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (DIST_ON, 1.0), (DIST_TYPE, 1.0), (DIST_DRIVE, 0.4), (DIST_MIX, 0.6),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 150.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 0.0), (sc(12, 12), 0.85), (sc(12, 13), 0.45),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Env2, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DIST_DRIVE, 0.5),
            m(S::Macro6, sc(12, 12), -0.5),
        ],
        graphs: &[],
    },
    // Future House
    FactoryPreset {
        name: "Donk Metal",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.227), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + SEMI, 7.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 220.0), (F1 + RES, 0.4), (F1 + KEY, 0.5),
            (F2 + ON, 1.0), (F2 + TYPE, FORMANT_I), (F2 + CUT, 500.0), (F2 + RES, 0.4), (F2 + MIX, 0.5), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 280.0), (E1 + SUS, 0.0), (E1 + REL, 60.0),
            (E2 + ATK, 0.5), (E2 + DEC, 90.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E3 + ATK, 0.5), (E3 + DEC, 35.0), (E3 + SUS, 0.0), (E3 + REL, 30.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, A + W1A, 0.45),
            m(S::Env3, PITCH, 0.06),
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.35),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro6, F2 + MIX, 0.4),
        ],
        graphs: &[],
    },

    FactoryPreset {
        name: "Coin Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.671), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 35.0), (VELO, 0.35),
            (A + BANK, FM_METAL), (A + POS, 0.55), (A + LVL, 0.85), (A + W1, 15.0), (A + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 300.0), (F1 + RES, 0.3), (F1 + DRV, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 260.0), (E1 + SUS, 0.35), (E1 + REL, 60.0),
            (E2 + ATK, 0.5), (E2 + DEC, 150.0), (E2 + SUS, 0.0), (E2 + REL, 50.0),
            (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.35),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.3),
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Env2, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, OTT_DEPTH, 0.5),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[(0, COIN_STEP)],
    },
    FactoryPreset {
        name: "Shiny Chord",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 1.418), (POLY, 6.0), (VELO, 0.35),
            (A + POS, 0.5), (A + UNI, 7.0), (A + DET, 0.16), (A + SPREAD, 0.85), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + OCT, 1.0), (B + UNI, 3.0), (B + DET, 0.1), (B + LVL, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 500.0), (F1 + RES, 0.15), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 420.0), (E1 + SUS, 0.15), (E1 + REL, 260.0),
            (E2 + ATK, 0.5), (E2 + DEC, 300.0), (E2 + SUS, 0.0), (E2 + REL, 150.0),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.35), (REV_MIX, 0.18),
            (UTIL_ON, 1.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 1.0), (sc(12, 12), 0.5), (sc(12, 13), 0.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, sc(12, 12), 0.4),
            m(S::Macro8, A + SPREAD, 0.15),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bend Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.608), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 90.0), (ALWAYS, 1.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.08), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.75), (B + OCT, -1.0), (B + LVL, 0.4), (B + W1, PWM), (B + W1A, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 700.0), (F1 + RES, 0.2), (F1 + DRV, 0.2), (F1 + KEY, 0.6),
            (E1 + ATK, 3.0), (E1 + DEC, 600.0), (E1 + SUS, 0.8), (E1 + REL, 200.0),
            (E3 + ATK, 0.5), (E3 + DEC, 140.0), (E3 + SUS, 0.0), (E3 + REL, 60.0), (E2_CURVES + 4, -0.5),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, 1.0), (L1 + SYNC, 0.0), (L1 + RATE, 5.5), (L1 + 8, 350.0), (L1 + 9, 400.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (REV_ON, 1.0), (REV_SIZE, 0.4), (REV_DAMP, 0.45), (REV_MIX, 0.12),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, -0.042),
            mb(S::Lfo1, PITCH, 0.004),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bounce Pluck Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.195), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.42), (A + UNI, 2.0), (A + DET, 0.04), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 160.0), (F1 + RES, 0.35), (F1 + DRV, 0.25), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 240.0), (E1 + SUS, 0.0), (E1 + REL, 50.0),
            (E2 + ATK, 0.5), (E2 + DEC, 130.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E3 + ATK, 0.5), (E3 + DEC, 30.0), (E3 + SUS, 0.0), (E3 + REL, 20.0),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 130.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.45),
            m(S::Env3, PITCH, 0.03),
            m(S::Velocity, F1 + CUT, 0.12),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.45),
            m(S::Macro5, E1 + DEC, 0.25),
            m(S::Macro7, SUB_LVL, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Vowel Hit Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.460), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + BANK, GROWL), (A + POS, 0.3), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT3), (F1 + CUT, 400.0), (F1 + RES, 0.4), (F1 + MIX, 0.8),
            (F2 + ON, 1.0), (F2 + TYPE, LOW12), (F2 + CUT, 1600.0), (F2 + RES, 0.1), (SERIES, 1.0),
            (E1 + ATK, 1.0), (E1 + DEC, 300.0), (E1 + SUS, 0.5), (E1 + REL, 60.0),
            (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (DIST_ON, 1.0), (DIST_TYPE, 9.0), (DIST_DRIVE, 0.3), (DIST_MIX, 0.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Lfo1, A + POS, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, DIST_DRIVE, 0.4),
            m(S::Macro3, F2 + CUT, 0.35),
            m(S::Macro3, F1 + CUT, 0.2),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[(0, VOWEL_HOP)],
    },
    FactoryPreset {
        name: "Elastic Wobble",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.610), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + POS, 0.5), (A + LVL, 0.8), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, EXP_MM), (F1 + CUT, 110.0), (F1 + RES, 0.45), (F1 + DRV, 0.2),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 70.0),
            (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.4),
            m(S::Lfo1, A + W1A, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.6),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[(0, WUB)],
    },
    FactoryPreset {
        name: "Club Organ",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 1.044), (POLY, 6.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 0.8),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 0.5),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.25), (C + OCT, 2.0), (C + SEMI, 7.0), (C + LVL, 0.18),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.2), (174, 1.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 600.0), (F1 + RES, 0.1), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 320.0), (E1 + SUS, 0.0), (E1 + REL, 120.0),
            (E2 + ATK, 0.5), (E2 + DEC, 80.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (CHO_ON, 1.0), (CHO_RATE, 1.8), (CHO_DEPTH, 0.3), (CHO_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.35), (REV_DAMP, 0.5), (REV_MIX, 0.12),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.25),
            m(S::Velocity, C + LVL, 0.2),
            m(S::Macro1, C + POS, 0.5),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.5),
        ],
        graphs: &[],
    },
    // Psytrance
    FactoryPreset {
        name: "Rolling Sixteenth",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.5), (A + LVL, 1.15),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, 0.0), (SUB_LVL, 0.7), (SUB_ROUTE, R_F1),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 140.0), (F1 + RES, 0.2), (F1 + DRV, 0.2), (F1 + KEY, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 110.0), (E1 + SUS, 0.0), (E1 + REL, 15.0),
            (E2 + ATK, 0.5), (E2 + DEC, 70.0), (E2 + SUS, 0.0), (E2 + REL, 15.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.6),
            (UTIL_ON, 1.0), (UTIL_LVL, 6.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 200.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 0.0), (sc(12, 12), 1.0), (sc(12, 13), 0.25),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + CUT, 0.08),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, E2 + DEC, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.2),
            m(S::Macro6, sc(12, 12), -0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Gallop Roll",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.344), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, FM), (A + W1A, 0.12),
            (B + ON, 1.0), (B + POS, 0.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 220.0), (F1 + RES, 0.25), (F1 + DRV, 0.3), (F1 + KEY, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 90.0), (E1 + SUS, 0.0), (E1 + REL, 15.0),
            (E2 + ATK, 0.5), (E2 + DEC, 60.0), (E2 + SUS, 0.0), (E2 + REL, 15.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_TRIP, 1.0), (ARP_GATE, 0.55),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 200.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 0.0), (sc(12, 12), 1.0), (sc(12, 13), 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Env2, A + W1A, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, sc(12, 12), -0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Squelch Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 1.065), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + BANK, ACID_WT), (A + POS, 0.3), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.9),
            (F1 + ON, 1.0), (F1 + TYPE, ACID_LADDER), (F1 + CUT, 400.0), (F1 + RES, 0.8), (F1 + DRV, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 120.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, FREE),
            (L2 + DIV, DIV_BAR), (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.4), (DLY_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Lfo2, F1 + CUT, 0.15),
            m(S::Lfo2, A + POS, 0.3),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, F1 + DRV, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.18),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Laser Zap",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, FM), (A + W1A, 0.3),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + SEMI, 2.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 800.0), (F1 + RES, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 220.0), (E1 + SUS, 0.0), (E1 + REL, 80.0),
            (E3 + ATK, 0.5), (E3 + DEC, 180.0), (E3 + SUS, 0.0), (E3 + REL, 60.0), (E2_CURVES + 4, -0.6),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 1.0), (DLY_FB, 0.35), (DLY_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.5),
            m(S::Env3, A + W1A, 0.4),
            m(S::Env3, F1 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, E3 + DEC, 0.4),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Noise Riser",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 1.461), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.5), (A + UNI, 5.0), (A + DET, 0.2), (A + LVL, 0.5),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.5), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, BP12), (F1 + CUT, 300.0), (F1 + RES, 0.5), (F1 + KEY, 0.0),
            (E1 + ATK, 300.0), (E1 + SUS, 1.0), (E1 + REL, 400.0),
            (E3 + ATK, 4000.0), (E3 + SUS, 1.0), (E3 + REL, 300.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 7.0), (L1 + TRIG, 1.0),
            (PHS_ON, 1.0), (PHS_RATE, 0.5), (PHS_DEPTH, 0.7), (PHS_FB, 0.5), (PHS_MIX, 0.4),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, F1 + CUT, 0.45),
            m(S::Env3, PITCH, 0.25),
            m(S::Env3, L1 + RATE, 0.15),
            mb(S::Lfo1, F1 + CUT, 0.04),
            m(S::Macro1, A + LVL, 0.4),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, PHS_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Gated Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.452), (POLY, 6.0), (VELO, 0.2),
            (A + BANK, ANALOG), (A + POS, 0.5), (A + UNI, 5.0), (A + DET, 0.14), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + SEMI, 7.0), (B + UNI, 3.0), (B + DET, 0.1), (B + LVL, 0.35),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 700.0), (F1 + RES, 0.2), (F1 + KEY, 0.4),
            (E1 + ATK, 30.0), (E1 + SUS, 1.0), (E1 + REL, 400.0),
            (L1 + SHAPE, 12.0), (L1 + DIV, 2.0), (L1 + TRIG, 1.0),
            (L2 + SHAPE, SINE_SHAPE), (L2 + DIV, DIV_2BAR), (L2 + TRIG, FREE),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 1.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + LVL, -0.55),
            m(S::Lfo1, B + LVL, -0.3),
            m(S::Lfo2, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Twisted Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.390), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.3),
            (A + POS, 0.5), (A + LVL, 0.9), (A + W1, 1.0), (A + W1A, 0.3), (A + W2, 15.0), (A + W2A, 0.1),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT3), (F1 + CUT, 800.0), (F1 + RES, 0.35), (F1 + MIX, 0.7),
            (F2 + ON, 1.0), (F2 + TYPE, HP12), (F2 + CUT, 150.0), (SERIES, 1.0),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 150.0),
            (L1 + SHAPE, 9.0), (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (L2 + MODE, CHAOS_ROSSLER), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.6),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.4), (DLY_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + W1A, 0.35),
            mb(S::Lfo2, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, A + W2A, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bubble Seq",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.1), (A + LVL, 1.2), (A + W1, 15.0), (A + W1A, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 300.0), (F1 + RES, 0.7), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 140.0), (E1 + SUS, 0.0), (E1 + REL, 30.0),
            (E2 + ATK, 0.5), (E2 + DEC, 60.0), (E2 + SUS, 0.0), (E2 + REL, 30.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.5), (ARP_SHIFT, 12.0), (ARP_RANGE, 2.0), (ARP_RSHAPE, 14.0), (ARP_CHANCE, 0.85),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.45), (DLY_MIX, 0.25),
            (FLG_ON, 1.0), (FLG_RATE, 0.15), (FLG_DEPTH, 0.5), (FLG_FB, 0.5), (FLG_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            mb(S::NoteOnRand1, F1 + CUT, 0.08),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.3),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, FLG_MIX, 0.4),
        ],
        graphs: &[],
    },
    // Extra bass
    FactoryPreset {
        name: "Click Sub",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.680), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + POS, 0.0), (A + LVL, 1.0),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.5), (174, 1.0), (NOISE_ROUTE, 3.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 250.0), (F1 + RES, 0.0), (F1 + DRV, 0.15), (F1 + KEY, 0.8),
            (E1 + ATK, 0.5), (E1 + DEC, 600.0), (E1 + SUS, 0.8), (E1 + REL, 50.0),
            (E3 + ATK, 0.5), (E3 + DEC, 25.0), (E3 + SUS, 0.0), (E3 + REL, 20.0),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 200.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.1),
            m(S::Velocity, NOISE_LVL, 0.3),
            m(S::Macro1, A + POS, 0.2),
            m(S::Macro2, NOISE_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Low Drift Reese",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.397), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 100.0), (VELO, 0.3),
            (A + BANK, ANALOG), (A + POS, 0.55), (A + UNI, 4.0), (A + DET, 0.12), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, ANALOG), (B + POS, 0.55), (B + FINE, -11.0), (B + UNI, 4.0), (B + DET, 0.12), (B + LVL, 0.6),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 260.0), (F1 + RES, 0.2), (F1 + DRV, 0.4),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 140.0),
            (L1 + MODE, CHAOS_LORENZ), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.25),
            (L2 + SHAPE, SINE_SHAPE), (L2 + DIV, DIV_2BAR), (L2 + TRIG, FREE),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 120.0),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, B + FINE, 0.06),
            m(S::Lfo2, F1 + CUT, 0.2),
            m(S::Lfo2, A + POS, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.35),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Gnash Growl",
        macros: MACROS,
        category: "Bass",
        #[allow(clippy::approx_constant)]
        params: lp![
            (MASTER, 0.318), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + BANK, GROWL), (A + POS, 0.5), (A + LVL, 0.8), (A + W1, MIRROR), (A + W1A, 0.15),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT_I), (F1 + CUT, 350.0), (F1 + RES, 0.4), (F1 + MIX, 0.75),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (L1 + DIV, DIV_HALF),
            (DIST_ON, 1.0), (DIST_TYPE, 4.0), (DIST_DRIVE, 0.35), (DIST_MIX, 0.6),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.35),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.4),
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Lfo1, A + W1A, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DIST_DRIVE, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
        ],
        graphs: &[(0, CHEW)],
    },
    FactoryPreset {
        name: "Comb Chew",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.438), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + BANK, BRUTAL), (A + POS, 0.3), (A + UNI, 2.0), (A + DET, 0.06), (A + LVL, 0.75),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + BANK, GROWL), (B + POS, 0.7), (B + OCT, -1.0), (B + LVL, 0.4),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, DIST_COMB_LP), (F1 + CUT, 300.0), (F1 + RES, 0.45), (F1 + DRV, 0.3), (F1 + KEY, 0.8),
            (F2 + ON, 1.0), (F2 + TYPE, FORMANT2), (F2 + CUT, 500.0), (F2 + RES, 0.3), (F2 + MIX, 0.5), (SERIES, 1.0),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (L1 + DIV, DIV_QUARTER), (L1 + TRIG, 1.0),
            (L2 + DIV, DIV_BAR), (L2 + SHAPE, SINE_SHAPE),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.35),
            m(S::Lfo1, F2 + CUT, 0.25),
            m(S::Lfo2, A + POS, 0.4),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro6, F2 + MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.0675),
            m(S::Macro8, A + SPREAD, 0.35),
        ],
        graphs: &[(0, TWIN_WUB)],
    },
    // Melodic House
    FactoryPreset {
        name: "Lucid Arp",
        macros: MACROS,
        category: "Arp",
        params: lp![
            (MASTER, 0.803), (POLY, 8.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, FM), (A + W1A, 0.15),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 2.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 900.0), (F1 + RES, 0.15), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 300.0), (E1 + SUS, 0.0), (E1 + REL, 250.0),
            (E3 + ATK, 0.5), (E3 + DEC, 120.0), (E3 + SUS, 0.0), (E3 + REL, 60.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 2.0), (ARP_RATE, 4.0), (ARP_GATE, 0.8), (ARP_SHIFT, 7.0), (ARP_RANGE, 3.0), (ARP_RSHAPE, 2.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.4), (DLY_MIX, 0.22),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.3),
            m(S::Velocity, A + W1A, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Silk Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.975), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 120.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.06), (A + LVL, 0.8),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.25), (B + OCT, 1.0), (B + LVL, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW18), (F1 + CUT, 900.0), (F1 + RES, 0.2), (F1 + DRV, 0.15), (F1 + KEY, 0.6),
            (E1 + ATK, 20.0), (E1 + DEC, 800.0), (E1 + SUS, 0.85), (E1 + REL, 300.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, 1.0), (L1 + SYNC, 0.0), (L1 + RATE, 5.0), (L1 + 8, 500.0), (L1 + 9, 600.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.35), (DLY_MIX, 0.2),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.18),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, PITCH, 0.005),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::ModWheel, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Tidal Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 1.156), (POLY, 6.0), (VELO, 0.2),
            (A + BANK, REESE), (A + POS, 0.3), (A + UNI, 4.0), (A + DET, 0.1), (A + SPREAD, 0.9), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 0.25),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 600.0), (F1 + RES, 0.25), (F1 + KEY, 0.4),
            (F2 + ON, 1.0), (F2 + TYPE, ALLPASSES), (F2 + CUT, 800.0), (F2 + RES, 0.4), (F2 + MIX, 0.5), (SERIES, 1.0),
            (E1 + ATK, 900.0), (E1 + DEC, 2000.0), (E1 + SUS, 0.9), (E1 + REL, 2000.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 0.0), (L1 + TRIG, FREE),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.13),
            (CHO_ON, 1.0), (CHO_RATE, 0.2), (CHO_DEPTH, 0.6), (CHO_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.7), (REV_DAMP, 0.5), (REV_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.5),
            mb(S::Lfo2, F2 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, F2 + MIX, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Afterglow Stab",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 1.341), (POLY, 4.0), (VELO, 0.4),
            (A + BANK, ANALOG), (A + POS, 0.7), (A + UNI, 3.0), (A + DET, 0.08), (A + LVL, 0.55),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + SEMI, 3.0), (B + LVL, 0.45),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.5), (C + SEMI, 10.0), (C + LVL, 0.4),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 350.0), (F1 + RES, 0.3), (F1 + DRV, 0.2), (F1 + KEY, 0.4),
            (E1 + ATK, 2.0), (E1 + DEC, 700.0), (E1 + SUS, 0.2), (E1 + REL, 400.0),
            (E2 + ATK, 30.0), (E2 + DEC, 500.0), (E2 + SUS, 0.1), (E2 + REL, 300.0),
            (HYP_ON, 1.0), (HYP_MIX, 0.3), (DIM_SIZE, 0.5), (DIM_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.5), (REV_MIX, 0.22),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Velocity, F1 + CUT, 0.12),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, HYP_MIX, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro8, DIM_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Driving Pulse Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.75), (A + LVL, 0.8), (A + W1, PWM), (A + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 180.0), (F1 + RES, 0.3), (F1 + DRV, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 150.0), (E1 + SUS, 0.0), (E1 + REL, 30.0),
            (E2 + ATK, 0.5), (E2 + DEC, 100.0), (E2 + SUS, 0.0), (E2 + REL, 30.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 0.0), (L1 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.45), (ARP_SHIFT, 12.0), (ARP_RANGE, 1.0), (ARP_RSHAPE, 6.0),
            (UTIL_ON, 1.0), (UTIL_LVL, 5.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 150.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 1.0), (sc(12, 12), 0.7), (sc(12, 13), 0.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Lfo1, A + W1A, 0.4),
            m(S::Macro1, A + POS, -0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.3),
            m(S::Macro6, sc(12, 12), 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Choir Breath",
        macros: MACROS,
        category: "Vocal",
        params: lp![
            (MASTER, 0.782), (POLY, 6.0), (VELO, 0.2),
            (A + BANK, GROWL), (A + POS, 0.2), (A + UNI, 3.0), (A + DET, 0.05), (A + LVL, 0.7),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.1), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT_I), (F1 + CUT, 700.0), (F1 + RES, 0.35), (F1 + MIX, 0.9),
            (E1 + ATK, 350.0), (E1 + DEC, 1000.0), (E1 + SUS, 0.85), (E1 + REL, 900.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_BAR), (L1 + TRIG, FREE),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 5.2),
            (CHO_ON, 1.0), (CHO_RATE, 0.4), (CHO_DEPTH, 0.5), (CHO_MIX, 0.35),
            (REV_ON, 1.0), (REV_SIZE, 0.6), (REV_DAMP, 0.4), (REV_MIX, 0.25),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.2),
            m(S::Lfo1, A + POS, 0.25),
            mb(S::Lfo2, A + FINE, 0.02),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, NOISE_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "String Pluck",
        macros: MACROS,
        category: "Strings",
        params: lp![
            (MASTER, 1.385), (POLY, 6.0), (VELO, 0.5),
            (A + POS, 0.5), (A + LVL, 0.25),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.7), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, COMB_PLUS), (F1 + CUT, 260.0), (F1 + RES, 0.85), (F1 + KEY, 1.0),
            (F2 + ON, 1.0), (F2 + TYPE, LOW12), (F2 + CUT, 500.0), (F2 + RES, 0.05), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 900.0), (E1 + SUS, 0.0), (E1 + REL, 400.0), (E1_CURVES + 1, -0.5),
            (E2 + ATK, 0.5), (E2 + DEC, 12.0), (E2 + SUS, 0.0), (E2 + REL, 10.0),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.5), (REV_MIX, 0.18),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, NOISE_LVL, 0.3),
            m(S::Velocity, F2 + CUT, 0.15),
            m(S::Macro1, A + LVL, 0.4),
            m(S::Macro2, F1 + RES, 0.1),
            m(S::Macro3, F2 + CUT, 0.55),
            m(S::Macro4, F1 + RES, 0.12),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Marimba Run",
        macros: MACROS,
        category: "Bell",
        params: lp![
            (MASTER, 1.215), (POLY, 8.0), (VELO, 0.5),
            (A + POS, 0.12), (A + LVL, 0.9),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 2.0), (B + SEMI, -2.0), (B + LVL, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 400.0), (F1 + RES, 0.1), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 260.0), (E1 + SUS, 0.0), (E1 + REL, 200.0), (E1_CURVES + 1, -0.4),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.9), (ARP_SHIFT, 5.0), (ARP_RANGE, 3.0), (ARP_RSHAPE, 15.0), (ARP_CHANCE, 0.8),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.5), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Velocity, B + LVL, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.5),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Hazy Keys",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 0.887), (POLY, 6.0), (VELO, 0.6),
            (A + POS, 0.1), (A + LVL, 0.9), (A + W1, AM), (A + W1A, 0.25),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.2), (174, 1.0), (NOISE_ROUTE, 3.0),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 450.0), (F1 + RES, 0.1), (F1 + DRV, 0.25), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 1600.0), (E1 + SUS, 0.3), (E1 + REL, 400.0),
            (E3 + ATK, 0.5), (E3 + DEC, 250.0), (E3 + SUS, 0.0), (E3 + REL, 100.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 5.0), (L1 + TRIG, FREE),
            (PHS_ON, 1.0), (PHS_RATE, 0.3), (PHS_DEPTH, 0.5), (PHS_FB, 0.3), (PHS_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.4), (REV_DAMP, 0.6), (REV_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.3),
            m(S::Velocity, A + W1A, 0.15),
            mb(S::Lfo1, A + LVL, 0.12),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.5),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, PHS_MIX, 0.5),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Deep Sub Pluck",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.697), (MONO, 1.0), (VELO, 0.4),
            (A + BANK, SUB_HARM), (A + POS, 0.35), (A + LVL, 0.9),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, 0.0), (SUB_LVL, 0.4), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FRENCH_LP), (F1 + CUT, 140.0), (F1 + RES, 0.2), (F1 + DRV, 0.2), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 380.0), (E1 + SUS, 0.0), (E1 + REL, 80.0),
            (E2 + ATK, 0.5), (E2 + DEC, 180.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (E3 + ATK, 0.5), (E3 + DEC, 40.0), (E3 + SUS, 0.0), (E3 + REL, 30.0),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 140.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Env3, PITCH, 0.04),
            m(S::Velocity, F1 + CUT, 0.1),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, SUB_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, E1 + DEC, 0.3),
        ],
        graphs: &[],
    },
    // Techno
    FactoryPreset {
        name: "Distant Clang",
        macros: MACROS,
        category: "Bell",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.5),
            (A + BANK, FM_METAL), (A + POS, 0.9), (A + LVL, 0.9), (A + W1, RM), (A + W1A, 0.4),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + SEMI, 11.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, BAND_EQ12), (F1 + CUT, 900.0), (F1 + RES, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 500.0), (E1 + SUS, 0.0), (E1 + REL, 300.0), (E1_CURVES + 1, -0.6),
            (FLG_ON, 1.0), (FLG_RATE, 0.2), (FLG_DEPTH, 0.5), (FLG_FB, 0.6), (FLG_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.6), (REV_DAMP, 0.3), (REV_MIX, 0.3),
            (UTIL_ON, 1.0), (UTIL_LVL, 10.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Velocity, A + W1A, 0.2),
            mb(S::NoteOnRand1, B + FINE, 0.1),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, FLG_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Modular Blip",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 0.535), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.25), (A + LVL, 1.0), (A + W1, 1.0), (A + W1A, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 600.0), (F1 + RES, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 130.0), (E1 + SUS, 0.0), (E1 + REL, 40.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, FREE),
            (L2 + MODE, 3.0), (L2 + DIV, 5.0), (L2 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.5), (ARP_CHANCE, 0.7),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 1.0), (DLY_FB, 0.5), (DLY_MIX, 0.25),
            (UTIL_ON, 1.0), (UTIL_LVL, 8.0),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, PITCH, 0.12),
            m(S::Lfo2, A + W1A, 0.5),
            m(S::Lfo2, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Tunnel Drone",
        macros: MACROS,
        category: "Atmosphere",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.2),
            (A + BANK, DIGITAL), (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.06), (A + LVL, 0.7),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.2), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, REVERB_F), (F1 + CUT, 500.0), (F1 + RES, 0.5), (F1 + MIX, 0.6),
            (F2 + ON, 1.0), (F2 + TYPE, MG_LOW12), (F2 + CUT, 700.0), (F2 + RES, 0.1), (SERIES, 1.0),
            (E1 + ATK, 600.0), (E1 + SUS, 1.0), (E1 + REL, 900.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 10.0), (L1 + TRIG, FREE),
            (L2 + MODE, CHAOS_ROSSLER), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.4),
            mb(S::Lfo2, F2 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, NOISE_LVL, 0.5),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, F1 + MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Rave Stab",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 0.596), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.5), (A + UNI, 5.0), (A + DET, 0.2), (A + LVL, 0.6), (STACK_A, 4.0),
            (F1 + ON, 1.0), (F1 + TYPE, SCREAM_LP), (F1 + CUT, 800.0), (F1 + RES, 0.3), (F1 + DRV, 0.3),
            (E1 + ATK, 0.5), (E1 + DEC, 350.0), (E1 + SUS, 0.0), (E1 + REL, 200.0),
            (E2 + ATK, 0.5), (E2 + DEC, 200.0), (E2 + SUS, 0.0), (E2 + REL, 100.0),
            (DIST_ON, 1.0), (DIST_TYPE, 2.0), (DIST_DRIVE, 0.3), (DIST_MIX, 0.4),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.5), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DIST_DRIVE, 0.5),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Ghost Chord",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 1.003), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.25), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.25), (B + SEMI, 5.0), (B + LVL, 0.55),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.25), (C + SEMI, 10.0), (C + LVL, 0.5),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 400.0), (F1 + RES, 0.4), (F1 + KEY, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 300.0), (E1 + SUS, 0.0), (E1 + REL, 200.0),
            (E2 + ATK, 0.5), (E2 + DEC, 150.0), (E2 + SUS, 0.0), (E2 + REL, 100.0),
            (PHS_ON, 1.0), (PHS_RATE, 0.15), (PHS_DEPTH, 0.8), (PHS_FB, 0.6), (PHS_MIX, 0.45),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.5), (DLY_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, PHS_MIX, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_FB, 0.3),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Acid Squeal",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 1.387), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.3),
            (A + BANK, ACID_WT), (A + POS, 1.0), (A + LVL, 0.9),
            (F1 + ON, 1.0), (F1 + TYPE, ACID), (F1 + CUT, 300.0), (F1 + RES, 0.85), (F1 + DRV, 0.4), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 200.0), (E1 + SUS, 0.5), (E1 + REL, 30.0),
            (E2 + ATK, 1.0), (E2 + DEC, 120.0), (E2 + SUS, 0.0), (E2 + REL, 30.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, FREE),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 1.2), (ARP_SHIFT, 3.0), (ARP_RANGE, 4.0), (ARP_RSHAPE, 14.0), (ARP_CHANCE, 0.9),
            (DIST_ON, 1.0), (DIST_TYPE, 0.0), (DIST_DRIVE, 0.5), (DIST_MIX, 0.6),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.2),
            m(S::Lfo1, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, -0.5),
            m(S::Macro2, DIST_DRIVE, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.12),
            m(S::Macro5, E2 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Peak Time Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.987), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 25.0), (VELO, 0.3),
            (A + POS, 0.55), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.75), (B + OCT, -1.0), (B + LVL, 0.5),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 160.0), (F1 + RES, 0.25), (F1 + DRV, 0.4), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 300.0), (E1 + SUS, 0.6), (E1 + REL, 50.0),
            (E2 + ATK, 0.5), (E2 + DEC, 90.0), (E2 + SUS, 0.1), (E2 + REL, 40.0),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.4),
            (UTIL_ON, 1.0), (UTIL_LVL, 6.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 150.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 2.0), (sc(12, 12), 0.9), (sc(12, 13), 0.6),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, OTT_DEPTH, 0.5),
            m(S::Macro6, sc(12, 12), -0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bleep Seq",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.0), (A + OCT, 2.0), (A + LVL, 1.0),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 1200.0), (F1 + RES, 0.1), (F1 + KEY, 0.3),
            (E1 + ATK, 0.5), (E1 + DEC, 60.0), (E1 + SUS, 0.0), (E1 + REL, 30.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.4), (ARP_SHIFT, 12.0), (ARP_RANGE, 2.0), (ARP_RSHAPE, 4.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.45), (DLY_MIX, 0.25),
            (REV_ON, 1.0), (REV_SIZE, 0.4), (REV_DAMP, 0.5), (REV_MIX, 0.12),
            (UTIL_ON, 1.0), (UTIL_LVL, 6.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, E1 + DEC, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Rattle Perc",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.9), (POLY, 4.0), (VELO, 0.5),
            (A + POS, 0.75), (A + LVL, 0.3),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.8), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, COMB_PLUS), (F1 + CUT, 600.0), (F1 + RES, 0.6), (F1 + KEY, 0.8),
            (F2 + ON, 1.0), (F2 + TYPE, HP12), (F2 + CUT, 250.0), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 260.0), (E1 + SUS, 0.0), (E1 + REL, 120.0), (E1_CURVES + 1, -0.5),
            (L1 + MODE, 3.0), (L1 + DIV, 9.0), (L1 + TRIG, FREE),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 1.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (UTIL_ON, 1.0), (UTIL_LVL, 8.0),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, F1 + CUT, 0.1),
            m(S::Velocity, NOISE_LVL, 0.2),
            m(S::Macro1, A + LVL, 0.5),
            m(S::Macro2, E1 + DEC, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.3),
            m(S::Macro5, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Saw Throb",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.570), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 2.0), (A + DET, 0.04), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.4), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, EXP_MM), (F1 + CUT, 200.0), (F1 + RES, 0.4), (F1 + DRV, 0.3), (F1 + KEY, 0.4),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 60.0),
            (L1 + SHAPE, 8.0), (L1 + DIV, 6.0), (L1 + TRIG, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.35),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    // Future House
    FactoryPreset {
        name: "Slap House Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.764), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.4),
            (A + POS, 0.75), (A + LVL, 0.8), (A + W1, PWM), (A + W1A, 0.15),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT2), (F1 + CUT, 450.0), (F1 + RES, 0.3), (F1 + MIX, 0.7),
            (F2 + ON, 1.0), (F2 + TYPE, LP24), (F2 + CUT, 300.0), (F2 + RES, 0.2), (F2 + KEY, 0.5), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 300.0), (E1 + SUS, 0.3), (E1 + REL, 50.0),
            (E2 + ATK, 0.5), (E2 + DEC, 110.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E3 + ATK, 0.5), (E3 + DEC, 45.0), (E3 + SUS, 0.0), (E3 + REL, 30.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F2 + CUT, 0.4),
            m(S::Env2, F1 + CUT, 0.2),
            m(S::Env3, PITCH, 0.05),
            m(S::Macro1, A + POS, -0.3),
            m(S::Macro2, F1 + MIX, 0.3),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bright Saw Stab",
        macros: MACROS,
        category: "Chord",
        params: lp![
            (MASTER, 1.295), (POLY, 4.0), (VELO, 0.4),
            (A + POS, 0.5), (A + UNI, 5.0), (A + DET, 0.12), (A + LVL, 0.55),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + SEMI, 4.0), (B + UNI, 3.0), (B + DET, 0.1), (B + LVL, 0.45),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.5), (C + SEMI, 7.0), (C + UNI, 3.0), (C + DET, 0.1), (C + LVL, 0.45),
            (F1 + ON, 1.0), (F1 + TYPE, HP12), (F1 + CUT, 120.0), (F1 + RES, 0.1),
            (F2 + ON, 1.0), (F2 + TYPE, LOW12), (F2 + CUT, 900.0), (F2 + RES, 0.15), (F2 + KEY, 0.5), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 260.0), (E1 + SUS, 0.0), (E1 + REL, 150.0),
            (E2 + ATK, 0.5), (E2 + DEC, 160.0), (E2 + SUS, 0.0), (E2 + REL, 100.0),
            (HYP_ON, 1.0), (HYP_MIX, 0.25), (DIM_SIZE, 0.4), (DIM_MIX, 0.2),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F2 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, OTT_DEPTH, 0.5),
            m(S::Macro8, DIM_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Rubber Donk",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.4),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.25), (B + OCT, -1.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 200.0), (F1 + RES, 0.5), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 220.0), (E1 + SUS, 0.0), (E1 + REL, 50.0),
            (E2 + ATK, 0.5), (E2 + DEC, 140.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (E3 + ATK, 0.5), (E3 + DEC, 60.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.5),
            m(S::Env2, F1 + CUT, 0.45),
            m(S::Env3, PITCH, -0.03),
            m(S::Macro1, B + POS, 0.5),
            m(S::Macro2, A + W1A, 0.35),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Gliss Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.677), (MONO, 1.0), (LEGATO, 0.0), (GLIDE, 180.0), (ALWAYS, 1.0), (VELO, 0.3),
            (A + POS, 0.75), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.5), (B + OCT, 1.0), (B + LVL, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, EXP_MM), (F1 + CUT, 1600.0), (F1 + RES, 0.3), (F1 + KEY, 0.6),
            (E1 + ATK, 2.0), (E1 + DEC, 500.0), (E1 + SUS, 0.7), (E1 + REL, 180.0),
            (E2 + ATK, 0.5), (E2 + DEC, 300.0), (E2 + SUS, 0.2), (E2 + REL, 100.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.18),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.5), (REV_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.3),
            m(S::PitchBend, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Metal Pluck Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 1.442), (MONO, 1.0), (VELO, 0.4),
            (A + BANK, FM_METAL), (A + POS, 0.35), (A + LVL, 0.9),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.45), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, COMBS), (F1 + CUT, 400.0), (F1 + RES, 0.5), (F1 + MIX, 0.5), (F1 + KEY, 1.0),
            (F2 + ON, 1.0), (F2 + TYPE, LP24), (F2 + CUT, 400.0), (F2 + RES, 0.2), (SERIES, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 280.0), (E1 + SUS, 0.0), (E1 + REL, 60.0),
            (E2 + ATK, 0.5), (E2 + DEC, 160.0), (E2 + SUS, 0.0), (E2 + REL, 40.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F2 + CUT, 0.4),
            m(S::Env2, A + POS, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, F1 + MIX, 0.4),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, F1 + RES, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Chop Vox",
        macros: MACROS,
        category: "Vocal",
        params: lp![
            (MASTER, 0.641), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 2.0), (A + DET, 0.04), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.35), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT3), (F1 + CUT, 600.0), (F1 + RES, 0.45), (F1 + MIX, 0.85),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 80.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, 1.0),
            (L2 + SHAPE, 7.0), (L2 + DIV, 7.0), (L2 + TRIG, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Lfo2, A + LVL, -0.4),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Laser Bass",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.418), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 30.0), (VELO, 0.3),
            (A + BANK, GROWL), (A + POS, 0.2), (A + LVL, 0.8), (A + W1, 6.0), (A + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 300.0), (F1 + RES, 0.35), (F1 + KEY, 0.4),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 60.0),
            (L1 + SHAPE, 9.0), (L1 + DIV, 7.0), (L1 + TRIG, 1.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.5),
            m(S::Lfo1, F1 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    // Psytrance
    FactoryPreset {
        name: "Night Roll",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.2),
            (A + BANK, FM_METAL), (A + POS, 0.2), (A + LVL, 1.0),
            (SUB + ON, 1.0), (SUB_SHAPE, 0.0), (SUB_OCT, 0.0), (SUB_LVL, 0.6), (SUB_ROUTE, R_F1),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 120.0), (F1 + RES, 0.3), (F1 + DRV, 0.3), (F1 + KEY, 1.0),
            (E1 + ATK, 0.5), (E1 + DEC, 100.0), (E1 + SUS, 0.0), (E1 + REL, 15.0),
            (E2 + ATK, 0.5), (E2 + DEC, 50.0), (E2 + SUS, 0.0), (E2 + REL, 15.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 4.0), (ARP_GATE, 0.55),
            (UTIL_ON, 1.0), (UTIL_LVL, 9.5), (UTIL_MONO, 1.0), (UTIL_MONO_F, 200.0),
            (sc(12, 0), 2.0), (sc(12, 7), 2.0), (sc(12, 2), -1.0), (sc(12, 10), 2.0), (sc(12, 11), 0.0), (sc(12, 12), 1.0), (sc(12, 13), 0.22),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Env2, A + POS, 0.3),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, F1 + DRV, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.2),
            m(S::Macro6, sc(12, 12), -0.6),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Forest Twitter",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.0), (A + OCT, 2.0), (A + LVL, 1.0), (A + W1, FM), (A + W1A, 0.2),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 3.0), (B + SEMI, 3.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, HP12), (F1 + CUT, 300.0), (F1 + RES, 0.2),
            (E1 + ATK, 0.5), (E1 + DEC, 50.0), (E1 + SUS, 0.0), (E1 + REL, 30.0),
            (E3 + ATK, 0.5), (E3 + DEC, 40.0), (E3 + SUS, 0.0), (E3 + REL, 20.0),
            (ARP_ON, 1.0), (ARP_SHAPE, 0.0), (ARP_RATE, 5.0), (ARP_GATE, 0.5), (ARP_SHIFT, 7.0), (ARP_RANGE, 3.0), (ARP_RSHAPE, 14.0), (ARP_CHANCE, 0.5),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.5), (DLY_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.3), (REV_MIX, 0.2),
            (UTIL_ON, 1.0), (UTIL_LVL, 5.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.15),
            m(S::Env3, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.4),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Acid Spiral",
        macros: MACROS,
        category: "Sequence",
        params: lp![
            (MASTER, 1.010), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 80.0), (VELO, 0.3),
            (A + BANK, ACID_WT), (A + POS, 0.0), (A + LVL, 1.0),
            (F1 + ON, 1.0), (F1 + TYPE, ACID), (F1 + CUT, 250.0), (F1 + RES, 0.8), (F1 + DRV, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (L1 + SHAPE, 9.0), (L1 + DIV, 6.0), (L1 + TRIG, 1.0),
            (L2 + SHAPE, SINE_SHAPE), (L2 + DIV, 1.0), (L2 + TRIG, FREE),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.45), (DLY_MIX, 0.22),
            (PHS_ON, 1.0), (PHS_RATE, 0.25), (PHS_DEPTH, 0.6), (PHS_FB, 0.4), (PHS_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.35),
            m(S::Lfo2, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.5),
            m(S::Macro2, F1 + DRV, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.15),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, PHS_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Psy Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.426), (POLY, 6.0), (VELO, 0.4),
            (A + BANK, DIGITAL), (A + POS, 0.6), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.8),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 500.0), (F1 + RES, 0.35), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 180.0), (E1 + SUS, 0.0), (E1 + REL, 100.0),
            (E2 + ATK, 0.5), (E2 + DEC, 90.0), (E2 + SUS, 0.0), (E2 + REL, 60.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.4), (DLY_MIX, 0.25),
            (REV_ON, 1.0), (REV_SIZE, 0.35), (REV_DAMP, 0.5), (REV_MIX, 0.12),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.45),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, E2 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Downlifter",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.464), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.5), (A + OCT, 1.0), (A + UNI, 4.0), (A + DET, 0.15), (A + LVL, 0.7),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.3), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 400.0), (F1 + RES, 0.4), (F1 + KEY, 0.0),
            (E1 + ATK, 5.0), (E1 + DEC, 2500.0), (E1 + SUS, 0.0), (E1 + REL, 300.0),
            (E3 + ATK, 0.5), (E3 + DEC, 2000.0), (E3 + SUS, 0.0), (E3 + REL, 300.0),
            (FLG_ON, 1.0), (FLG_RATE, 0.4), (FLG_DEPTH, 0.6), (FLG_FB, 0.5), (FLG_MIX, 0.35),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.3), (REV_MIX, 0.22),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.4),
            m(S::Env3, F1 + CUT, 0.4),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, NOISE_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, FLG_MIX, 0.5),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Hollow Gate Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.972), (POLY, 6.0), (VELO, 0.2),
            (A + BANK, GROWL), (A + POS, 0.6), (A + UNI, 4.0), (A + DET, 0.1), (A + LVL, 0.7),
            (F1 + ON, 1.0), (F1 + TYPE, FORMANT2), (F1 + CUT, 800.0), (F1 + RES, 0.3), (F1 + MIX, 0.8),
            (E1 + ATK, 20.0), (E1 + SUS, 1.0), (E1 + REL, 300.0),
            (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (L2 + SHAPE, SINE_SHAPE), (L2 + DIV, DIV_BAR), (L2 + TRIG, FREE),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.18),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + LVL, -0.6),
            m(S::Lfo2, F1 + CUT, 0.3),
            m(S::Lfo2, A + POS, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.07),
        ],
        graphs: &[(0, GATE_8)],
    },
    FactoryPreset {
        name: "Fizz Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 7.0), (A + DET, 0.18), (A + LVL, 0.6),
            (F1 + ON, 1.0), (F1 + TYPE, SCREAM_BP), (F1 + CUT, 1200.0), (F1 + RES, 0.3), (F1 + MIX, 0.6),
            (F2 + ON, 1.0), (F2 + TYPE, HP12), (F2 + CUT, 180.0), (SERIES, 1.0),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 200.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, 3.0), (L1 + TRIG, FREE),
            (FLG_ON, 1.0), (FLG_RATE, 0.3), (FLG_DEPTH, 0.5), (FLG_FB, 0.6), (FLG_MIX, 0.4),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (UTIL_ON, 1.0), (UTIL_LVL, 5.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, F1 + CUT, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, FLG_MIX, 0.5),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    // Bass
    FactoryPreset {
        name: "Wide Reese Grind",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.492), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 90.0), (VELO, 0.3),
            (A + BANK, REESE), (A + POS, 0.6), (A + UNI, 5.0), (A + DET, 0.16), (A + SPREAD, 0.8), (A + LVL, 0.7),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, MG_DIRTY), (F1 + CUT, 300.0), (F1 + RES, 0.2), (F1 + DRV, 0.5),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 120.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_BAR), (L1 + TRIG, FREE),
            (DIST_ON, 1.0), (DIST_TYPE, 0.0), (DIST_DRIVE, 0.4), (DIST_MIX, 0.5),
            (PHS_ON, 1.0), (PHS_RATE, 0.2), (PHS_DEPTH, 0.7), (PHS_FB, 0.5), (PHS_MIX, 0.35),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 120.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.3),
            m(S::Lfo1, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DIST_DRIVE, 0.5),
            m(S::Macro6, PHS_MIX, 0.5),
            m(S::Macro8, A + SPREAD, 0.2),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Hollow Sub",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.950), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.25),
            (A + POS, 0.32), (A + LVL, 0.9),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.95), (174, 1.0), (NOISE_ROUTE, 3.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 180.0), (F1 + RES, 0.15), (F1 + DRV, 0.3), (F1 + KEY, 0.8),
            (E1 + ATK, 2.0), (E1 + DEC, 300.0), (E1 + SUS, 0.7), (E1 + REL, 80.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.3),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 200.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.06),
            m(S::Macro1, A + POS, -0.25),
            m(S::Macro2, F1 + DRV, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Snarl Growl",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.474), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + BANK, BRUTAL), (A + POS, 0.5), (A + LVL, 0.8), (A + W1, 15.0), (A + W1A, 0.2),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, SCREAM_LP), (F1 + CUT, 400.0), (F1 + RES, 0.4), (F1 + DRV, 0.3),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (L1 + DIV, 5.0), (L1 + TRIG, 1.0),
            (OTT_ON, 1.0), (OTT_DEPTH, 0.4),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.35),
            m(S::Lfo1, A + W1A, 0.3),
            m(S::Lfo1, F1 + CUT, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, OTT_DEPTH, 0.5),
            m(S::Macro7, L1 + RATE, 0.0675),
        ],
        graphs: &[(0, GROWL_BUMPS)],
    },
    FactoryPreset {
        name: "Rubber 808",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.527), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 120.0), (ALWAYS, 1.0), (VELO, 0.3),
            (A + POS, 0.0), (A + LVL, 1.0), (A + W1, 31.0), (A + W1A, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 250.0), (F1 + RES, 0.0), (F1 + DRV, 0.4), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + DEC, 1800.0), (E1 + SUS, 0.2), (E1 + REL, 300.0),
            (E3 + ATK, 0.5), (E3 + DEC, 70.0), (E3 + SUS, 0.0), (E3 + REL, 40.0),
            (DIST_ON, 1.0), (DIST_TYPE, 1.0), (DIST_DRIVE, 0.3), (DIST_MIX, 0.5),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.1),
            m(S::Velocity, A + W1A, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DIST_DRIVE, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Tape Sub",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.410), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.3),
            (A + BANK, SUB_HARM), (A + POS, 0.5), (A + LVL, 0.9), (A + W1, 31.0), (A + W1A, 0.4),
            (F1 + ON, 1.0), (F1 + TYPE, GERMAN_LP), (F1 + CUT, 220.0), (F1 + RES, 0.15), (F1 + DRV, 0.25), (F1 + KEY, 0.6),
            (E1 + ATK, 2.0), (E1 + DEC, 900.0), (E1 + SUS, 0.6), (E1 + REL, 90.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_2BAR), (L1 + TRIG, FREE),
            (UTIL_ON, 1.0), (UTIL_MONO, 1.0), (UTIL_MONO_F, 180.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.25),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Neuro Sweep",
        macros: MACROS,
        category: "Bass",
        params: lp![
            (MASTER, 0.369), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 80.0), (VELO, 0.3),
            (A + BANK, FM_METAL), (A + POS, 0.1), (A + UNI, 2.0), (A + DET, 0.05), (A + LVL, 0.8),
            (SUB + ON, 1.0), (SUB_OCT, -1.0), (SUB_LVL, 0.5), (SUB_ROUTE, R_DIRECT),
            (F1 + ON, 1.0), (F1 + TYPE, CMB_HL), (F1 + CUT, 300.0), (F1 + RES, 0.4), (F1 + MIX, 0.5), (F1 + KEY, 1.0),
            (F2 + ON, 1.0), (F2 + TYPE, LP24), (F2 + CUT, 600.0), (F2 + RES, 0.2), (SERIES, 1.0),
            (E1 + ATK, 2.0), (E1 + SUS, 1.0), (E1 + REL, 100.0),
            (E2 + ATK, 600.0), (E2 + DEC, 600.0), (E2 + SUS, 0.3), (E2 + REL, 200.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, A + POS, 0.7),
            m(S::Env2, F2 + CUT, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, F1 + MIX, 0.4),
            m(S::Macro3, F2 + CUT, 0.4),
            m(S::Macro4, F2 + RES, 0.5),
            m(S::Macro5, F1 + RES, 0.3),
            m(S::Macro8, A + SPREAD, 0.3),
        ],
        graphs: &[],
    },
    // Keys
    FactoryPreset {
        name: "Glass EP",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 0.689), (POLY, 8.0), (VELO, 0.7),
            (A + POS, 0.0), (A + LVL, 0.9), (A + W1, FM),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 3.0), (B + SEMI, 2.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.0), (C + LVL, 0.4),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 900.0), (F1 + RES, 0.05), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 1800.0), (E1 + SUS, 0.15), (E1 + REL, 500.0), (E1_CURVES + 1, -0.4),
            (E3 + ATK, 0.5), (E3 + DEC, 300.0), (E3 + SUS, 0.0), (E3 + REL, 200.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 3.5),
            (CHO_ON, 1.0), (CHO_RATE, 0.5), (CHO_DEPTH, 0.4), (CHO_MIX, 0.25),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.5), (REV_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.15),
            ma(S::Env3, S::Velocity, A + W1A, 0.15),
            mb(S::Lfo1, A + LVL, 0.06),
            m(S::Macro1, C + LVL, 0.5),
            m(S::Macro2, A + W1A, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Drawbar Organ",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 0.640), (POLY, 8.0), (VELO, 0.1),
            (A + POS, 0.0), (A + LVL, 0.7),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 0.55),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.0), (C + OCT, 1.0), (C + SEMI, 7.0), (C + LVL, 0.35),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.3), (174, 1.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 800.0), (F1 + RES, 0.05), (F1 + DRV, 0.2), (F1 + KEY, 0.5),
            (E1 + ATK, 3.0), (E1 + SUS, 1.0), (E1 + REL, 60.0),
            (CHO_ON, 1.0), (CHO_RATE, 6.0), (CHO_DEPTH, 0.3), (CHO_MIX, 0.4),
            (REV_ON, 1.0), (REV_SIZE, 0.35), (REV_DAMP, 0.5), (REV_MIX, 0.12),
            (M3, 0.4),
        ],
        mods: &[
            m(S::ModWheel, CHO_RATE, -0.5),
            m(S::Macro1, C + LVL, 0.5),
            m(S::Macro2, B + LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, CHO_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Toy Bell",
        macros: MACROS,
        category: "Keys",
        params: lp![
            (MASTER, 0.775), (POLY, 8.0), (VELO, 0.6),
            (A + POS, 0.0), (A + OCT, 1.0), (A + LVL, 0.9), (A + W1, FM), (A + W1A, 0.1),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 2.0), (B + SEMI, 9.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 1200.0), (F1 + RES, 0.1), (F1 + KEY, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 1200.0), (E1 + SUS, 0.0), (E1 + REL, 600.0), (E1_CURVES + 1, -0.6),
            (E3 + ATK, 0.5), (E3 + DEC, 600.0), (E3 + SUS, 0.0), (E3 + REL, 300.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.3), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.25),
            m(S::Velocity, A + W1A, 0.1),
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, A + W1A, 0.35),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    // Pad
    FactoryPreset {
        name: "Warm Analog Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.977), (POLY, 8.0), (VELO, 0.2),
            (A + BANK, ANALOG), (A + POS, 0.4), (A + UNI, 4.0), (A + DET, 0.1), (A + LVL, 0.6),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.75), (B + FINE, 7.0), (B + UNI, 3.0), (B + DET, 0.08), (B + LVL, 0.4), (B + W1, PWM), (B + W1A, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 500.0), (F1 + RES, 0.15), (F1 + KEY, 0.4),
            (E1 + ATK, 200.0), (E1 + DEC, 1500.0), (E1 + SUS, 0.85), (E1 + REL, 1500.0),
            (E2 + ATK, 800.0), (E2 + DEC, 2000.0), (E2 + SUS, 0.5), (E2 + REL, 1500.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, FREE), (L1 + SYNC, 0.0), (L1 + RATE, 0.4),
            (CHO_ON, 1.0), (CHO_RATE, 0.3), (CHO_DEPTH, 0.5), (CHO_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.6), (REV_DAMP, 0.5), (REV_MIX, 0.25),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.2),
            m(S::Lfo1, B + W1A, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, CHO_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Shimmer Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.652), (POLY, 8.0), (VELO, 0.2),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.08), (A + LVL, 0.5),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.25), (B + OCT, 1.0), (B + UNI, 3.0), (B + DET, 0.06), (B + LVL, 0.4),
            (C + ON, 1.0), (C + ROUTE, R_F1), (C + POS, 0.0), (C + OCT, 2.0), (C + LVL, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 900.0), (F1 + RES, 0.1), (F1 + KEY, 0.4),
            (E1 + ATK, 200.0), (E1 + DEC, 1500.0), (E1 + SUS, 0.8), (E1 + REL, 1800.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + DIV, DIV_2BAR), (L1 + TRIG, FREE),
            (HYP_ON, 1.0), (HYP_MIX, 0.3), (DIM_SIZE, 0.6), (DIM_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.75), (REV_DAMP, 0.2), (REV_MIX, 0.32),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, C + LVL, 0.3),
            m(S::Lfo1, A + POS, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, C + LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro8, DIM_MIX, 0.5),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Grain Cloud",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 1.376), (POLY, 8.0), (VELO, 0.2),
            (A + BANK, DIGITAL), (A + POS, 0.3), (A + UNI, 3.0), (A + DET, 0.05), (A + LVL, 0.4),
            (NOISE + ON, 1.0), (NOISE_TYPE, 2.0), (NOISE_LVL, 0.5), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, RESONATOR), (F1 + CUT, 400.0), (F1 + RES, 0.6), (F1 + MIX, 0.7), (F1 + KEY, 1.0),
            (E1 + ATK, 200.0), (E1 + DEC, 1500.0), (E1 + SUS, 0.8), (E1 + REL, 1500.0),
            (L1 + MODE, 3.0), (L1 + DIV, 7.0), (L1 + TRIG, FREE),
            (L2 + SHAPE, SINE_SHAPE), (L2 + TRIG, FREE), (L2 + SYNC, 0.0), (L2 + RATE, 0.15),
            (REV_ON, 1.0), (REV_SIZE, 0.7), (REV_DAMP, 0.4), (REV_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Lfo1, A + POS, 0.3),
            m(S::Lfo2, F1 + MIX, 0.2),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, NOISE_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.3),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Slow Sweep Pad",
        macros: MACROS,
        category: "Pad",
        params: lp![
            (MASTER, 0.633), (POLY, 8.0), (VELO, 0.2),
            (A + POS, 0.5), (A + UNI, 6.0), (A + DET, 0.14), (A + LVL, 0.6),
            (F1 + ON, 1.0), (F1 + TYPE, PZ_SVF), (F1 + CUT, 250.0), (F1 + RES, 0.4), (F1 + KEY, 0.3),
            (E1 + ATK, 150.0), (E1 + DEC, 2000.0), (E1 + SUS, 0.9), (E1 + REL, 1500.0),
            (E2 + ATK, 2500.0), (E2 + DEC, 2000.0), (E2 + SUS, 0.6), (E2 + REL, 1500.0),
            (PHS_ON, 1.0), (PHS_RATE, 0.1), (PHS_DEPTH, 0.6), (PHS_FB, 0.4), (PHS_MIX, 0.3),
            (REV_ON, 1.0), (REV_SIZE, 0.65), (REV_DAMP, 0.5), (REV_MIX, 0.25),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, PHS_MIX, 0.5),
        ],
        graphs: &[],
    },
    // Lead
    FactoryPreset {
        name: "Square Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.698), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 60.0), (VELO, 0.3),
            (A + POS, 0.75), (A + LVL, 0.8),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.75), (B + FINE, 8.0), (B + LVL, 0.5),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 900.0), (F1 + RES, 0.2), (F1 + KEY, 0.6),
            (E1 + ATK, 2.0), (E1 + DEC, 400.0), (E1 + SUS, 0.8), (E1 + REL, 120.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, 1.0), (L1 + SYNC, 0.0), (L1 + RATE, 5.5), (L1 + 8, 300.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, PITCH, 0.004),
            m(S::ModWheel, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, 0.25),
            m(S::Macro2, B + FINE, 0.1),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Sync Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.612), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 50.0), (VELO, 0.3),
            (A + POS, 0.5), (A + UNI, 2.0), (A + DET, 0.04), (A + LVL, 0.8), (A + W1, 1.0), (A + W1A, 0.2),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 1500.0), (F1 + RES, 0.15), (F1 + KEY, 0.5),
            (E1 + ATK, 1.0), (E1 + SUS, 1.0), (E1 + REL, 150.0),
            (E2 + ATK, 0.5), (E2 + DEC, 400.0), (E2 + SUS, 0.2), (E2 + REL, 100.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 2.0), (DLY_DIV_R, 3.0), (DLY_FB, 0.3), (DLY_MIX, 0.15),
            (REV_ON, 1.0), (REV_SIZE, 0.4), (REV_DAMP, 0.5), (REV_MIX, 0.12),
            (M3, 0.3),
        ],
        mods: &[
            m(S::Env2, A + W1A, 0.5),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Whistle Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.491), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 90.0), (VELO, 0.3),
            (A + POS, 0.0), (A + OCT, 1.0), (A + LVL, 0.9),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.08), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 700.0), (F1 + RES, 0.3), (F1 + KEY, 1.0),
            (E1 + ATK, 40.0), (E1 + SUS, 1.0), (E1 + REL, 200.0),
            (L1 + SHAPE, SINE_SHAPE), (L1 + TRIG, 1.0), (L1 + SYNC, 0.0), (L1 + RATE, 6.0), (L1 + 8, 250.0), (L1 + 9, 500.0),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, PITCH, 0.006),
            m(S::Macro1, A + POS, 0.2),
            m(S::Macro2, NOISE_LVL, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Brass Lead",
        macros: MACROS,
        category: "Lead",
        params: lp![
            (MASTER, 0.528), (MONO, 1.0), (LEGATO, 1.0), (GLIDE, 40.0), (VELO, 0.4),
            (A + BANK, ANALOG), (A + POS, 0.6), (A + UNI, 3.0), (A + DET, 0.07), (A + LVL, 0.8),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LADDER), (F1 + CUT, 300.0), (F1 + RES, 0.15), (F1 + DRV, 0.3), (F1 + KEY, 0.6),
            (E1 + ATK, 15.0), (E1 + DEC, 600.0), (E1 + SUS, 0.8), (E1 + REL, 150.0),
            (E2 + ATK, 60.0), (E2 + DEC, 400.0), (E2 + SUS, 0.4), (E2 + REL, 150.0),
            (REV_ON, 1.0), (REV_SIZE, 0.45), (REV_DAMP, 0.5), (REV_MIX, 0.15),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, F1 + DRV, 0.5),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    // Pluck
    FactoryPreset {
        name: "Harp Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 0.9), (POLY, 8.0), (VELO, 0.5),
            (A + POS, 0.25), (A + LVL, 0.9),
            (B + ON, 1.0), (B + ROUTE, R_F1), (B + POS, 0.0), (B + OCT, 1.0), (B + LVL, 0.3),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 400.0), (F1 + RES, 0.1), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 1200.0), (E1 + SUS, 0.0), (E1 + REL, 500.0), (E1_CURVES + 1, -0.5),
            (E2 + ATK, 0.5), (E2 + DEC, 400.0), (E2 + SUS, 0.0), (E2 + REL, 200.0),
            (REV_ON, 1.0), (REV_SIZE, 0.6), (REV_DAMP, 0.4), (REV_MIX, 0.22),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.35),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, B + LVL, 0.5),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Bell Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.420), (POLY, 8.0), (VELO, 0.5),
            (A + POS, 0.0), (A + LVL, 0.9), (A + W1, RM), (A + W1A, 0.3),
            (B + ON, 1.0), (B + POS, 0.0), (B + OCT, 1.0), (B + SEMI, 4.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (F1 + ON, 1.0), (F1 + TYPE, LOW12), (F1 + CUT, 400.0), (F1 + RES, 0.1), (F1 + KEY, 0.5),
            (E1 + ATK, 0.5), (E1 + DEC, 500.0), (E1 + SUS, 0.0), (E1 + REL, 300.0), (E1_CURVES + 1, -0.5),
            (E3 + ATK, 0.5), (E3 + DEC, 150.0), (E3 + SUS, 0.0), (E3 + REL, 100.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.35), (DLY_MIX, 0.18),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, A + W1A, 0.3),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + W1A, 0.4),
            m(S::Macro3, F1 + CUT, 0.5),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Snap Pluck",
        macros: MACROS,
        category: "Pluck",
        params: lp![
            (MASTER, 1.376), (POLY, 8.0), (VELO, 0.5),
            (A + POS, 0.5), (A + UNI, 3.0), (A + DET, 0.06), (A + LVL, 0.8),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 250.0), (F1 + RES, 0.35), (F1 + KEY, 0.6),
            (E1 + ATK, 0.5), (E1 + DEC, 160.0), (E1 + SUS, 0.0), (E1 + REL, 120.0),
            (E2 + ATK, 0.5), (E2 + DEC, 70.0), (E2 + SUS, 0.0), (E2 + REL, 50.0),
            (REV_ON, 1.0), (REV_SIZE, 0.3), (REV_DAMP, 0.5), (REV_MIX, 0.1),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env2, F1 + CUT, 0.5),
            m(S::Velocity, F1 + CUT, 0.15),
            m(S::Macro1, A + POS, 0.3),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E2 + DEC, 0.3),
            m(S::Macro8, A + SPREAD, 0.3),
        ],
        graphs: &[],
    },
    // FX
    FactoryPreset {
        name: "Rise Sweep",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.9), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.5), (A + UNI, 6.0), (A + DET, 0.2), (A + LVL, 0.5),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.4), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, HP12), (F1 + CUT, 200.0), (F1 + RES, 0.4),
            (E1 + ATK, 250.0), (E1 + SUS, 1.0), (E1 + REL, 500.0),
            (E3 + ATK, 3000.0), (E3 + SUS, 1.0), (E3 + REL, 500.0),
            (FLG_ON, 1.0), (FLG_RATE, 0.3), (FLG_DEPTH, 0.6), (FLG_FB, 0.6), (FLG_MIX, 0.35),
            (REV_ON, 1.0), (REV_SIZE, 0.55), (REV_DAMP, 0.3), (REV_MIX, 0.25),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, F1 + CUT, 0.4),
            m(S::Env3, PITCH, 0.25),
            m(S::Macro1, A + LVL, 0.4),
            m(S::Macro2, A + DET, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, FLG_MIX, 0.5),
            m(S::Macro6, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Impact Boom",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.700), (MONO, 1.0), (VELO, 0.3),
            (A + POS, 0.0), (A + LVL, 1.0),
            (NOISE + ON, 1.0), (NOISE_TYPE, 1.0), (NOISE_LVL, 0.5), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW24), (F1 + CUT, 300.0), (F1 + RES, 0.1), (F1 + DRV, 0.4),
            (E1 + ATK, 0.5), (E1 + DEC, 1200.0), (E1 + SUS, 0.0), (E1 + REL, 400.0), (E1_CURVES + 1, -0.5),
            (E2 + ATK, 0.5), (E2 + DEC, 400.0), (E2 + SUS, 0.0), (E2 + REL, 200.0),
            (E3 + ATK, 0.5), (E3 + DEC, 600.0), (E3 + SUS, 0.0), (E3 + REL, 200.0),
            (DIST_ON, 1.0), (DIST_TYPE, 0.0), (DIST_DRIVE, 0.4), (DIST_MIX, 0.5),
            (REV_ON, 1.0), (REV_SIZE, 0.7), (REV_DAMP, 0.6), (REV_MIX, 0.3),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.3),
            m(S::Env2, F1 + CUT, 0.4),
            m(S::Macro1, NOISE_LVL, 0.4),
            m(S::Macro2, DIST_DRIVE, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Siren",
        macros: MACROS,
        category: "FX",
        params: lp![
            (MASTER, 0.352), (MONO, 1.0), (VELO, 0.2),
            (A + POS, 0.75), (A + LVL, 0.8),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 800.0), (F1 + RES, 0.3), (F1 + KEY, 0.5),
            (E1 + ATK, 5.0), (E1 + SUS, 1.0), (E1 + REL, 300.0),
            (L1 + SHAPE, 0.0), (L1 + DIV, DIV_HALF), (L1 + TRIG, 1.0),
            (DLY_ON, 1.0), (DLY_SYNC, 1.0), (DLY_DIV_L, 3.0), (DLY_DIV_R, 2.0), (DLY_FB, 0.4), (DLY_MIX, 0.25),
            (REV_ON, 1.0), (REV_SIZE, 0.5), (REV_DAMP, 0.4), (REV_MIX, 0.2),
            (M3, 0.4),
        ],
        mods: &[
            mb(S::Lfo1, PITCH, 0.15),
            m(S::Lfo1, F1 + CUT, 0.2),
            m(S::Macro1, A + POS, -0.4),
            m(S::Macro2, DLY_FB, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.5),
            m(S::Macro5, DLY_MIX, 0.4),
            m(S::Macro7, L1 + RATE, 0.1),
        ],
        graphs: &[],
    },
    // Drums
    FactoryPreset {
        name: "Synth Kick",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.9), (POLY, 2.0), (VELO, 0.4),
            (A + POS, 0.0), (A + OCT, -1.0), (A + LVL, 1.0), (A + W1, 21.0), (A + W1A, 0.2),
            (NOISE + ON, 1.0), (NOISE_TYPE, 3.0), (NOISE_LVL, 0.3), (174, 1.0), (NOISE_ROUTE, 3.0),
            (F1 + ON, 1.0), (F1 + TYPE, MG_LOW12), (F1 + CUT, 500.0), (F1 + RES, 0.0), (F1 + KEY, 0.0),
            (E1 + ATK, 0.5), (E1 + DEC, 380.0), (E1 + SUS, 0.0), (E1 + REL, 100.0), (E1_CURVES + 1, -0.3),
            (E3 + ATK, 0.5), (E3 + DEC, 45.0), (E3 + SUS, 0.0), (E3 + REL, 30.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.6),
            m(S::Velocity, NOISE_LVL, 0.3),
            m(S::Macro1, A + W1A, 0.5),
            m(S::Macro2, E3 + DEC, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, E1 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Synth Snare",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.9), (POLY, 2.0), (VELO, 0.4),
            (A + POS, 0.25), (A + OCT, 1.0), (A + LVL, 0.6),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.8), (174, 0.0), (NOISE_ROUTE, 1.0),
            (F1 + ON, 1.0), (F1 + TYPE, LP24), (F1 + CUT, 900.0), (F1 + RES, 0.1), (F1 + KEY, 0.0),
            (F2 + ON, 1.0), (F2 + TYPE, BP12), (F2 + CUT, 2500.0), (F2 + RES, 0.2),
            (E1 + ATK, 0.5), (E1 + DEC, 200.0), (E1 + SUS, 0.0), (E1 + REL, 120.0), (E1_CURVES + 1, -0.5),
            (E3 + ATK, 0.5), (E3 + DEC, 30.0), (E3 + SUS, 0.0), (E3 + REL, 20.0),
            (REV_ON, 1.0), (REV_SIZE, 0.35), (REV_DAMP, 0.5), (REV_MIX, 0.15),
            (UTIL_ON, 1.0), (UTIL_LVL, 7.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Env3, PITCH, 0.15),
            m(S::Velocity, NOISE_LVL, 0.2),
            m(S::Macro1, A + LVL, 0.4),
            m(S::Macro2, F2 + CUT, 0.3),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
            m(S::Macro5, REV_MIX, 0.4),
            m(S::Macro6, E1 + DEC, 0.3),
        ],
        graphs: &[],
    },
    FactoryPreset {
        name: "Metal Hat",
        macros: MACROS,
        category: "Drum",
        params: lp![
            (MASTER, 0.95), (POLY, 4.0), (VELO, 0.4),
            (A + BANK, FM_METAL), (A + POS, 1.0), (A + OCT, 3.0), (A + LVL, 0.3), (A + W1, RM), (A + W1A, 0.5),
            (B + ON, 1.0), (B + POS, 0.75), (B + OCT, 3.0), (B + SEMI, 7.0), (B + FINE, 40.0), (B + LVL, 1.0), (B + ROUTE, R_NONE),
            (NOISE + ON, 1.0), (NOISE_TYPE, 0.0), (NOISE_LVL, 0.6), (174, 0.0), (NOISE_ROUTE, 0.0),
            (F1 + ON, 1.0), (F1 + TYPE, HP12), (F1 + CUT, 2500.0), (F1 + RES, 0.2), (F1 + KEY, 0.0),
            (E1 + ATK, 0.5), (E1 + DEC, 220.0), (E1 + SUS, 0.0), (E1 + REL, 50.0), (E1_CURVES + 1, -0.5),
            (UTIL_ON, 1.0), (UTIL_LVL, 12.0),
            (M3, 0.4),
        ],
        mods: &[
            m(S::Velocity, NOISE_LVL, 0.2),
            mb(S::NoteOnRand1, F1 + CUT, 0.03),
            m(S::Macro1, A + LVL, 0.5),
            m(S::Macro2, E1 + DEC, 0.4),
            m(S::Macro3, F1 + CUT, 0.4),
            m(S::Macro4, F1 + RES, 0.4),
        ],
        graphs: &[],
    },
];

const CMB_HL: f32 = 49.0;
const GERMAN_LP: f32 = 63.0;
const COMB_PLUS: f32 = 8.0;
const BAND_EQ12: f32 = 54.0;
const COMBS: f32 = 59.0;
const ALLPASSES: f32 = 60.0;
const REVERB_F: f32 = 61.0;
const FRENCH_LP: f32 = 62.0;
const SCREAM_BP: f32 = 72.0;
const SCREAM_LP: f32 = 85.0;
const RM: f32 = 14.0;
const HYP_ON: u32 = 275;
const HYP_MIX: u32 = 276;
const DIM_SIZE: u32 = 278;
const DIM_MIX: u32 = 279;
const GATE_8: &[(f32, f32, f32)] = &[(0.0, 1.0, 0.0), (0.3, 1.0, 0.0), (0.35, 0.0, 0.0), (0.5, 0.0, 0.0), (0.5, 1.0, 0.0), (0.8, 1.0, 0.0), (0.85, 0.0, 0.0), (1.0, 0.0, 0.0)];
const MG_LADDER: f32 = 76.0;
const EMS_LADDER: f32 = 77.0;
const MG_DIRTY: f32 = 78.0;
const PZ_SVF: f32 = 79.0;
const COMB2: f32 = 80.0;
const EXP_MM: f32 = 81.0;
const EXP_BPF: f32 = 82.0;
const ACID_LADDER: f32 = 83.0;
const FORMANT_I: f32 = 84.0;
const RING_MOD_I: f32 = 86.0;
const FORMANT2: f32 = 65.0;
const FORMANT3: f32 = 66.0;
const DIST_COMB_LP: f32 = 68.0;
const LOW12: f32 = 2.0;
const LOW18: f32 = 23.0;
const BP12: f32 = 5.0;
const DIGITAL: f32 = 7.0;

const DIST_ON: u32 = 270;
const DIST_TYPE: u32 = 271;
const DIST_DRIVE: u32 = 272;
const DIST_MIX: u32 = 273;
const OTT_ON: u32 = 280;
const OTT_DEPTH: u32 = 281;
const DLY_ON: u32 = 283;
const DLY_FB: u32 = 285;
const DLY_MIX: u32 = 286;
const DLY_SYNC: u32 = 2091;
const DLY_DIV_L: u32 = 2092;
const DLY_DIV_R: u32 = 2093;
const CHO_ON: u32 = 1440;
const CHO_RATE: u32 = 1441;
const CHO_DEPTH: u32 = 1442;
const CHO_MIX: u32 = 1443;
const FLG_ON: u32 = 1445;
const FLG_RATE: u32 = 1446;
const FLG_DEPTH: u32 = 1447;
const FLG_FB: u32 = 1448;
const FLG_MIX: u32 = 1449;
const PHS_ON: u32 = 1450;
const PHS_RATE: u32 = 1451;
const PHS_DEPTH: u32 = 1452;
const PHS_FB: u32 = 1453;
const PHS_MIX: u32 = 1454;
const REV_ON: u32 = 1455;
const REV_SIZE: u32 = 1456;
const REV_DAMP: u32 = 1457;
const REV_MIX: u32 = 1459;
const FXF_ON: u32 = 2053;
const FXF_TYPE: u32 = 2126;
const FXF_CUT: u32 = 2127;
const FXF_RES: u32 = 2128;
const UTIL_ON: u32 = 2054;
const UTIL_LVL: u32 = 2028;
const UTIL_MONO: u32 = 2140;
const UTIL_MONO_F: u32 = 2141;

const ARP_ON: u32 = 1500;
const ARP_GATE: u32 = 1504;
const ARP_SHAPE: u32 = 1900;
const ARP_RATE: u32 = 1902;
const ARP_TRIP: u32 = 1904;
const ARP_SHIFT: u32 = 1906;
const ARP_RANGE: u32 = 1907;
const ARP_RSHAPE: u32 = 1908;
const ARP_CHANCE: u32 = 1912;
const ARP_VEL_ON: u32 = 1919;
const ARP_VEL_RETRIG: u32 = 1920;
const ARP_VEL_DECAY: u32 = 1921;
const ARP_VEL_TARGET: u32 = 1922;

const fn sc(module: u32, field: u32) -> u32 {
    2600 + module * 16 + field
}

const COIN_STEP: &[(f32, f32, f32)] = &[(0.0, 1.0, -0.5), (0.5, 0.2, 0.0), (0.5, 0.7, -0.4), (1.0, 0.0, 0.0)];
const VOWEL_HOP: &[(f32, f32, f32)] = &[(0.0, 0.0, 0.4), (0.3, 1.0, -0.3), (0.7, 0.4, 0.2), (1.0, 0.0, 0.0)];
const CHEW: &[(f32, f32, f32)] = &[(0.0, 0.2, 0.3), (0.25, 0.9, -0.2), (0.4, 0.5, 0.0), (0.6, 1.0, -0.4), (0.8, 0.1, 0.3), (1.0, 0.2, 0.0)];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BassSynthEngine;

    const SR: f32 = 48_000.0;

    fn engine(idx: usize) -> BassSynthEngine {
        let mut e = BassSynthEngine::new(SR);
        e.apply_factory(&PRESETS[idx]);
        e
    }

    fn render(idx: usize, note: u8) -> Vec<f32> {
        let mut e = engine(idx);
        e.note_on(note, 0.8);
        let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
        let mut out = Vec::new();
        for _ in 0..(SR as usize / 256) {
            e.process_block(&mut l, &mut r);
            out.extend(l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)));
        }
        out
    }

    #[test]
    fn the_bank_lists_129_named_presets_in_the_browser_folders() {
        assert_eq!(PRESETS.len(), 129);
        let mut names: Vec<&str> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "names are unique");
        for p in &PRESETS {
            assert!(super::super::CATEGORIES.contains(&p.category), "{} in {}", p.name, p.category);
        }
        assert_eq!(PRESETS[0].name, "Floor Sine");
    }

    #[test]
    fn bank_presets_load_on_the_init_they_were_voiced_on() {
        let e = engine(0);
        for (id, v) in [(A + DET, 0.22), (B + DET, 0.22), (F2 + TYPE, MG_LOW24), (F2 + CUT, 1400.0), (F2 + RES, 0.25)] {
            assert_eq!(e.get_param(id), v, "param {id}");
        }
        assert_eq!((e.get_param(F1 + TYPE), e.get_param(F1 + CUT)), (MG_LOW12, 300.0), "the preset's own values win");
    }

    #[test]
    fn every_bank_preset_sounds_at_c2_and_c3_below_full_scale() {
        for (idx, p) in PRESETS.iter().enumerate() {
            for note in [36, 48] {
                let x = render(idx, note);
                let peak = x.iter().fold(0.0_f32, |a, &b| {
                    assert!(b.is_finite(), "{} note {note} not finite", p.name);
                    a.max(b.abs())
                });
                assert!(peak > 0.05, "{} note {note} is near silent: {peak}", p.name);
                assert!(peak < 1.0, "{} note {note} peaks at {peak}", p.name);
            }
        }
    }

    #[test]
    fn bank_presets_follow_the_macro_layout_and_use_factory_content_only() {
        for p in &PRESETS {
            assert!(p.mods.iter().any(|m| m.src == S::Macro3 && (m.dest == F1 + CUT || m.dest == F2 + CUT)), "{} M3", p.name);
            assert!(p.mods.iter().any(|m| m.src == S::Macro4 && (m.dest == F1 + RES || m.dest == F2 + RES)), "{} M4", p.name);
            assert!(!p.params.iter().any(|&(id, _)| (1929..2000).contains(&id)), "{} writes the clip", p.name);
            for &(id, v) in p.params {
                assert!(!(2200..2300).contains(&id), "{} references pack content", p.name);
                if (100..160).contains(&id) && (id - 100) % 20 == BANK {
                    assert!(v < 8.0, "{} uses a non-factory wavetable", p.name);
                }
            }
            for m in p.mods {
                assert!(crate::modulation::is_mod_dest(m.dest), "{}: {} is not a destination", p.name, m.dest);
            }
            let mut e = BassSynthEngine::new(SR);
            e.apply_factory(p);
            let rows = p.mods.len() + usize::from(super::super::wheel_route(p).is_some());
            assert_eq!(e.params.mod_slots.iter().filter(|s| s.source != S::None).count(), rows, "{}", p.name);
        }
    }

    fn play(e: &mut BassSynthEngine, wheel: f32) -> Vec<f32> {
        e.set_param(1800, wheel);
        e.note_on(48, 0.8);
        let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
        let mut out = Vec::new();
        for _ in 0..90 {
            e.process_block(&mut l, &mut r);
            out.extend(l.iter().chain(&r));
        }
        out
    }

    fn wheel_rows(e: &BassSynthEngine) -> usize {
        e.params.mod_slots
            .iter()
            .filter(|s| s.source != S::None && (s.source == S::ModWheel || s.aux == S::ModWheel))
            .count()
    }

    #[test]
    fn every_bank_preset_sounds_different_with_the_wheel_up() {
        for (idx, p) in PRESETS.iter().enumerate() {
            let down = play(&mut engine(idx), 0.0);
            let up = play(&mut engine(idx), 1.0);
            let d: f32 = down.iter().zip(&up).map(|(a, b)| (a - b) * (a - b)).sum();
            let n: f32 = down.iter().map(|a| a * a).sum();
            assert!((d / n).sqrt() > 0.01, "{}: the wheel changes {}", p.name, (d / n).sqrt());
        }
    }

    #[test]
    fn every_bank_preset_sounds_as_its_data_with_the_wheel_down() {
        for (idx, p) in PRESETS.iter().enumerate() {
            let mut e = engine(idx);
            assert!(wheel_rows(&e) >= 1, "{} routes the wheel", p.name);
            let mut plain = BassSynthEngine::new(SR);
            plain.apply_sound(p.params, p.mods, p.graphs);
            let (a, b) = (play(&mut e, 0.0), play(&mut plain, 0.0));
            assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()), "{} at wheel 0", p.name);
        }
    }

    #[test]
    fn a_bank_wheel_route_is_added_once_and_survives_save_and_reload() {
        for (idx, p) in PRESETS.iter().enumerate() {
            let e = engine(idx);
            let had = p.mods.iter().filter(|m| m.src == S::ModWheel || m.aux == S::ModWheel).count();
            assert_eq!(wheel_rows(&e), had.max(1), "{}", p.name);
            let text = e.export_patch();
            let mut back = BassSynthEngine::new(SR);
            assert!(back.import_patch(&text));
            assert_eq!(back.params.mod_slots, e.params.mod_slots, "{}", p.name);
            assert_eq!(back.export_patch(), text, "{}", p.name);
        }
    }

    #[test]
    fn every_bank_preset_falls_silent_after_release_without_dc() {
        for p in &PRESETS {
            let mut e = BassSynthEngine::new(SR);
            e.apply_factory(p);
            e.set_param(7, 0.0);
            e.note_on(36, 0.9);
            let (mut l, mut r) = (vec![0.0_f32; 256], vec![0.0_f32; 256]);
            let mut dc = 0.0_f64;
            for _ in 0..375 {
                e.process_block(&mut l, &mut r);
                dc += l.iter().map(|&x| x as f64).sum::<f64>();
            }
            let dc = dc / (375.0 * 256.0);
            assert!(dc.abs() < 0.05, "{} carries DC {dc}", p.name);
            e.note_off(36);
            for _ in 0..1500 {
                e.process_block(&mut l, &mut r);
            }
            let tail = l.iter().fold(0.0_f32, |a, &b| a.max(b.abs()));
            assert!(tail < 2e-3, "{} still sounds 8 s after release: {tail}", p.name);
        }
    }
}

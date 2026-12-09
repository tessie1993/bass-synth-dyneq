//! Dual filter engine (Filter 1 & Filter 2) modelled on the reference synth: Normal, Multi, Flanges, Misc and
//! New filter families plus the legacy types, with drive (and clean mode), the per-type VAR knob, stereo PAN
//! cutoff offset, mix and keytrack.

use crate::math::flush_denormal;
use std::f32::consts::{LN_2, LOG2_E, PI, SQRT_2, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SynthFilterType {
    MgLow12 = 0,
    MgLow24 = 1,
    SvfLp12 = 2,
    SvfLp24 = 3,
    SvfHp12 = 4,
    SvfBp12 = 5,
    SvfNotch = 6,
    SvfPeak = 7,
    CombPlus = 8,
    CombMinus = 9,
    Phaser = 10,
    Formant = 11,
    SvfHp24 = 12,
    SvfBp24 = 13,
    Acid18 = 14,
    Morph12 = 15,
    RingMod = 16,
    SampHold = 17,
    Resonator = 18,
    Scream = 19,
    MgLow6 = 20,
    MgLow18 = 21,
    SvfLp6 = 22,
    SvfLp18 = 23,
    SvfHp6 = 24,
    SvfHp18 = 25,
    SvfNotch24 = 26,
    SvfPeak24 = 27,
    DualLh = 28,
    DualLb = 29,
    DualLp = 30,
    DualLn = 31,
    DualHb = 32,
    DualHp = 33,
    DualHn = 34,
    DualBp = 35,
    DualBn = 36,
    DualPp = 37,
    DualPn = 38,
    DualNn = 39,
    MorphLph = 40,
    MorphLnh = 41,
    MorphBpn = 42,
    CmbL = 43,
    FlgL = 44,
    PhsL = 45,
    CmbH = 46,
    FlgH = 47,
    PhsH = 48,
    CmbHl = 49,
    FlgHl = 50,
    PhsHl = 51,
    LowEq6 = 52,
    LowEq12 = 53,
    BandEq12 = 54,
    HighEq6 = 55,
    HighEq12 = 56,
    RingModX2 = 57,
    SampHoldMinus = 58,
    Combs = 59,
    Allpasses = 60,
    Reverb = 61,
    FrenchLp = 62,
    GermanLp = 63,
    AddBass = 64,
    Formant2 = 65,
    Formant3 = 66,
    Bandreject = 67,
    DistComb1Lp = 68,
    DistComb1Bp = 69,
    DistComb2Lp = 70,
    DistComb2Bp = 71,
    ScreamBp = 72,
    Wsp = 73,
    DjMixer = 74,
    Diffusor = 75,
    MgLadder = 76,
    EmsLadder = 77,
    MgDirty = 78,
    PzSvf = 79,
    Comb2 = 80,
    ExpMm = 81,
    ExpBpf = 82,
    AcidLadder = 83,
    FormantI = 84,
    ScreamLp = 85,
    RingModI = 86,
    Ladder6 = 87,
    Ladder12 = 88,
    Ladder18 = 89,
    Ladder24 = 90,
    Low6 = 91,
    Low12 = 92,
    Low18 = 93,
    Low24 = 94,
    High6 = 95,
    High12 = 96,
    High18 = 97,
    High24 = 98,
    Band12 = 99,
    Band24 = 100,
    Peak12 = 101,
    Peak24 = 102,
    Notch12 = 103,
    Notch24 = 104,
}

pub const NUM_FILTER_TYPES: usize = 105;

const ALL_TYPES: [SynthFilterType; NUM_FILTER_TYPES] = {
    use SynthFilterType::*;
    [
        MgLow12,
        MgLow24,
        SvfLp12,
        SvfLp24,
        SvfHp12,
        SvfBp12,
        SvfNotch,
        SvfPeak,
        CombPlus,
        CombMinus,
        Phaser,
        Formant,
        SvfHp24,
        SvfBp24,
        Acid18,
        Morph12,
        RingMod,
        SampHold,
        Resonator,
        Scream,
        MgLow6,
        MgLow18,
        SvfLp6,
        SvfLp18,
        SvfHp6,
        SvfHp18,
        SvfNotch24,
        SvfPeak24,
        DualLh,
        DualLb,
        DualLp,
        DualLn,
        DualHb,
        DualHp,
        DualHn,
        DualBp,
        DualBn,
        DualPp,
        DualPn,
        DualNn,
        MorphLph,
        MorphLnh,
        MorphBpn,
        CmbL,
        FlgL,
        PhsL,
        CmbH,
        FlgH,
        PhsH,
        CmbHl,
        FlgHl,
        PhsHl,
        LowEq6,
        LowEq12,
        BandEq12,
        HighEq6,
        HighEq12,
        RingModX2,
        SampHoldMinus,
        Combs,
        Allpasses,
        Reverb,
        FrenchLp,
        GermanLp,
        AddBass,
        Formant2,
        Formant3,
        Bandreject,
        DistComb1Lp,
        DistComb1Bp,
        DistComb2Lp,
        DistComb2Bp,
        ScreamBp,
        Wsp,
        DjMixer,
        Diffusor,
        MgLadder,
        EmsLadder,
        MgDirty,
        PzSvf,
        Comb2,
        ExpMm,
        ExpBpf,
        AcidLadder,
        FormantI,
        ScreamLp,
        RingModI,
        Ladder6,
        Ladder12,
        Ladder18,
        Ladder24,
        Low6,
        Low12,
        Low18,
        Low24,
        High6,
        High12,
        High18,
        High24,
        Band12,
        Band24,
        Peak12,
        Peak24,
        Notch12,
        Notch24,
    ]
};

/// Menu name, menu group and VAR knob label of a filter type ("-" when the knob does nothing).
#[derive(Clone, Copy, Debug)]
pub struct FilterTypeInfo {
    pub name: &'static str,
    pub group: &'static str,
    pub var: &'static str,
}

const fn ti(name: &'static str, group: &'static str, var: &'static str) -> FilterTypeInfo {
    FilterTypeInfo { name, group, var }
}

const N: &str = "Normal";
const M: &str = "Multi";
const F: &str = "Flanges";
const X: &str = "Misc";
const NEW: &str = "New";
const L: &str = "Legacy";

pub const FILTER_TYPE_INFO: [FilterTypeInfo; NUM_FILTER_TYPES] = [
    ti("MG Low 12 (legacy)", L, "FAT"),
    ti("MG Low 24 (legacy)", L, "FAT"),
    ti("Low 12 (legacy)", L, "FAT"),
    ti("Low 24 (legacy)", L, "FAT"),
    ti("High 12 (legacy)", L, "FAT"),
    ti("Band 12 (legacy)", L, "FAT"),
    ti("Notch 12 (legacy)", L, "FAT"),
    ti("Peak 12 (legacy)", L, "FAT"),
    ti("Cmb +", L, "FAT"),
    ti("Cmb -", L, "FAT"),
    ti("Phaser", L, "FAT"),
    ti("Formant (legacy)", L, "FAT"),
    ti("High 24 (legacy)", L, "FAT"),
    ti("Band 24 (legacy)", L, "FAT"),
    ti("Acid 18", L, "FAT"),
    ti("LBH", M, "MORPH"),
    ti("Ring Mod (legacy)", L, "FAT"),
    ti("SampHold", X, "FAT"),
    ti("Resonator", L, "FAT"),
    ti("Scream (legacy)", L, "FAT"),
    ti("MG Low 6 (legacy)", L, "FAT"),
    ti("MG Low 18 (legacy)", L, "FAT"),
    ti("Low 6 (legacy)", L, "FAT"),
    ti("Low 18 (legacy)", L, "FAT"),
    ti("High 6 (legacy)", L, "FAT"),
    ti("High 18 (legacy)", L, "FAT"),
    ti("Notch 24 (legacy)", L, "FAT"),
    ti("Peak 24 (legacy)", L, "FAT"),
    ti("LH", M, "FREQ"),
    ti("LB", M, "FREQ"),
    ti("LP", M, "FREQ"),
    ti("LN", M, "FREQ"),
    ti("HB", M, "FREQ"),
    ti("HP", M, "FREQ"),
    ti("HN", M, "FREQ"),
    ti("BP", M, "FREQ"),
    ti("BN", M, "FREQ"),
    ti("PP", M, "FREQ"),
    ti("PN", M, "FREQ"),
    ti("NN", M, "FREQ"),
    ti("LPH", M, "MORPH"),
    ti("LNH", M, "MORPH"),
    ti("BPN", M, "MORPH"),
    ti("Cmb L", F, "LP FREQ"),
    ti("Flg L", F, "LP FREQ"),
    ti("Phs L", F, "LP FREQ"),
    ti("Cmb H", F, "HP FREQ"),
    ti("Flg H", F, "HP FREQ"),
    ti("Phs H", F, "HP FREQ"),
    ti("Cmb HL", F, "HL WID"),
    ti("Flg HL", F, "HL WID"),
    ti("Phs HL", F, "HL WID"),
    ti("Low EQ 6", X, "DB +/-"),
    ti("Low EQ 12", X, "DB +/-"),
    ti("Band EQ 12", X, "DB +/-"),
    ti("High EQ 6", X, "DB +/-"),
    ti("High EQ 12", X, "DB +/-"),
    ti("Ring Modx2", X, "SPREAD"),
    ti("SampHold-", X, "-"),
    ti("Combs", X, "DAMP"),
    ti("Allpasses", X, "DAMP"),
    ti("Reverb", X, "DAMP"),
    ti("French LP", X, "BOEUF"),
    ti("German LP", X, "-"),
    ti("Add Bass", X, "THRU"),
    ti("Formant-II", X, "FORMNT"),
    ti("Formant-III", X, "FORMNT"),
    ti("Bandreject", X, "WIDTH"),
    ti("Dist.Comb 1 LP", X, "COMBFRQ"),
    ti("Dist.Comb 1 BP", X, "COMBFRQ"),
    ti("Dist.Comb 2 LP", X, "COMBFRQ"),
    ti("Dist.Comb 2 BP", X, "COMBFRQ"),
    ti("Scream BP", X, "SCREAM"),
    ti("Wsp", NEW, "MORPH"),
    ti("DJ Mixer", NEW, "-"),
    ti("Diffusor", NEW, "STAGES"),
    ti("MG Ladder", NEW, "SMOOTH"),
    ti("EMS Ladder", NEW, "SMOOTH"),
    ti("MG Dirty", NEW, "PAIN"),
    ti("PZ SVF", NEW, "SMOOTH"),
    ti("Comb 2", NEW, "FRQ2"),
    ti("Exp MM", NEW, "MIX"),
    ti("Exp BPF", NEW, "-"),
    ti("Acid Ladder", NEW, "SMOOTH"),
    ti("Formant-I", X, "FORMNT"),
    ti("Scream LP", X, "SCREAM"),
    ti("Ring Mod", X, "-"),
    ti("MG Low 6", N, "FAT"),
    ti("MG Low 12", N, "FAT"),
    ti("MG Low 18", N, "FAT"),
    ti("MG Low 24", N, "FAT"),
    ti("Low 6", N, "-"),
    ti("Low 12", N, "FAT"),
    ti("Low 18", N, "FAT"),
    ti("Low 24", N, "FAT"),
    ti("High 6", N, "-"),
    ti("High 12", N, "FAT"),
    ti("High 18", N, "FAT"),
    ti("High 24", N, "FAT"),
    ti("Band 12", N, "FAT"),
    ti("Band 24", N, "FAT"),
    ti("Peak 12", N, "FAT"),
    ti("Peak 24", N, "FAT"),
    ti("Notch 12", N, "FAT"),
    ti("Notch 24", N, "FAT"),
];

/// Type menu order: groups in menu order, types in menu order within each group.
pub const FILTER_MENU_ORDER: [u8; NUM_FILTER_TYPES] = [
    87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 28, 29, 30, 31, 32, 33, 34, 35, 36,
    37, 38, 39, 15, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 86, 57, 17, 58, 59, 60, 61, 62,
    63, 64, 84, 65, 66, 67, 68, 69, 70, 71, 85, 72, 73, 74, 75, 76, 83, 77, 78, 79, 80, 81, 82, 20, 0, 21, 1, 22, 2,
    23, 3, 24, 4, 25, 12, 5, 13, 7, 27, 6, 26, 8, 9, 10, 14, 18, 11, 16, 19,
];

impl SynthFilterType {
    pub fn from_u8(v: u8) -> Self {
        ALL_TYPES.get(v as usize).copied().unwrap_or(Self::MgLow12)
    }

    pub fn info(self) -> &'static FilterTypeInfo {
        &FILTER_TYPE_INFO[self as usize]
    }

    /// Types built on the oversampled zero-delay ladder: they saturate inside it, not before it.
    pub fn is_ladder(self) -> bool {
        matches!(
            self,
            Self::Ladder6
                | Self::Ladder12
                | Self::Ladder18
                | Self::Ladder24
                | Self::MgLadder
                | Self::EmsLadder
                | Self::MgDirty
                | Self::GermanLp
                | Self::ExpMm
                | Self::ExpBpf
                | Self::AcidLadder
        )
    }

    /// Ladder types with a saturating input stage ahead of the loop (all but the MG Low ones).
    fn ladder_input_stage(self) -> bool {
        self.is_ladder() && !matches!(self, Self::Ladder6 | Self::Ladder12 | Self::Ladder18 | Self::Ladder24)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SynthFilterParams {
    pub enabled: bool,
    pub kind: SynthFilterType,
    pub cutoff_hz: f32, // 20..20000
    pub resonance: f32, // 0..1
    pub drive: f32,     // 0..1
    pub fat: f32,       // 0..1, the type-dependent VAR knob (FAT on the Normal types)
    pub mix: f32,       // 0..1
    pub keytrack: f32,  // 0..1
}

impl Default for SynthFilterParams {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: SynthFilterType::MgLow24,
            cutoff_hz: 1400.0,
            resonance: 0.25,
            drive: 0.15,
            fat: 0.2,
            mix: 1.0,
            keytrack: 0.25,
        }
    }
}

/// Filter controls added after the original eight per-filter parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterExtra {
    /// 0..1, 0.5 = centre. Left of centre raises the left cutoff and lowers the right one.
    pub pan: f32,
    /// Drive clean mode: -24 dB into the filter, +24 dB after it.
    pub clean: bool,
}

impl Default for FilterExtra {
    fn default() -> Self {
        Self { pan: 0.5, clean: false }
    }
}

/// Types 0..27 predate the full type list and render exactly as before: their FAT knob feeds the input drive.
/// Formant, Ring Mod and Scream keep their old voicing there; ids 84..86 are the versions with the new controls.
/// The MG Low ladders there keep their unit-delay loop, whose resonance sits under the set cutoff; ids 87..90 are the
/// zero-delay ladders that replace them in the menu.
const LEGACY_TYPES: usize = 28;

/// DRIVE over which the input saturator of the non-ladder types fades in from linear.
pub const DRIVE_SAT_SPAN: f32 = 0.1;
/// Per-sample step of the crossfade between the direct input at DRIVE 0 and the resampled drive stage.
const DRIVE_OS_FADE: f32 = 1.0 / 256.0;

/// Cutoff offset per channel at full PAN.
pub const PAN_RANGE_OCT: f32 = 2.0;
const CLEAN_GAIN: f32 = 0.063_095_73;

#[derive(Clone, Copy, Debug, Default)]
struct SvfCore {
    ic1eq: f32,
    ic2eq: f32,
}

impl SvfCore {
    #[inline(always)]
    fn tick(&mut self, v0: f32, g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = v0 - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = flush_denormal(2.0 * v1 - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * v2 - self.ic2eq);
        let hp = v0 - k * v1 - v2;
        (v2, v1, hp) // (lp, bp, hp)
    }

    /// One-pole low-pass on the first integrator; the high-pass is `v0 - lp`.
    /// `tick` with the damping `k` split into the plain `k0` and the resonance `k0 - k`, which runs through
    /// `fat_path`: FAT then tames the resonance as it grows. Solved with two Newton steps from the linear solution:
    /// one leaves the loop up to 1 % off near the top of the range with the resonance up.
    #[inline(always)]
    fn tick_fat(&mut self, v0: f32, g: f32, k0: f32, k: f32, fat: f32) -> (f32, f32, f32) {
        if fat <= 0.0 {
            return self.tick(v0, g, k);
        }
        let r = k0 - k;
        let d = 1.0 + g * (g + k0);
        let rhs = g * (v0 - self.ic2eq) + self.ic1eq;
        let b0 = rhs / (d - g * r);
        let (f0, s0) = fat_path(b0, fat);
        let step = (d * b0 - g * r * f0 - rhs) / (d - g * r * s0);
        let mut bp = b0 - step;
        // Newton converges quadratically: after a step this small the second would change nothing audible.
        if step.abs() > 1e-6 {
            let (f1, s1) = fat_path(bp, fat);
            bp -= (d * bp - g * r * f1 - rhs) / (d - g * r * s1);
        }
        let lp = g * bp + self.ic2eq;
        let hp = v0 - lp - k0 * bp + r * fat_path(bp, fat).0;
        self.ic1eq = flush_denormal(2.0 * bp - self.ic1eq);
        self.ic2eq = flush_denormal(2.0 * lp - self.ic2eq);
        (lp, bp, hp)
    }

    #[inline(always)]
    fn tick_one_pole(&mut self, v0: f32, g: f32) -> f32 {
        let v = (v0 - self.ic1eq) * (g / (1.0 + g));
        let lp = v + self.ic1eq;
        self.ic1eq = flush_denormal(lp + v);
        lp
    }

    fn reset(&mut self) {
        self.ic1eq = 0.0;
        self.ic2eq = 0.0;
    }
}

/// TPT one-pole low-pass with gain `gg = g / (1 + g)`.
#[inline(always)]
fn one_pole(s: &mut f32, x: f32, gg: f32) -> f32 {
    let v = (x - *s) * gg;
    let y = v + *s;
    *s = flush_denormal(y + v);
    y
}

/// 2^x with a relative error below 1e-6 in f32 (0.002 cent).
#[inline(always)]
fn fast_exp2(x: f32) -> f32 {
    let x = x.clamp(-126.0, 126.0);
    let i = (x + 0.5).floor();
    let f = x - i;
    let p = 1.0
        + f * (LN_2
            + f * (0.240_226_5
                + f * (0.055_504_11
                    + f * (0.009_618_129 + f * (0.001_333_355_8 + f * (0.000_154_035_3 + f * 1.525_273_4e-5))))));
    p * f32::from_bits(((i as i32 + 127) as u32) << 23)
}

/// log2(x) for positive normal x, absolute error below 1.1e-6.
#[inline(always)]
fn fast_log2(x: f32) -> f32 {
    let bits = x.to_bits();
    let mut e = ((bits >> 23) & 0xff) as i32 - 127;
    let mut m = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000);
    if m > SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    e as f32 + 2.0 * LOG2_E * z * (1.0 + z2 * (1.0 / 3.0 + z2 * (0.2 + z2 * (1.0 / 7.0 + z2 * (1.0 / 9.0)))))
}

/// tan(pi * x) for 0 <= x < 0.5 with a relative error below 1e-6 in f32 (0.002 cent of cutoff).
#[inline(always)]
fn tan_pi(x: f32) -> f32 {
    #[inline(always)]
    fn low(x: f32) -> f32 {
        let y = PI * x;
        let y2 = y * y;
        y * (945.0 + y2 * (y2 - 105.0)) / (945.0 + y2 * (15.0 * y2 - 420.0))
    }
    if x <= 0.25 {
        low(x)
    } else {
        1.0 / low(0.5 - x)
    }
}

/// tanh with a relative error below 1e-6: the [7/6] Pade approximant (Lambert's continued fraction) up to 3,
/// `1 - 2 / (e^2x + 1)` beyond. A fraction of the cost of `f32::tanh`.
#[inline(always)]
fn fast_tanh(x: f32) -> f32 {
    let a = x.abs();
    if a < 3.0 {
        let x2 = x * x;
        x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)))
            / (135_135.0 + x2 * (62_370.0 + x2 * (3150.0 + 28.0 * x2)))
    } else {
        (1.0 - 2.0 / (fast_exp2(2.0 * LOG2_E * a) + 1.0)).copysign(x)
    }
}

#[inline(always)]
fn tan_g(fc: f32, sr: f32) -> f32 {
    tan_pi(fc.clamp(10.0, sr * 0.45) / sr)
}

/// Odd saturator shaped like tanh: unity slope at zero, exactly +-1 from |v| = 3 with a continuous second
/// derivative there. Returns the value and the slope.
#[inline(always)]
fn sat_d(v: f32) -> (f32, f32) {
    let v = v.clamp(-3.0, 3.0);
    let v2 = v * v;
    let r = 1.0 / (3.0 + v2);
    let d = (9.0 - v2) * r * (1.0 / 3.0);
    (v * (27.0 + v2) * r * (1.0 / 9.0), d * d)
}

#[inline(always)]
fn sat(v: f32) -> f32 {
    sat_d(v).0
}

const HB_A: [f32; 3] = [0.062_683_19, 0.437_556_74, 0.879_600_6];
const HB_B: [f32; 2] = [0.225_951_39, 0.657_504_86];

/// Half-band low-pass as two all-pass paths, used as a 2x interpolator or decimator. The stop band (from 0.29 of
/// the doubled rate) is 79 dB down; the pass band is flat to 1e-6 dB.
#[derive(Clone, Copy, Debug, Default)]
struct Halfband {
    a: [(f32, f32); 3],
    b: [(f32, f32); 2],
}

impl Halfband {
    #[inline(always)]
    fn path(st: &mut [(f32, f32)], coef: &[f32], mut v: f32) -> f32 {
        for (s, &c) in st.iter_mut().zip(coef) {
            let y = flush_denormal(c * (v - s.1) + s.0);
            *s = (v, y);
            v = y;
        }
        v
    }

    #[inline(always)]
    fn up(&mut self, x: f32) -> (f32, f32) {
        (Self::path(&mut self.a, &HB_A, x), Self::path(&mut self.b, &HB_B, x))
    }

    #[inline(always)]
    fn down(&mut self, first: f32, second: f32) -> f32 {
        0.5 * (Self::path(&mut self.a, &HB_A, second) + Self::path(&mut self.b, &HB_B, first))
    }

    /// `up` then `down` with nothing between: (A B + B A) / 2 of the two all-pass paths, which commute, so it is
    /// their cascade at half the cost.
    #[inline(always)]
    fn through(&mut self, x: f32) -> f32 {
        Self::path(&mut self.b, &HB_B, Self::path(&mut self.a, &HB_A, x))
    }
}

/// Resonance at which the ladder feedback leaves its straight line and climbs into self-oscillation.
const RES_KNEE: f32 = 0.94;
const RES_TOP: f32 = 0.98;
/// Loop gain at full resonance over the gain at which a ladder starts to oscillate.
const LADDER_OVERDRIVE: f32 = 1.125;
const INV_SQRT_3: f32 = 0.577_350_26;
/// Level at which FAT's saturator in the MG Low resonance path starts to bend.
const FAT_DRIVE: f32 = 3.0;

/// Loop gain of a ladder: `slope * res` up to the knee (as before self-oscillation existed), then up to `k_top` at
/// full resonance.
#[inline(always)]
fn ladder_k(res: f32, slope: f32, k_top: f32) -> f32 {
    if res <= RES_KNEE {
        slope * res
    } else {
        let k0 = slope * RES_KNEE;
        k0 + (k_top - k0) * ((res - RES_KNEE) / (RES_TOP - RES_KNEE)).min(1.0)
    }
}

/// Stage frequency over cutoff for an n-pole ladder (n = 3 or 4) with loop gain `k` that oscillates at `k_osc`, read
/// at a tap with `zeros` stages to go (a response of (1 + s)^zeros / ((1 + s)^n + k)). Above 75 % of `k_osc` it puts
/// the magnitude peak exactly on the cutoff. With w = 1 - s^2 at the peak, n = 4 solves
/// (4 - j) w^4 + (4 - 2j) k w^2 + 16 (j - 1) k w - j (16 + k) k = 0 (j = zeros; for j = 0 it is w^3 + k w - 4 k = 0),
/// n = 3 (last stage only) has w^2 = 2 k. Below 62.5 % the resonance is too broad to have a pitch and the stages stay
/// where the oscillation will be; the two meet in between.
#[inline(always)]
fn ladder_tune(k: f32, k_osc: f32, poles: usize, zeros: f32) -> f32 {
    let base = if poles == 3 { INV_SQRT_3 } else { 1.0 };
    let kk = k.min(k_osc);
    let t = ((kk - 0.625 * k_osc) / (0.125 * k_osc)).clamp(0.0, 1.0);
    if t <= 0.0 {
        return base;
    }
    let t = t * t * (3.0 - 2.0 * t);
    let peak_sq = if poles == 3 {
        (2.0 * kk).sqrt() - 1.0
    } else {
        // Newton from the resonant pole's frequency, then from the last-stage peak to the tap's; two steps each
        // reach f32 precision for k >= 2.5.
        let mut w = 1.0 + 0.5 * kk.sqrt();
        for _ in 0..2 {
            w -= (w * w * w + kk * w - 4.0 * kk) / (3.0 * w * w + kk);
        }
        if zeros > 0.0 {
            let j = zeros;
            let (a4, a2, a1, a0) = (
                4.0 - j,
                (4.0 - 2.0 * j) * kk,
                16.0 * (j - 1.0) * kk,
                j * (16.0 + kk) * kk,
            );
            for _ in 0..2 {
                let w2 = w * w;
                w -= (a4 * w2 * w2 + a2 * w2 + a1 * w - a0) / (4.0 * a4 * w2 * w + 2.0 * a2 * w + a1);
            }
        }
        w - 1.0
    };
    base + t * (1.0 / peak_sq.sqrt() - base)
}

/// Loop of a ladder type at resonance `res`: poles, the loop gain at which it oscillates, the loop gain, and the
/// stages after the tap that is read (see `ladder_tune`).
#[inline(always)]
fn ladder_loop(kind: SynthFilterType, res: f32, clean: bool) -> (usize, f32, f32, f32) {
    use SynthFilterType as T;
    let (poles, k_osc) = if kind == T::AcidLadder { (3, 8.0) } else { (4, 4.0) };
    let slope = match kind {
        T::AcidLadder => 7.8,
        T::EmsLadder | T::MgDirty | T::ExpMm | T::ExpBpf => 3.9,
        _ => 3.95,
    };
    let k = ladder_k(res, slope, LADDER_OVERDRIVE * k_osc);
    let k = if clean { k.min(0.975 * k_osc) } else { k };
    let zeros = match kind {
        T::Ladder6 => 3.0,
        T::Ladder12 => 2.0,
        T::Ladder18 | T::EmsLadder => 1.0,
        _ => 0.0,
    };
    (poles, k_osc, k, zeros)
}

/// The MG Low resonance path: FAT blends in a saturator, which tames the resonance as it grows. Returns the value
/// and the slope.
#[inline(always)]
fn fat_path(y: f32, fat: f32) -> (f32, f32) {
    if fat <= 0.0 {
        return (y, 1.0);
    }
    let (s, d) = sat_d(FAT_DRIVE * y);
    (y + fat * (s * (1.0 / FAT_DRIVE) - y), 1.0 + fat * (d - 1.0))
}

#[derive(Clone, Copy, PartialEq)]
enum LadderModel {
    /// One saturator where the input meets the feedback; the feedback itself through `fat_path`.
    Input(f32),
    /// `Input` without FAT, plus a saturator of this drive (and its reciprocal) between the stages.
    Stage(f32, f32),
    /// Linear input, saturated feedback.
    Feedback,
}

#[inline(always)]
fn pole_g(fc: f32, sr: f32) -> f32 {
    let g = tan_g(fc, sr);
    g / (1.0 + g)
}

const LOG2_1000: f32 = 9.965_784;

const BUF_LEN: usize = 8192;
const DELAY_SLEW: f32 = 0.25;
const BUF_MASK: usize = BUF_LEN - 1;
const REGION: usize = 1024;
const REGION_MASK: usize = REGION - 1;

/// Per-sample coefficients shared by both channels when PAN is centred.
#[derive(Clone, Copy, Debug)]
struct Coef {
    fc: f32,
    t: f32,
    res: f32,
    var: f32,
    drive: f32,
    sr: f32,
    clean: bool,
}

impl Coef {
    fn new(fc: f32, res: f32, var: f32, drive: f32, sr: f32, clean: bool) -> Self {
        Self {
            fc,
            t: tan_pi(fc / sr),
            res,
            var,
            drive,
            sr,
            clean,
        }
    }
}

/// Cutoff tolerance for reusing cached coefficients, in semitones. 0.001 st is 0.1 cent, far below the
/// ~5 cent pitch just-noticeable difference, so a cache hit cannot be heard as a cutoff error.
const CUTOFF_EPS_ST: f32 = 1e-3;

/// Coefficients last handed to the channels, with the inputs they were derived from. A hit is a handful of
/// compares; a miss costs polynomial approximations only. The cutoff input is kept in semitones (keytrack +
/// modulation).
#[derive(Clone, Copy, Debug)]
struct CoefCache {
    mod_st: f32,
    cutoff_hz: f32,
    res: f32,
    var: f32,
    drive: f32,
    sr: f32,
    pan_oct: f32,
    clean: bool,
    c_l: Coef,
    c_r: Coef,
}

impl CoefCache {
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn matches(
        &self,
        mod_st: f32,
        cutoff_hz: f32,
        res: f32,
        var: f32,
        drive: f32,
        sr: f32,
        pan_oct: f32,
        clean: bool,
    ) -> bool {
        // A NaN modulation never matches, so it falls back to recomputing every sample.
        (mod_st - self.mod_st).abs() <= CUTOFF_EPS_ST
            && cutoff_hz == self.cutoff_hz
            && res == self.res
            && var == self.var
            && drive == self.drive
            && sr == self.sr
            && pan_oct == self.pan_oct
            && clean == self.clean
    }
}

#[derive(Clone)]
struct Chan {
    svf: [SvfCore; 8],
    lad: [f32; 4],
    /// Zero-delay ladder stages, in f64: the high-pass and band-pass taps are differences of stages that track the
    /// input closely below the cutoff, and f32 states put their rounding within 0.1 dB of a -60 dB response.
    zdf: [f64; 4],
    op: [f32; 8],
    ap: [f32; 4],
    ap_out: f32,
    buf: Vec<f32>,
    idx: usize,
    ring: [f32; 2],
    sh_count: f32,
    sh: f32,
    fb: f32,
    smooth: f32,
    dl: [f32; 8],
    xf: [(f32, f32, f32); 8],
    hb_up: Halfband,
    hb_down: Halfband,
    hb_up4: Halfband,
    hb_down4: Halfband,
    dry_up: Halfband,
    dry_down: Halfband,
    dry4: Halfband,
    drv_up: Halfband,
    drv_down: Halfband,
    drv_up4: Halfband,
    drv_down4: Halfband,
    /// Weight of the resampled drive stage over the direct input: 1 while DRIVE is up, 0 at DRIVE 0; below 0 until
    /// the first sample, which takes the target at once.
    drv_w: f32,
    /// The filter has stood still at MIX 0 and starts again from rest; the dry path ran throughout.
    wet_idle: bool,
}

const VOWELS_1: [[f32; 3]; 5] = [
    [730.0, 1090.0, 2440.0],
    [530.0, 1840.0, 2480.0],
    [270.0, 2290.0, 3010.0],
    [570.0, 840.0, 2410.0],
    [300.0, 870.0, 2240.0],
];
const VOWELS_2: [[f32; 3]; 5] = [
    [850.0, 1220.0, 2810.0],
    [610.0, 2330.0, 2990.0],
    [310.0, 2790.0, 3310.0],
    [590.0, 920.0, 2710.0],
    [370.0, 950.0, 2670.0],
];
const VOWELS_3: [[f32; 3]; 5] = [
    [1030.0, 1370.0, 3170.0],
    [690.0, 2610.0, 3570.0],
    [370.0, 3200.0, 3730.0],
    [680.0, 1060.0, 3180.0],
    [430.0, 1170.0, 3260.0],
];

#[derive(Clone, Copy, PartialEq)]
enum FbFilter {
    Low,
    High,
    HighLow,
}

#[derive(Clone, Copy, PartialEq)]
enum DelayFx {
    Comb,
    Flanger,
    Phaser,
}

/// L, B, H, P, N outputs of one SVF.
#[inline(always)]
fn svf_out(sel: u8, lp: f32, bp: f32, hp: f32, k: f32, res: f32) -> f32 {
    match sel {
        0 => lp,
        1 => bp * k,
        2 => hp,
        3 => lp + hp + bp * k * (1.0 + 4.0 * res),
        _ => lp + hp,
    }
}

#[inline(always)]
fn morph3(m: f32, a: f32, b: f32, c: f32) -> f32 {
    let m = m.clamp(0.0, 1.0) * 2.0;
    if m < 1.0 {
        a + (b - a) * m
    } else {
        b + (c - b) * (m - 1.0)
    }
}

/// DB +/- gain: silence at 0 (the EQ types then become the complementary pass filter), unity at 0.5,
/// +24 dB at 1.
#[inline(always)]
fn eq_gain(var: f32) -> f32 {
    fast_exp2(8.0 * var - 4.0) * (var * 10.0).min(1.0)
}

/// Output stage: linear up to +11 dB, then saturating towards +12 dB.
#[inline(always)]
fn soft_limit(y: f32) -> f32 {
    let a = y.abs();
    if a <= 3.5 {
        y
    } else {
        (3.5 + 0.5 * ((a - 3.5) * 2.0).tanh()).copysign(y)
    }
}

/// Scream feedback: nothing up to half DRIVE, then rising to self-oscillation.
#[inline(always)]
fn scream_amount(drive: f32) -> f32 {
    let d = (drive - 0.5).max(0.0) * 2.0;
    d * d * 8.0
}

/// SCREAM sets the feedback band, two octaves either side of the cutoff.
#[inline(always)]
fn scream_g(c: &Coef) -> f32 {
    tan_g(c.fc * fast_exp2((c.var - 0.5) * 4.0), c.sr)
}

#[inline(always)]
fn asym_clip(v: f32) -> f32 {
    if v >= 0.0 {
        v.tanh()
    } else {
        (1.3 * v).tanh() / 1.3
    }
}

impl Chan {
    fn new() -> Self {
        Self {
            svf: [SvfCore::default(); 8],
            lad: [0.0; 4],
            zdf: [0.0; 4],
            op: [0.0; 8],
            ap: [0.0; 4],
            ap_out: 0.0,
            buf: vec![0.0; BUF_LEN],
            idx: 0,
            ring: [0.0; 2],
            sh_count: 0.0,
            sh: 0.0,
            fb: 0.0,
            smooth: f32::NAN,
            dl: [0.0; 8],
            xf: [(0.0, 0.0, 0.0); 8],
            hb_up: Halfband::default(),
            hb_down: Halfband::default(),
            hb_up4: Halfband::default(),
            hb_down4: Halfband::default(),
            dry_up: Halfband::default(),
            dry_down: Halfband::default(),
            dry4: Halfband::default(),
            drv_up: Halfband::default(),
            drv_down: Halfband::default(),
            drv_up4: Halfband::default(),
            drv_down4: Halfband::default(),
            drv_w: -1.0,
            wet_idle: false,
        }
    }

    fn reset(&mut self) {
        for s in &mut self.svf {
            s.reset();
        }
        self.lad = [0.0; 4];
        self.zdf = [0.0; 4];
        self.op = [0.0; 8];
        self.ap = [0.0; 4];
        self.ap_out = 0.0;
        self.buf.fill(0.0);
        self.ring = [0.0; 2];
        self.sh_count = 0.0;
        self.sh = 0.0;
        self.fb = 0.0;
        self.smooth = f32::NAN;
        self.dl = [0.0; 8];
        self.xf = [(0.0, 0.0, 0.0); 8];
        self.hb_up = Halfband::default();
        self.hb_down = Halfband::default();
        self.hb_up4 = Halfband::default();
        self.hb_down4 = Halfband::default();
        self.dry_up = Halfband::default();
        self.dry_down = Halfband::default();
        self.dry4 = Halfband::default();
        self.drv_up = Halfband::default();
        self.drv_down = Halfband::default();
        self.drv_up4 = Halfband::default();
        self.drv_down4 = Halfband::default();
        self.drv_w = -1.0;
        self.wet_idle = false;
    }

    /// Back to rest, except the dry path and the drive stage's weight, which keep running at MIX 0.
    fn reset_wet(&mut self) {
        let dry = (self.dry_up, self.dry_down, self.dry4, self.drv_w);
        self.reset();
        (self.dry_up, self.dry_down, self.dry4, self.drv_w) = dry;
    }

    /// The dry signal through the same resampling as the ladder types (`pre`: with the 4x input stage), so a MIX
    /// below 100 % stays in phase.
    #[inline(always)]
    fn dry(&mut self, x: f32, pre: bool) -> f32 {
        if !pre {
            return self.dry_up.through(x);
        }
        let (a, b) = self.dry_up.up(x);
        let (a, b) = (self.dry4.through(a), self.dry4.through(b));
        self.dry_down.down(a, b)
    }

    /// Input stage of the non-ladder types at four times the rate, so the shaper does not alias: `tanh(k * pre * x) / k`,
    /// where `k` rises from 0 (linear) at DRIVE 0 to 1 (the plain tanh) at `DRIVE_SAT_SPAN`. The resampling is an
    /// all-pass, matched by `drive_dry`. At DRIVE 0 there is nothing to alias, so the input passes straight through
    /// without the resampler's delay; leaving or reaching DRIVE 0 crossfades over `DRIVE_OS_FADE`.
    #[inline(always)]
    fn drive_stage(&mut self, x: f32, pre: f32, drive: f32) -> f32 {
        self.drive_weight(drive);
        if self.drv_w <= 0.0 {
            return x;
        }
        let k = (drive * (1.0 / DRIVE_SAT_SPAN)).min(1.0);
        // Below 1e-6 the shaper is linear to f32 precision, and 1 / k would overflow for subnormal DRIVE.
        let (pk, ik) = if k >= 1e-6 { (pre * k, 1.0 / k) } else { (0.0, 0.0) };
        let (a, b) = self.drv_up.up(x);
        let mut quad = |v: f32| {
            let (p, q) = self.drv_up4.up(v);
            if pk > 0.0 {
                self.drv_down4.down(fast_tanh(pk * p) * ik, fast_tanh(pk * q) * ik)
            } else {
                self.drv_down4.down(p, q)
            }
        };
        let (a, b) = (quad(a), quad(b));
        let y = self.drv_down.down(a, b);
        if self.drv_w >= 1.0 {
            y
        } else {
            x + (y - x) * self.drv_w
        }
    }

    /// Moves the weight of the resampled drive stage towards DRIVE's; at 0 the resamplers start again from rest.
    #[inline(always)]
    fn drive_weight(&mut self, drive: f32) {
        let target = if drive > 0.0 { 1.0 } else { 0.0 };
        let was = self.drv_w;
        self.drv_w = if was < 0.0 {
            target
        } else if target > was {
            (was + DRIVE_OS_FADE).min(1.0)
        } else if target < was {
            (was - DRIVE_OS_FADE).max(0.0)
        } else {
            was
        };
        if self.drv_w <= 0.0 && was > 0.0 {
            self.drv_up = Halfband::default();
            self.drv_down = Halfband::default();
            self.drv_up4 = Halfband::default();
            self.drv_down4 = Halfband::default();
            self.dry_up = Halfband::default();
            self.dry_down = Halfband::default();
            self.dry4 = Halfband::default();
        }
    }

    /// The dry signal of a `drive_stage` type, delayed and crossfaded as its input.
    #[inline(always)]
    fn drive_dry(&mut self, x: f32) -> f32 {
        if self.drv_w <= 0.0 {
            return x;
        }
        let y = self.dry(x, true);
        if self.drv_w >= 1.0 {
            y
        } else {
            x + (y - x) * self.drv_w
        }
    }

    /// Delay length in samples, slewed so stepped cutoff changes do not jump the read point.
    #[inline(always)]
    fn glide(&mut self, slot: usize, target: f32) -> f32 {
        let cur = self.dl[slot];
        let v = if cur == 0.0 {
            target
        } else {
            cur + (target - cur).clamp(-DELAY_SLEW, DELAY_SLEW)
        };
        self.dl[slot] = v;
        v
    }

    #[inline(always)]
    fn dread(&self, off: usize, mask: usize, d: f32) -> f32 {
        let p = (self.idx as f32 - d).rem_euclid((mask + 1) as f32);
        let i0 = (p as usize) & mask;
        let i1 = (i0 + 1) & mask;
        let fr = p - p.floor();
        let a = self.buf[off + i0];
        a + (self.buf[off + i1] - a) * fr
    }

    /// Whole-sample delay read that crossfades to a new length instead of jumping: an all-pass loop stays
    /// all-pass at rest and does not click while its length moves.
    #[inline(always)]
    fn xfade_read(&mut self, slot: usize, off: usize, target: f32) -> f32 {
        const STEP: f32 = 1.0 / 48.0;
        let t = target.round();
        let (mut cur, mut next, mut w) = self.xf[slot];
        if cur == 0.0 {
            (cur, next) = (t, t);
        } else if w == 0.0 && t != cur {
            next = t;
            w = STEP;
        }
        let at = |d: f32| self.buf[off + (self.idx.wrapping_sub(d as usize) & REGION_MASK)];
        let a = at(cur);
        let y = if w > 0.0 { a + (at(next) - a) * w } else { a };
        if w > 0.0 {
            w += STEP;
            if w >= 1.0 {
                (cur, w) = (next, 0.0);
            }
        }
        self.xf[slot] = (cur, next, w);
        y
    }

    #[inline(always)]
    fn dwrite(&mut self, off: usize, mask: usize, v: f32) {
        self.buf[off + (self.idx & mask)] = flush_denormal(v);
    }

    /// SMOOTH: slews the cutoff (in octaves) with a time constant of up to 0.5 s.
    #[inline(always)]
    fn smoothed(&mut self, fc: f32, var: f32, sr: f32) -> f32 {
        let tau = var * var * var * 0.5;
        if tau < 1e-4 {
            self.smooth = f32::NAN;
            return fc;
        }
        let o = fast_log2(fc);
        if self.smooth.is_nan() {
            self.smooth = o;
        } else {
            // 1 - exp(-a) for a <= 0.23, to 1e-6
            let a = 1.0 / (tau * sr);
            self.smooth += (o - self.smooth) * (a / (1.0 + a * (0.5 + a * (1.0 / 12.0))));
        }
        fast_exp2(self.smooth)
    }

    #[inline(always)]
    fn fb_filter(&mut self, kind: FbFilter, x: f32, c: &Coef) -> f32 {
        match kind {
            FbFilter::Low => one_pole(&mut self.op[0], x, pole_g(20.0 * fast_exp2(LOG2_1000 * c.var), c.sr)),
            FbFilter::High => x - one_pole(&mut self.op[0], x, pole_g(20.0 * fast_exp2(LOG2_1000 * c.var), c.sr)),
            FbFilter::HighLow => {
                let w = fast_exp2(0.25 + c.var * 4.0);
                let lp = one_pole(&mut self.op[0], x, pole_g(c.fc * w, c.sr));
                lp - one_pole(&mut self.op[1], lp, pole_g(c.fc / w, c.sr))
            }
        }
    }

    #[inline(always)]
    fn delay_fx(&mut self, fx: DelayFx, fbk: FbFilter, x: f32, c: &Coef) -> f32 {
        let fb = c.res * 0.9;
        let norm = (1.0 - fb).sqrt();
        match fx {
            DelayFx::Phaser => {
                let prev = self.ap_out;
                let mut y = x + fb * self.fb_filter(fbk, prev, c);
                let a = (c.t - 1.0) / (c.t + 1.0);
                for s in &mut self.ap {
                    let next = a * y + *s;
                    *s = flush_denormal(y - a * next);
                    y = next;
                }
                self.ap_out = flush_denormal(y);
                y * norm
            }
            _ => {
                let d = (c.sr / c.fc).clamp(2.0, (BUF_LEN - 2) as f32);
                let d = self.glide(0, d);
                let delayed = self.dread(0, BUF_MASK, d);
                let f = self.fb_filter(fbk, delayed, c);
                let s = x + fb * f;
                self.dwrite(0, BUF_MASK, s);
                if fx == DelayFx::Comb {
                    s * norm
                } else {
                    delayed * norm
                }
            }
        }
    }

    /// One sample of an n-pole ladder of TPT one-poles (`gg = g / (1 + g)`) with feedback `k` from the last stage.
    /// The last stage is `gn * u + s_sum` for stage input `u`; the delay-free loop through the saturators is solved
    /// from the linear solution with one Newton step (the step's slope is never below 1). Returns the stage input
    /// and the stage outputs.
    #[inline(always)]
    fn ladder_sub(st: &mut [f64; 4], x: f64, gg: f64, k: f64, poles: usize, model: LadderModel) -> [f64; 5] {
        let sat_d = |v: f64| {
            let (s, d) = sat_d(v as f32);
            (s as f64, d as f64)
        };
        let sat = |v: f64| sat_d(v).0;
        let fat_path = |y: f64, fat: f32| {
            let (f, d) = fat_path(y as f32, fat);
            (y + (f - y as f32) as f64, d as f64)
        };
        let mut acc = 0.0;
        let mut gn = 1.0;
        for s in st.iter().take(poles) {
            acc = acc * gg + *s;
            gn *= gg;
        }
        let s_sum = (1.0 - gg) * acc;
        let u = match model {
            LadderModel::Feedback => {
                // u = x - 2 sat(w), w = k y / 2: solved for w.
                let b = k * gn;
                let a = 0.5 * k * (gn * x + s_sum);
                let w = a / (1.0 + b);
                let (t, d) = sat_d(w);
                let w = w - (w - a + b * t) / (1.0 + b * d);
                x - 2.0 * sat(w)
            }
            _ => {
                // u = sat(x - k fat(y)): solved for y.
                let fat = if let LadderModel::Input(f) = model { f } else { 0.0 };
                let y = (gn * x + s_sum) / (1.0 + k * gn);
                let (f, df) = fat_path(y, fat);
                let (t, d) = sat_d(x - k * f);
                let y = y - (y - gn * t - s_sum) / (1.0 + gn * d * k * df);
                sat(x - k * fat_path(y, fat).0)
            }
        };
        let (shaped, drive, inv) = match model {
            LadderModel::Stage(drive, inv) => (true, drive as f64, inv as f64),
            _ => (false, 1.0, 1.0),
        };
        let mut out = [u, 0.0, 0.0, 0.0, 0.0];
        let mut inp = u;
        for (i, s) in st.iter_mut().take(poles).enumerate() {
            if shaped && i > 0 {
                inp = sat(inp * drive) * inv;
            }
            let v = (inp - *s) * gg;
            let y = v + *s;
            let s1 = y + v;
            *s = if s1.is_finite() && s1.abs() >= 1e-24 { s1 } else { 0.0 };
            out[i + 1] = y;
            inp = y;
        }
        out
    }

    /// The zero-delay ladder types, run at twice the sample rate between two half-band filters; MG Dirty, whose PAIN
    /// drives saturators between the stages, at four times (a saturator inside the loop is band-limited only by
    /// oversampling the whole loop; at twice the rate a 7.1 kHz tone folded back at -28 dBc). The input stage of the
    /// others runs at four times the rate on its own. Past the resonance
    /// knee the loop gain rises above the oscillation threshold and the ladder sustains a sine at the cutoff, its
    /// level held by the saturators; CLEAN keeps it just under the threshold.
    #[inline(always)]
    fn ladder(&mut self, kind: SynthFilterType, x: f32, c: &Coef) -> f32 {
        use SynthFilterType as T;
        let (poles, k_osc, k, zeros) = ladder_loop(kind, c.res, c.clean);
        let fc = if matches!(kind, T::MgLadder | T::EmsLadder | T::AcidLadder) {
            self.smoothed(c.fc, c.var, c.sr)
        } else {
            c.fc
        };
        let quad = kind == T::MgDirty;
        let os = if quad { 0.25 } else { 0.5 };
        let g = (tan_pi((os * fc / c.sr).min(0.24)) * ladder_tune(k, k_osc, poles, zeros)) as f64;
        let gg = g / (1.0 + g);
        let var = c.var;
        let (gain_in, gain_out, model) = match kind {
            T::Ladder6 | T::Ladder12 | T::Ladder18 | T::Ladder24 => {
                (0.4 * (1.0 + 0.5 * k), 2.5, LadderModel::Input(var))
            }
            T::MgLadder => (0.5 * (1.0 + 0.5 * k), 2.0, LadderModel::Input(0.0)),
            T::EmsLadder => (0.5 * (1.0 + 0.4 * k), 2.0, LadderModel::Input(0.0)),
            T::MgDirty => {
                let d = 4.0 * var;
                let model = if d > 1e-3 {
                    LadderModel::Stage(d, 1.0 / d)
                } else {
                    LadderModel::Input(0.0)
                };
                ((1.0 + 4.0 * var) * (1.0 + 0.3 * k), 1.0, model)
            }
            T::GermanLp => (1.0 + k, 1.0, LadderModel::Feedback),
            T::AcidLadder => (1.0 + 2.6 * c.res, 1.0, LadderModel::Stage(1.0, 1.0)),
            _ => (1.0 + 0.5 * k, 1.0, LadderModel::Input(0.0)),
        };
        let pre = kind.ladder_input_stage();
        let w: [f32; 5] = match kind {
            T::Ladder6 => [0.0, 1.0, 0.0, 0.0, 0.0],
            T::Ladder12 => [0.0, 0.0, 1.0, 0.0, 0.0],
            T::Ladder18 | T::EmsLadder | T::AcidLadder => [0.0, 0.0, 0.0, 1.0, 0.0],
            T::ExpBpf => [0.0, 0.0, 4.0, -8.0, 4.0],
            T::ExpMm => [
                morph3(var, 0.0, 1.0, 1.0),
                morph3(var, 0.0, -2.0, -4.0),
                morph3(var, 0.0, 2.0, 6.0),
                morph3(var, 0.0, 0.0, -4.0),
                morph3(var, 1.0, 0.0, 1.0),
            ],
            _ => [0.0, 0.0, 0.0, 0.0, 1.0],
        };
        let core = |zdf: &mut [f64; 4], xi: f32| {
            let t = Self::ladder_sub(zdf, (gain_in * xi) as f64, gg, k as f64, poles, model);
            let v = w.iter().zip(t).map(|(&w, t)| w as f64 * t).sum::<f64>() as f32;
            if kind == T::MgDirty {
                sat(v * (1.0 + var))
            } else {
                v
            }
        };
        let (x0, x1) = self.hb_up.up(x);
        let mut y = [0.0_f32; 2];
        for (o, xi) in y.iter_mut().zip([x0, x1]) {
            *o = if quad {
                let (a, b) = self.hb_up4.up(xi);
                let (a, b) = (core(&mut self.zdf, sat(a)), core(&mut self.zdf, sat(b)));
                self.hb_down4.down(a, b)
            } else if pre {
                // The input stage takes the full drive, so it runs at four times the rate.
                let (a, b) = self.hb_up4.up(xi);
                let xi = self.hb_down4.down(sat(a), sat(b));
                core(&mut self.zdf, xi)
            } else {
                core(&mut self.zdf, xi)
            };
        }
        self.hb_down.down(y[0], y[1]) * gain_out
    }

    #[inline(always)]
    fn legacy_ladder_tick(st: &mut [f32; 4], x: f32, g: f32, k: f32, tap: usize) -> f32 {
        let u = (x - k * st[3]).tanh();
        for stage in 0..4 {
            let inp = if stage == 0 { u } else { st[stage - 1] };
            st[stage] = flush_denormal(st[stage] + (inp - st[stage]) * g);
        }
        st[tap]
    }

    #[inline(always)]
    fn legacy_acid_tick(st: &mut [f32; 4], x: f32, g: f32, k: f32) -> f32 {
        let u = (x - k * st[2].clamp(-1.5, 1.5)).tanh();
        for stage in 0..3 {
            let inp = if stage == 0 { u } else { st[stage - 1].tanh() };
            st[stage] = flush_denormal(st[stage] + (inp - st[stage]) * g);
        }
        st[2]
    }

    #[inline(always)]
    fn formant(&mut self, x: f32, c: &Coef, vowels: &[[f32; 3]; 5], shift: f32, q: f32) -> f32 {
        let morph = ((fast_log2(c.fc) - 5.5) / 8.0).clamp(0.0, 1.0) * 4.0;
        let idx = (morph as usize).min(3);
        let frac = morph - idx as f32;
        let f1 = (vowels[idx][0] + (vowels[idx + 1][0] - vowels[idx][0]) * frac) * shift;
        let f2 = (vowels[idx][1] + (vowels[idx + 1][1] - vowels[idx][1]) * frac) * shift;
        let f3 = (vowels[idx][2] + (vowels[idx + 1][2] - vowels[idx][2]) * frac) * shift;
        let k = (0.35 - 0.25 * c.res).max(0.08) * q;
        let sr = c.sr;
        let g1 = tan_pi(f1.min(sr * 0.45) / sr).clamp(1e-4, 4.0);
        let g2 = tan_pi(f2.min(sr * 0.45) / sr).clamp(1e-4, 4.0);
        let g3 = tan_pi(f3.min(sr * 0.45) / sr).clamp(1e-4, 4.0);
        let (_, b1, _) = self.svf[0].tick(x, g1, k);
        let (_, b2, _) = self.svf[1].tick(x, g2, k * 1.1);
        let (_, b3, _) = self.svf[2].tick(x, g3, k * 1.4);
        ((b1 + 0.85 * b2 + 0.45 * b3) * 0.9).tanh()
    }

    #[inline(always)]
    fn sample_hold(&mut self, x: f32, c: &Coef) -> f32 {
        self.sh_count += (c.fc * 2.0 / c.sr).min(1.0);
        if self.sh_count >= 1.0 {
            self.sh_count -= 1.0;
            self.sh = x;
        }
        let bits = 1.0 + (1.0 - c.res) * 63.0;
        (self.sh * bits).round() / bits
    }

    #[inline(always)]
    fn scream(&mut self, x: f32, c: &Coef, band: bool) -> f32 {
        let g = c.t.clamp(1e-4, 8.0);
        let k = (2.0 - 1.8 * c.res).max(0.15);
        let u = (x + scream_amount(c.drive) * self.fb).tanh();
        let (lp, bp, _) = self.svf[0].tick(u, g, k);
        let y = if band { bp * k } else { lp };
        let (_, fbp, _) = self.svf[1].tick(y, scream_g(c), 0.7);
        self.fb = flush_denormal(fbp);
        y * 0.7
    }

    #[inline(always)]
    fn dist_comb(&mut self, x: f32, c: &Coef, sign: f32, band: bool) -> f32 {
        let cf = 20.0 * fast_exp2(c.var * 9.0);
        let d = (c.sr / cf).clamp(2.0, (BUF_LEN - 2) as f32);
        let d = self.glide(0, d);
        let delayed = self.dread(0, BUF_MASK, d);
        let u = (x + sign * c.res * 0.9 * delayed).tanh();
        let k = (2.0 - 1.5 * c.res).max(0.3);
        let (lp, bp, _) = self.svf[0].tick(u, c.t.clamp(1e-4, 8.0), k);
        let y = if band { bp * k } else { lp };
        self.dwrite(0, BUF_MASK, y);
        y
    }

    #[inline(always)]
    fn combs(&mut self, x: f32, c: &Coef) -> f32 {
        const R: [f32; 4] = [1.0, 1.137, 1.283, 1.459];
        let base = c.sr / c.fc;
        let fb = 0.98 * c.res.sqrt();
        let damp = c.var * 0.95;
        let mut sum = 0.0;
        for (i, r) in R.iter().enumerate() {
            let d = (base * r).clamp(2.0, (REGION - 2) as f32);
            let d = self.glide(i, d);
            let delayed = self.dread(i * REGION, REGION_MASK, d);
            self.op[i] = flush_denormal(delayed + (self.op[i] - delayed) * damp);
            self.dwrite(i * REGION, REGION_MASK, x + fb * self.op[i]);
            sum += delayed;
        }
        sum * 0.25 * (1.0 - fb).sqrt()
    }

    #[inline(always)]
    fn allpasses(&mut self, mut x: f32, c: &Coef, first: usize, count: usize) -> f32 {
        const R: [f32; 4] = [1.0, 0.771, 0.587, 0.453];
        let base = c.sr / c.fc;
        let gap = 0.3 + c.res * 0.65;
        let damp = c.var * 0.95;
        for (i, r) in R.iter().enumerate().take(count) {
            let off = (first + i) * REGION;
            let delayed = self.xfade_read(first + i, off, (base * r).clamp(2.0, (REGION - 2) as f32));
            let s = &mut self.op[4 + i];
            *s = flush_denormal(delayed + (*s - delayed) * damp);
            let dd = *s;
            let v = x + gap * dd;
            self.dwrite(off, REGION_MASK, v);
            x = dd - gap * v;
        }
        x
    }

    #[inline(always)]
    fn tick(&mut self, kind: SynthFilterType, x: f32, c: &Coef, fat: f32) -> f32 {
        use SynthFilterType as T;
        let res = c.res;
        let sr = c.sr;
        let cutoff = c.fc;
        let y = match kind {
            T::MgLow6 | T::MgLow12 | T::MgLow18 | T::MgLow24 => {
                let g = c.t.clamp(1e-4, 4.0);
                let k = res * 3.85;
                let fat_comp = 1.0 + fat * res * 1.1;
                let tap = match kind {
                    T::MgLow6 => 0,
                    T::MgLow12 => 1,
                    T::MgLow18 => 2,
                    _ => 3,
                };
                Self::legacy_ladder_tick(&mut self.lad, x * fat_comp, g / (1.0 + g), k, tap)
            }
            T::Low6 | T::High6 => {
                let lp = self.svf[0].tick_one_pole(x, c.t.clamp(1e-4, 8.0));
                if kind == T::Low6 {
                    lp
                } else {
                    x - lp
                }
            }
            T::Low12 | T::High12 | T::Low18 | T::High18 | T::Band12 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (lp, bp, hp) = self.svf[0].tick_fat(x, g, 2.0, k, fat);
                match kind {
                    T::Low12 => lp,
                    T::High12 => hp,
                    T::Low18 => self.svf[1].tick_one_pole(lp, g),
                    T::High18 => hp - self.svf[1].tick_one_pole(hp, g),
                    _ => bp * (1.0 + res),
                }
            }
            T::Low24 | T::High24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.85 - 1.72 * res).max(0.1);
                let (lp, _, hp) = self.svf[0].tick_fat(x, g, 1.85, k, fat);
                if kind == T::Low24 {
                    self.svf[1].tick_fat(lp, g, 1.85, k, fat).0
                } else {
                    self.svf[1].tick_fat(hp, g, 1.85, k, fat).2
                }
            }
            T::Band24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.9 - 1.7 * res).max(0.14);
                let (_, b1, _) = self.svf[0].tick_fat(x, g, 1.9, k, fat);
                let (_, b2, _) = self.svf[1].tick_fat(b1 * k, g, 1.9, k, fat);
                b2 * (1.0 + res * 1.5)
            }
            T::Peak12 | T::Notch12 => {
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp, bp, hp) = self.svf[0].tick_fat(x, c.t.clamp(1e-4, 8.0), 2.0, k, fat);
                if kind == T::Peak12 {
                    lp + hp + bp * (1.5 + res * 3.0)
                } else {
                    lp + hp
                }
            }
            T::Peak24 | T::Notch24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let boost = if kind == T::Peak24 {
                    k * (1.413 * (1.5 + res * 3.0) / k).sqrt()
                } else {
                    0.0
                };
                let (lp, bp, hp) = self.svf[0].tick_fat(x, g, 2.0, k, fat);
                let (lp2, bp2, hp2) = self.svf[1].tick_fat(lp + hp + bp * boost, g, 2.0, k, fat);
                lp2 + hp2 + bp2 * boost
            }
            T::SvfLp6 | T::SvfHp6 => {
                let g = c.t.clamp(1e-4, 8.0);
                let lp = self.svf[0].tick_one_pole(x, g);
                if kind == T::SvfLp6 {
                    lp
                } else {
                    x - lp
                }
            }
            T::SvfLp18 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (lp, _, _) = self.svf[0].tick(x, g, k);
                self.svf[1].tick_one_pole(lp, g)
            }
            T::SvfHp18 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (_, _, hp) = self.svf[0].tick(x, g, k);
                hp - self.svf[1].tick_one_pole(hp, g)
            }
            T::SvfNotch24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp, _, hp) = self.svf[0].tick(x, g, k);
                let (lp2, _, hp2) = self.svf[1].tick(lp + hp, g, k);
                lp2 + hp2
            }
            T::SvfPeak24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.85 * res).max(0.12);
                let boost = k * (1.413 * (1.5 + res * 3.0) / k).sqrt();
                let (lp, bp, hp) = self.svf[0].tick(x, g, k);
                let (lp2, bp2, hp2) = self.svf[1].tick(lp + hp + bp * boost, g, k);
                lp2 + hp2 + bp2 * boost
            }
            T::SvfLp12 => {
                let k = (2.0 - 1.92 * res).max(0.06);
                self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k).0
            }
            T::SvfLp24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.85 - 1.72 * res).max(0.1);
                let (lp1, _, _) = self.svf[0].tick(x, g, k);
                self.svf[1].tick(lp1, g, k).0
            }
            T::SvfHp12 => {
                let k = (2.0 - 1.92 * res).max(0.06);
                self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k).2
            }
            T::SvfHp24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.85 - 1.72 * res).max(0.1);
                let (_, _, h1) = self.svf[0].tick(x, g, k);
                self.svf[1].tick(h1, g, k).2
            }
            T::SvfBp24 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.9 - 1.7 * res).max(0.14);
                let (_, b1, _) = self.svf[0].tick(x, g, k);
                let (_, b2, _) = self.svf[1].tick(b1 * k, g, k);
                b2 * (1.0 + res * 1.5)
            }
            T::Acid18 => {
                let g = c.t.clamp(1e-4, 4.0);
                Self::legacy_acid_tick(&mut self.lad, x * (1.0 + res * 1.6), g / (1.0 + g), res * 5.2)
            }
            T::Ladder6
            | T::Ladder12
            | T::Ladder18
            | T::Ladder24
            | T::MgLadder
            | T::EmsLadder
            | T::MgDirty
            | T::GermanLp
            | T::ExpMm
            | T::ExpBpf
            | T::AcidLadder => self.ladder(kind, x, c),
            T::Morph12 => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (2.0 - 1.9 * res).max(0.08);
                let (lp, bp, hp) = self.svf[0].tick(x, g, k);
                let m = c.var.clamp(0.0, 1.0) * 2.0;
                let (a, b, cc) = if m < 1.0 {
                    (1.0 - m, m, 0.0)
                } else {
                    (0.0, 2.0 - m, m - 1.0)
                };
                a * lp + b * bp * k.max(0.6) + cc * hp
            }
            T::RingMod => {
                self.ring[0] = (self.ring[0] + cutoff / sr).fract();
                let car = (TAU * self.ring[0]).sin();
                let g = tan_pi((cutoff * 4.0).min(sr * 0.44) / sr).clamp(1e-4, 8.0);
                let (lp, _, _) = self.svf[0].tick(x * car, g, 1.2);
                lp * (0.4 + res) + x * (1.0 - res) * 0.6
            }
            T::RingModI => {
                self.ring[0] = (self.ring[0] + cutoff / sr).fract();
                x * (TAU * self.ring[0]).sin()
            }
            T::SampHold => self.sample_hold(x, c),
            T::Resonator => {
                let k = (0.3 - 0.27 * res).max(0.02);
                let top = sr * 0.44;
                let g1 = c.t.clamp(1e-4, 8.0);
                let g2 = tan_pi((cutoff * 2.0).min(top) / sr).clamp(1e-4, 8.0);
                let g3 = tan_pi((cutoff * 3.0).min(top) / sr).clamp(1e-4, 8.0);
                let (_, b1, _) = self.svf[0].tick(x, g1, k);
                let (_, b2, _) = self.svf[1].tick(x, g2, k);
                let (_, b3, _) = self.svf[2].tick(x, g3, k);
                ((b1 + 0.6 * b2 + 0.4 * b3) * (0.35 + k) + x * 0.25).tanh()
            }
            T::Scream | T::ScreamLp => {
                let g = c.t.clamp(1e-4, 8.0);
                let k = (1.7 - 1.62 * res).max(0.08);
                let push = 1.5 + res * 3.0;
                let amt = if kind == T::ScreamLp {
                    scream_amount(c.drive)
                } else {
                    0.0
                };
                let u = if amt > 0.0 { x + amt * self.fb } else { x };
                let (lp1, bp1, _) = self.svf[0].tick(u, g, k);
                let (lp2, _, _) = self.svf[1].tick((lp1 * push + bp1 * res).tanh(), g, k);
                let y = lp2.tanh();
                if amt > 0.0 {
                    let (_, fbp, _) = self.svf[2].tick(y, scream_g(c), 0.7);
                    self.fb = flush_denormal(fbp);
                } else {
                    self.fb = 0.0;
                    self.svf[2].reset();
                }
                y
            }
            T::SvfBp12 => {
                let k = (2.0 - 1.92 * res).max(0.06);
                self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k).1 * (1.0 + res)
            }
            T::SvfNotch => {
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp, _, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                lp + hp
            }
            T::SvfPeak => {
                let k = (2.0 - 1.85 * res).max(0.12);
                let (lp, bp, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                lp + hp + bp * (1.5 + res * 3.0)
            }
            T::CombPlus | T::CombMinus => {
                let sign = if kind == T::CombPlus { 1.0 } else { -1.0 };
                let d = (sr / cutoff.clamp(35.0, 4000.0)).clamp(2.0, 4094.0);
                let d = self.glide(0, d);
                let delayed = self.dread(0, BUF_MASK, d);
                let y = (x + sign * (0.25 + res * 0.68) * delayed).tanh();
                self.dwrite(0, BUF_MASK, y);
                y
            }
            T::Phaser => {
                let a = (c.t - 1.0) / (c.t + 1.0);
                let mut y = (x + res * 0.72 * self.ap_out).tanh();
                for s in &mut self.ap {
                    let next = a * y + *s;
                    *s = flush_denormal(y - a * next);
                    y = next;
                }
                self.ap_out = flush_denormal(y);
                (0.5 * (x + y)).tanh()
            }
            T::Formant => self.formant(x, c, &VOWELS_1, 1.0, 1.0),
            T::FormantI => self.formant(x, c, &VOWELS_1, fast_exp2((c.var - 0.5) * 2.0), 1.0),
            T::DualLh
            | T::DualLb
            | T::DualLp
            | T::DualLn
            | T::DualHb
            | T::DualHp
            | T::DualHn
            | T::DualBp
            | T::DualBn
            | T::DualPp
            | T::DualPn
            | T::DualNn => {
                const SEL: [(u8, u8); 12] = [
                    (0, 2),
                    (0, 1),
                    (0, 3),
                    (0, 4),
                    (2, 1),
                    (2, 3),
                    (2, 4),
                    (1, 3),
                    (1, 4),
                    (3, 3),
                    (3, 4),
                    (4, 4),
                ];
                let (a, b) = SEL[kind as usize - T::DualLh as usize];
                let k = (1.6 - 1.5 * res).max(0.12);
                let (lp, bp, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                let y1 = svf_out(a, lp, bp, hp, k, res);
                let g2 = tan_g(cutoff * fast_exp2((c.var - 0.5) * 8.0), sr);
                let (lp2, bp2, hp2) = self.svf[1].tick(y1, g2, k);
                svf_out(b, lp2, bp2, hp2, k, res)
            }
            T::MorphLph | T::MorphLnh | T::MorphBpn => {
                let k = (1.8 - 1.7 * res).max(0.08);
                let (lp, bp, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                let o = |s| svf_out(s, lp, bp, hp, k, res);
                match kind {
                    T::MorphLph => morph3(c.var, o(0), o(3), o(2)),
                    T::MorphLnh => morph3(c.var, o(0), o(4), o(2)),
                    _ => morph3(c.var, o(1), o(3), o(4)),
                }
            }
            T::CmbL => self.delay_fx(DelayFx::Comb, FbFilter::Low, x, c),
            T::FlgL => self.delay_fx(DelayFx::Flanger, FbFilter::Low, x, c),
            T::PhsL => self.delay_fx(DelayFx::Phaser, FbFilter::Low, x, c),
            T::CmbH => self.delay_fx(DelayFx::Comb, FbFilter::High, x, c),
            T::FlgH => self.delay_fx(DelayFx::Flanger, FbFilter::High, x, c),
            T::PhsH => self.delay_fx(DelayFx::Phaser, FbFilter::High, x, c),
            T::CmbHl => self.delay_fx(DelayFx::Comb, FbFilter::HighLow, x, c),
            T::FlgHl => self.delay_fx(DelayFx::Flanger, FbFilter::HighLow, x, c),
            T::PhsHl => self.delay_fx(DelayFx::Phaser, FbFilter::HighLow, x, c),
            T::LowEq6 | T::HighEq6 => {
                let lp = one_pole(&mut self.op[0], x, pole_g(cutoff, sr));
                let band = if kind == T::LowEq6 { lp } else { x - lp };
                x + (eq_gain(c.var) - 1.0) * band
            }
            T::LowEq12 | T::BandEq12 | T::HighEq12 => {
                let k = (1.414 - 1.3 * res).max(0.1);
                let (lp, bp, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                let band = match kind {
                    T::LowEq12 => lp,
                    T::BandEq12 => bp * k,
                    _ => hp,
                };
                x + (eq_gain(c.var) - 1.0) * band
            }
            T::RingModX2 => {
                let s = c.var;
                self.ring[0] = (self.ring[0] + cutoff * fast_exp2(-s) / sr).fract();
                self.ring[1] = (self.ring[1] + cutoff * fast_exp2(s) / sr).fract();
                x * (TAU * self.ring[0]).sin() * (TAU * self.ring[1]).sin() * 1.414
            }
            T::SampHoldMinus => x - self.sample_hold(x, c),
            T::Combs => self.combs(x, c),
            T::Allpasses => self.allpasses(x, c, 4, 4),
            T::Reverb => {
                let w = self.combs(x, c);
                self.allpasses(w, c, 4, 2)
            }
            T::FrenchLp => {
                let gg = pole_g(cutoff, sr);
                let (y1p, y2p) = (self.lad[2], self.lad[3]);
                let u = (x - res * 2.5 * y2p + c.var * 1.5 * (y1p - y2p)).tanh();
                let y1 = one_pole(&mut self.lad[0], u, gg);
                let y2 = one_pole(&mut self.lad[1], y1.tanh(), gg);
                self.lad[2] = y1;
                self.lad[3] = y2;
                y2
            }
            T::AddBass => {
                let k = (2.0 - 1.9 * res).max(0.1);
                let (lp, bp, hp) = self.svf[0].tick((x * 1.5).tanh(), c.t.clamp(1e-4, 8.0), k);
                lp + c.var * (lp - k * bp + hp)
            }
            T::Formant2 => self.formant(x, c, &VOWELS_2, fast_exp2((c.var - 0.5) * 2.0), 0.8),
            T::Formant3 => self.formant(x, c, &VOWELS_3, fast_exp2((c.var - 0.5) * 2.0), 0.6),
            T::Bandreject => {
                let w = (0.2 + c.var * 4.0) * 0.5;
                let k = (1.414 - 1.2 * res).max(0.2);
                let gl = tan_g(cutoff * fast_exp2(-w), sr);
                let gh = tan_g(cutoff * fast_exp2(w), sr);
                let (l1, _, _) = self.svf[0].tick(x, gl, k);
                let (l2, _, _) = self.svf[1].tick(l1, gl, k);
                let (_, _, h1) = self.svf[2].tick(x, gh, k);
                let (_, _, h2) = self.svf[3].tick(h1, gh, k);
                l2 + h2
            }
            T::DistComb1Lp => self.dist_comb(x, c, 1.0, false),
            T::DistComb1Bp => self.dist_comb(x, c, 1.0, true),
            T::DistComb2Lp => self.dist_comb(x, c, -1.0, false),
            T::DistComb2Bp => self.dist_comb(x, c, -1.0, true),
            T::ScreamBp => self.scream(x, c, true),
            T::Wsp => {
                let k = (2.0 - 1.9 * res).max(0.08);
                let (lp, _, hp) = self.svf[0].tick(x, c.t.clamp(1e-4, 8.0), k);
                let s = &mut self.svf[0];
                s.ic1eq = asym_clip(s.ic1eq);
                s.ic2eq = asym_clip(s.ic2eq);
                morph3(c.var, lp, lp + hp, hp)
            }
            T::DjMixer => {
                // Left of centre a low-pass closes, right of it a high-pass opens; the two cross-fade just below
                // the centre, where both are open.
                let p = (fast_log2(cutoff / 20.0) / LOG2_1000).clamp(0.0, 1.0);
                let k = (1.414 - 1.3 * res).max(0.1);
                let lp = self.svf[0]
                    .tick(x, tan_g(20.0 * fast_exp2(LOG2_1000 * (2.0 * p).min(1.0)), sr), k)
                    .0;
                let hp = self.svf[1]
                    .tick(x, tan_g(20.0 * fast_exp2(LOG2_1000 * (2.0 * p - 1.0).max(0.0)), sr), k)
                    .2;
                let w = ((p - 0.47) / 0.03).clamp(0.0, 1.0);
                lp + (hp - lp) * w
            }
            T::Diffusor => {
                let n = 1 + (c.var * 7.0).round() as usize;
                let k = (2.0 - 1.9 * res).max(0.1);
                let g = c.t.clamp(1e-4, 8.0);
                let mut y = x;
                for s in self.svf.iter_mut().take(n) {
                    let (_, bp, _) = s.tick(y, g, k);
                    y -= 2.0 * k * bp;
                }
                y
            }
            T::PzSvf => {
                let fc = self.smoothed(cutoff, c.var, sr);
                let k = (2.0 - 1.92 * res).max(0.06);
                let (lp, _, hp) = self.svf[0].tick(x, tan_g(fc, sr), k);
                lp + 0.25 * hp
            }
            T::Comb2 => {
                let fb = res * 0.98;
                let d1 = (sr / cutoff).clamp(2.0, 4094.0);
                let d2 = (sr / (cutoff * fast_exp2((c.var - 0.5) * 4.0))).clamp(2.0, 4094.0);
                let d1 = self.glide(0, d1);
                let a = self.dread(0, 4095, d1);
                let s1 = (x + fb * a).tanh();
                self.dwrite(0, 4095, s1);
                let d2 = self.glide(1, d2);
                let b = self.dread(4096, 4095, d2);
                let s2 = (s1 + fb * b).tanh();
                self.dwrite(4096, 4095, s2);
                s2 * 0.6
            }
        };
        self.idx = (self.idx + 1) & BUF_MASK;
        y
    }
}

/// MIX at and under which the filter itself stands still and only the dry path runs.
const MIX_OFF: f32 = 1e-5;

/// Length of the crossfade from the old filter type to the new one.
pub const TYPE_FADE_S: f32 = 0.01;

#[derive(Clone)]
pub struct StereoSynthFilter {
    l: Chan,
    r: Chan,
    /// The type `l` and `r` run, once the filter has run.
    kind: Option<SynthFilterType>,
    /// The type before the last switch and its state, sounding while `fade` > 0.
    old: [Chan; 2],
    old_kind: SynthFilterType,
    /// Crossfade progress from the old type to `kind`, 0..1; 1 when no switch is under way.
    fade: f32,
    /// Weight of the filter over the input while it is switched on or off; below 0 until the first sample.
    on: f32,
    coef: Option<CoefCache>,
}

impl StereoSynthFilter {
    pub fn new() -> Self {
        Self {
            l: Chan::new(),
            r: Chan::new(),
            kind: None,
            old: [Chan::new(), Chan::new()],
            old_kind: SynthFilterType::MgLow12,
            fade: 1.0,
            on: -1.0,
            coef: None,
        }
    }

    pub fn reset(&mut self) {
        self.l.reset();
        self.r.reset();
        self.kind = None;
        self.fade = 1.0;
        self.on = -1.0;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn process_sample(
        &mut self,
        in_l: f32,
        in_r: f32,
        params: &SynthFilterParams,
        cutoff_mod_oct: f32,
        res_mod: f32,
        note_midi: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        self.process(
            in_l,
            in_r,
            params,
            &FilterExtra::default(),
            cutoff_mod_oct,
            res_mod,
            note_midi,
            sample_rate,
        )
    }

    /// A type change starts a `TYPE_FADE_S` crossfade from the old type, which keeps running, to the new one,
    /// which starts from rest on a faded-in input. A change during a crossfade waits for it to end. Switching the
    /// filter off or on crossfades with the input over the same time; it comes back on from rest.
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        in_l: f32,
        in_r: f32,
        params: &SynthFilterParams,
        extra: &FilterExtra,
        cutoff_mod_oct: f32,
        res_mod: f32,
        note_midi: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        let target = if params.enabled { 1.0 } else { 0.0 };
        let was = self.on;
        self.on = if was < 0.0 {
            target
        } else if target > was {
            (was + 1.0 / (TYPE_FADE_S * sample_rate)).min(1.0)
        } else if target < was {
            (was - 1.0 / (TYPE_FADE_S * sample_rate)).max(0.0)
        } else {
            was
        };
        if self.on <= 0.0 {
            self.kind = None;
            self.fade = 1.0;
            return (in_l, in_r);
        }
        if self.kind.is_none() && was >= 0.0 {
            // Back from off: what was left in the states would play out.
            self.l.reset();
            self.r.reset();
            for c in &mut self.old {
                c.reset();
            }
        }
        let y = self.filtered(
            in_l,
            in_r,
            params,
            extra,
            cutoff_mod_oct,
            res_mod,
            note_midi,
            sample_rate,
        );
        if self.on >= 1.0 {
            return y;
        }
        let w = 0.5 - 0.5 * (PI * self.on).cos();
        (in_l + (y.0 - in_l) * w, in_r + (y.1 - in_r) * w)
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn filtered(
        &mut self,
        in_l: f32,
        in_r: f32,
        params: &SynthFilterParams,
        extra: &FilterExtra,
        cutoff_mod_oct: f32,
        res_mod: f32,
        note_midi: f32,
        sample_rate: f32,
    ) -> (f32, f32) {
        let kind = match self.kind {
            Some(k) if k != params.kind && self.fade >= 1.0 => {
                core::mem::swap(&mut self.l, &mut self.old[0]);
                core::mem::swap(&mut self.r, &mut self.old[1]);
                self.l.reset();
                self.r.reset();
                self.old_kind = k;
                self.fade = 0.0;
                params.kind
            }
            Some(k) => k,
            None => params.kind,
        };
        self.kind = Some(kind);

        let kt_st = (note_midi - 48.0) * params.keytrack;
        let mod_st = kt_st + cutoff_mod_oct * 12.0;
        let res = (params.resonance + res_mod).clamp(0.0, 0.98);
        let pan_oct = (extra.pan.clamp(0.0, 1.0) - 0.5) * 2.0 * PAN_RANGE_OCT;
        let var = params.fat;
        let cached = match &self.coef {
            Some(c)
                if c.matches(
                    mod_st,
                    params.cutoff_hz,
                    res,
                    var,
                    params.drive,
                    sample_rate,
                    pan_oct,
                    extra.clean,
                ) =>
            {
                Some((c.c_l, c.c_r))
            }
            _ => None,
        };
        let (c_l, c_r) = match cached {
            Some(pair) => pair,
            None => {
                let base = params.cutoff_hz * fast_exp2(mod_st * (1.0 / 12.0));
                let top = sample_rate * 0.44;
                let c_l = Coef::new(
                    (base * fast_exp2(-pan_oct)).clamp(22.0, top),
                    res,
                    var,
                    params.drive,
                    sample_rate,
                    extra.clean,
                );
                let c_r = if pan_oct == 0.0 {
                    c_l
                } else {
                    Coef::new(
                        (base * fast_exp2(pan_oct)).clamp(22.0, top),
                        res,
                        var,
                        params.drive,
                        sample_rate,
                        extra.clean,
                    )
                };
                self.coef = Some(CoefCache {
                    mod_st,
                    cutoff_hz: params.cutoff_hz,
                    res,
                    var,
                    drive: params.drive,
                    sr: sample_rate,
                    pan_oct,
                    clean: extra.clean,
                    c_l,
                    c_r,
                });
                (c_l, c_r)
            }
        };
        if self.fade >= 1.0 {
            return Self::run(&mut self.l, &mut self.r, kind, in_l, in_r, params, extra, &c_l, &c_r);
        }
        // The new type takes the input faded in, so its own delays and resonances start smoothly too.
        self.fade = (self.fade + 1.0 / (TYPE_FADE_S * sample_rate)).min(1.0);
        let w = 0.5 - 0.5 * (PI * self.fade).cos();
        let new = Self::run(
            &mut self.l,
            &mut self.r,
            kind,
            in_l * w,
            in_r * w,
            params,
            extra,
            &c_l,
            &c_r,
        );
        let [ol, or] = &mut self.old;
        let old = Self::run(ol, or, self.old_kind, in_l, in_r, params, extra, &c_l, &c_r);
        (old.0 * (1.0 - w) + new.0, old.1 * (1.0 - w) + new.1)
    }

    /// One type on one pair of channel states: input stage, filter, output gain and MIX.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn run(
        l: &mut Chan,
        r: &mut Chan,
        kind: SynthFilterType,
        in_l: f32,
        in_r: f32,
        params: &SynthFilterParams,
        extra: &FilterExtra,
        c_l: &Coef,
        c_r: &Coef,
    ) -> (f32, f32) {
        let legacy = (kind as usize) < LEGACY_TYPES;
        let fat_drive = if legacy { params.fat } else { 0.0 };
        let pre_drive = 1.0 + params.drive * 4.5 + fat_drive * 1.4;
        let (g_in, g_out) = if extra.clean {
            (CLEAN_GAIN, 1.0 / CLEAN_GAIN)
        } else {
            (1.0, 1.0)
        };

        // The ladder types saturate inside their oversampled core; the legacy ones keep their plain input tanh, and
        // so does SampHold-, which must stay the input less (legacy) SampHold.
        let ladder = kind.is_ladder();
        let plain = legacy || kind == SynthFilterType::SampHoldMinus;
        let m = params.mix;
        let d = params.drive.clamp(0.0, 1.0);
        // The dry path always runs through the resampling that delays the wet one, so it is the same at every MIX.
        if m <= MIX_OFF {
            if !ladder && !plain {
                l.drive_weight(d);
                r.drive_weight(d);
            }
            l.wet_idle = true;
            r.wet_idle = true;
            return Self::dry(l, r, kind, ladder, plain, in_l, in_r);
        }
        if l.wet_idle {
            l.reset_wet();
            r.reset_wet();
        }
        let (x_l, x_r) = if ladder {
            (in_l * g_in * pre_drive, in_r * g_in * pre_drive)
        } else if plain {
            ((in_l * g_in * pre_drive).tanh(), (in_r * g_in * pre_drive).tanh())
        } else {
            (
                l.drive_stage(in_l * g_in, pre_drive, d),
                r.drive_stage(in_r * g_in, pre_drive, d),
            )
        };
        let wet_l = soft_limit(l.tick(kind, x_l, c_l, params.fat) * g_out);
        let wet_r = soft_limit(r.tick(kind, x_r, c_r, params.fat) * g_out);

        let comp = 1.0 / (1.0 + params.drive * 0.75 + fat_drive * 0.25);
        let (dry_l, dry_r) = Self::dry(l, r, kind, ladder, plain, in_l, in_r);
        (
            dry_l * (1.0 - m) + wet_l * comp * m,
            dry_r * (1.0 - m) + wet_r * comp * m,
        )
    }

    /// The input delayed as the wet path delays it: by the ladders' resampling, or by the drive stage's.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn dry(
        l: &mut Chan,
        r: &mut Chan,
        kind: SynthFilterType,
        ladder: bool,
        plain: bool,
        in_l: f32,
        in_r: f32,
    ) -> (f32, f32) {
        if ladder {
            let pre = kind.ladder_input_stage();
            (l.dry(in_l, pre), r.dry(in_r, pre))
        } else if !plain {
            (l.drive_dry(in_l), r.drive_dry(in_r))
        } else {
            (in_l, in_r)
        }
    }
}

impl Default for StereoSynthFilter {
    fn default() -> Self {
        Self::new()
    }
}

/// Bins of the display response: log-spaced from 20 Hz to 20 kHz.
pub const CURVE_BINS: usize = 128;

pub fn curve_freq(i: usize) -> f32 {
    20.0 * 1000f32.powf(i as f32 / (CURVE_BINS - 1) as f32)
}

/// Magnitude (dB) of the filter at `freqs`, measured from the impulse response of a fresh filter with these base
/// settings (enabled, no modulation, keytrack neutral). Left channel into `out_l`, right into `out_r`.
pub fn response_db(
    p: &SynthFilterParams,
    ex: &FilterExtra,
    sr: f32,
    freqs: &[f32],
    out_l: &mut [f32],
    out_r: &mut [f32],
) {
    use SynthFilterType as T;
    let mut p = SynthFilterParams { enabled: true, ..*p };
    if matches!(p.kind, T::ScreamLp | T::ScreamBp) {
        // Above half DRIVE the scream loop oscillates on its own; the curve shows the filter under it.
        p.drive = p.drive.min(0.5);
    }
    if p.kind.is_ladder() {
        // Past this the ladders oscillate on their own; the curve shows the filter just under it.
        p.resonance = p.resonance.min(0.95);
    }
    let hold = matches!(p.kind, T::SampHold | T::SampHoldMinus);
    let amp = if hold { 0.25 } else { 1e-3 };
    let max_len = (sr * 0.6) as usize;
    let quiet = (sr * 0.1) as usize;
    // Impulse response; `prime` presets the sample-and-hold phase. Returns the hold step per sample of L and R.
    let run = |prime: f32, hl: &mut Vec<f32>, hr: &mut Vec<f32>| {
        let mut f = StereoSynthFilter::new();
        f.l.sh_count = prime;
        f.r.sh_count = prime;
        let (mut peak, mut last_loud, mut inc) = (0.0_f32, 0usize, (1.0, 1.0));
        for i in 0..max_len {
            let x = if i == 0 { amp } else { 0.0 };
            let (l, r) = f.process(x, x, &p, ex, 0.0, 0.0, 48.0, sr);
            if i == 0 {
                let step = |c: f32| if c == 0.0 || prime != 0.0 { 1.0 } else { c };
                inc = (step(f.l.sh_count), step(f.r.sh_count));
            }
            let (l, r) = (l / amp, r / amp);
            let a = l.abs().max(r.abs());
            peak = peak.max(a);
            if a > peak * 1e-5 {
                last_loud = i;
            }
            hl.push(l);
            hr.push(r);
            if i >= quiet && i - last_loud > quiet {
                break;
            }
        }
        inc
    };
    let (mut hl, mut hr) = (Vec::with_capacity(16_384), Vec::with_capacity(16_384));
    if hold {
        // A sample and hold catches an impulse only at its sampling instants: average over where the impulse lands,
        // caught (weight = hold step) or missed.
        let (mut ml, mut mr) = (Vec::new(), Vec::new());
        let (il, ir) = run(0.0, &mut ml, &mut mr);
        run(1.0, &mut hl, &mut hr);
        let n = hl.len().max(ml.len());
        hl.resize(n, 0.0);
        hr.resize(n, 0.0);
        ml.resize(n, 0.0);
        mr.resize(n, 0.0);
        for i in 0..n {
            hl[i] = il * hl[i] + (1.0 - il) * ml[i];
            hr[i] = ir * hr[i] + (1.0 - ir) * mr[i];
        }
    } else {
        run(0.0, &mut hl, &mut hr);
    }
    let same = hl == hr;
    for (k, &fr) in freqs.iter().enumerate() {
        let c = 2.0 * (std::f64::consts::TAU * fr as f64 / sr as f64).cos();
        let goertzel = |h: &[f32]| {
            let (mut s1, mut s2) = (0.0_f64, 0.0_f64);
            for &v in h {
                let s0 = v as f64 + c * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let pw = (s1 * s1 + s2 * s2 - c * s1 * s2).max(1e-30);
            (10.0 * pw.log10()) as f32
        };
        out_l[k] = goertzel(&hl);
        out_r[k] = if same { out_l[k] } else { goertzel(&hr) };
    }
}

/// Slot `slot` (param id % 10) of a filter's ten params, 180..189 or 190..199.
pub fn set_param(f: &mut SynthFilterParams, ex: &mut FilterExtra, slot: u32, v: f32) {
    match slot {
        0 => f.enabled = v >= 0.5,
        1 => f.kind = SynthFilterType::from_u8(v as u8),
        2 => f.cutoff_hz = v.clamp(20.0, 20_000.0),
        3 => f.resonance = v.clamp(0.0, 0.98),
        4 => f.drive = v.clamp(0.0, 1.0),
        5 => f.fat = v.clamp(0.0, 1.0),
        6 => f.mix = v.clamp(0.0, 1.0),
        7 => f.keytrack = v.clamp(0.0, 1.0),
        8 => ex.pan = v.clamp(0.0, 1.0),
        9 => ex.clean = v >= 0.5,
        _ => {}
    }
}

/// Display curve: CURVE_BINS dB values for the left channel, then CURVE_BINS for the right.
pub fn write_curve_db(p: &SynthFilterParams, ex: &FilterExtra, sr: f32, dst: &mut [f32]) {
    let freqs: [f32; CURVE_BINS] = std::array::from_fn(curve_freq);
    let (l, r) = dst.split_at_mut(CURVE_BINS);
    response_db(p, ex, sr, &freqs, l, &mut r[..CURVE_BINS]);
}

#[cfg(test)]
#[path = "filter_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "filter_type_tests.rs"]
mod type_tests;

#[cfg(test)]
#[path = "filter_ladder_tests.rs"]
mod ladder_tests;

#[cfg(test)]
#[path = "filter_quality_tests.rs"]
mod quality_tests;

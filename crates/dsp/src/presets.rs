//! Factory Bass Synth + MAutoDynamicEq Presets showcasing Serum 2 synthesis
//! paired with Melda MAutoDynamicEq dynamic processing techniques.

use crate::dynamic_eq::detector::{DetectorMode, TransferShape};
use crate::dynamic_eq::filters::EqFilterType;
use crate::dynamic_eq::{BandChannel, DynamicEqParams, EqModMode, EqModTarget};
use crate::filter::{SynthFilterParams, SynthFilterType};
use crate::fx::{DistType, FxParams};
use crate::modulation::{
    EnvParams, LfoMode, LfoParams, ModDest, ModSlot, ModSource, NUM_ENVS, NUM_LFOS,
    NUM_MOD_SLOTS,
};
use crate::osc::{NoiseParams, NoiseType, OscMode, OscParams, OscRoute, SubParams, SubShape, WarpMode};

pub const NUM_PRESETS: usize = 8;

#[derive(Clone, Debug)]
pub struct SynthPreset {
    pub name: &'static str,
    pub category: &'static str,
    pub mono: bool,
    pub glide_ms: f32,
    pub osc: [OscParams; 3],
    pub sub: SubParams,
    pub noise: NoiseParams,
    pub filter1: SynthFilterParams,
    pub filter2: SynthFilterParams,
    pub filter_series: bool,
    pub envs: [EnvParams; NUM_ENVS],
    pub lfos: [LfoParams; NUM_LFOS],
    pub mod_slots: [ModSlot; NUM_MOD_SLOTS],
    pub fx: FxParams,
    pub eq: DynamicEqParams,
    pub kick_sc_enabled: bool,
    pub kick_audible: bool,
}

pub fn preset_name(index: usize) -> &'static str {
    match index % NUM_PRESETS {
        0 => "Neuro Reese Monster",
        1 => "Kick-Ducked Club Sub",
        2 => "Pitch-Track Harmonic Bass",
        3 => "Dubstep Wobble Growl",
        4 => "Chaos Lorenz Acid 303",
        5 => "Spectral Formant Bass",
        6 => "Granular M/S Sub Drone",
        _ => "Cyberpunk FM Mid-Bass",
    }
}

pub fn load_preset(index: usize) -> SynthPreset {
    match index % NUM_PRESETS {
        0 => preset_neuro_reese(),
        1 => preset_kick_ducked_sub(),
        2 => preset_pitch_track_harmonic(),
        3 => preset_dubstep_wobble(),
        4 => preset_chaos_acid(),
        5 => preset_spectral_formant(),
        6 => preset_granular_drone(),
        _ => preset_cyberpunk_fm(),
    }
}

fn base_preset(name: &'static str, category: &'static str) -> SynthPreset {
    let mut osc = [OscParams::default(); 3];
    osc[1].enabled = false;
    osc[2].enabled = false;

    let f2 = SynthFilterParams {
        enabled: false,
        ..Default::default()
    };

    let mut envs = [EnvParams::default(); NUM_ENVS];
    envs[1] = EnvParams {
        attack_ms: 8.0,
        hold_ms: 0.0,
        decay_ms: 420.0,
        sustain: 0.15,
        release_ms: 160.0,
    };
    envs[2] = EnvParams {
        attack_ms: 2.0,
        hold_ms: 0.0,
        decay_ms: 90.0,
        sustain: 0.0,
        release_ms: 60.0,
    };

    let mut lfos = [LfoParams::default(); NUM_LFOS];
    lfos[1].mode = LfoMode::ChaosLorenz;
    lfos[1].bpm_sync = false;
    lfos[1].rate_hz = 1.4;
    lfos[2].mode = LfoMode::Path;
    lfos[2].sync_div = 2; // 1 bar
    lfos[3].mode = LfoMode::SampleAndHold;
    lfos[3].sync_div = 7; // 1/16

    SynthPreset {
        name,
        category,
        mono: true,
        glide_ms: 35.0,
        osc,
        sub: SubParams::default(),
        noise: NoiseParams::default(),
        filter1: SynthFilterParams::default(),
        filter2: f2,
        filter_series: true,
        envs,
        lfos,
        mod_slots: [ModSlot::default(); NUM_MOD_SLOTS],
        fx: FxParams::default(),
        eq: DynamicEqParams::default(),
        kick_sc_enabled: false,
        kick_audible: false,
    }
}

fn preset_neuro_reese() -> SynthPreset {
    let mut p = base_preset("Neuro Reese Monster", "DnB / Neuro");
    p.glide_ms = 55.0;

    // OSC A: Reese Detune wavetable with 5-voice unison + Bend+/Mirror dual warp
    p.osc[0].enabled = true;
    p.osc[0].bank = 3; // Reese Detune
    p.osc[0].wt_pos = 0.42;
    p.osc[0].unison = 5;
    p.osc[0].detune = 0.28;
    p.osc[0].spread = 0.75;
    p.osc[0].warp1_mode = WarpMode::BendPlus;
    p.osc[0].warp1_amt = 0.35;
    p.osc[0].warp2_mode = WarpMode::FmFromOther;
    p.osc[0].warp2_amt = 0.22;
    p.osc[0].level = 0.85;

    // OSC B: Analog Bass one octave up feeding Filter 1 & FMing OSC A
    p.osc[1].enabled = true;
    p.osc[1].bank = 1;
    p.osc[1].octave = 0;
    p.osc[1].fine_cents = 14.0;
    p.osc[1].wt_pos = 0.55;
    p.osc[1].unison = 3;
    p.osc[1].detune = 0.24;
    p.osc[1].warp1_mode = WarpMode::Pwm;
    p.osc[1].warp1_amt = 0.3;
    p.osc[1].level = 0.55;

    // Clean phase-locked Direct Sub
    p.sub.enabled = true;
    p.sub.shape = SubShape::Sine;
    p.sub.octave = -1;
    p.sub.level = 0.72;
    p.sub.direct_out = true;

    // Filter 1: MG Low 24 + Filter 2: Phaser movement in series
    p.filter1 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::MgLow24,
        cutoff_hz: 680.0,
        resonance: 0.34,
        drive: 0.32,
        fat: 0.35,
        mix: 1.0,
        keytrack: 0.3,
    };
    p.filter2 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::Phaser,
        cutoff_hz: 920.0,
        resonance: 0.48,
        drive: 0.12,
        fat: 0.1,
        mix: 0.45,
        keytrack: 0.2,
    };
    p.filter_series = true;

    // Modulations
    p.lfos[0].shape = 1; // Sine
    p.lfos[0].sync_div = 2; // 1 bar slow Reese movement
    p.mod_slots[0] = ModSlot { source: ModSource::Lfo1, dest: ModDest::OscAWtPos, amount: 0.45, bipolar: true };
    p.mod_slots[1] = ModSlot { source: ModSource::Lfo1, dest: ModDest::Filter1Cutoff, amount: 0.38, bipolar: false };
    p.mod_slots[2] = ModSlot { source: ModSource::Lfo2, dest: ModDest::Filter2Cutoff, amount: 0.35, bipolar: true };
    p.mod_slots[3] = ModSlot { source: ModSource::Env2, dest: ModDest::Filter1Cutoff, amount: 0.42, bipolar: false };

    // FX
    p.fx.dist_type = DistType::Tube;
    p.fx.dist_drive = 0.48;
    p.fx.dist_mix = 0.75;
    p.fx.dist_split_hz = 115.0;
    p.fx.ott_depth = 0.42;
    p.fx.mono_below_hz = 130.0;

    // MAutoDynamicEq: Clean 28Hz HP, dynamic 240Hz mud cut, upward dynamic 1.6kHz mid bite, smooth saturation
    p.eq.soft_saturation = 0.22;
    p.eq.bands[0].enabled = true;
    p.eq.bands[0].filter_type = EqFilterType::LowShelf;
    p.eq.bands[0].freq_hz = 75.0;
    p.eq.bands[0].gain_db = 2.0;
    p.eq.bands[0].dynamics.dynamic_gain_db = -3.0;
    p.eq.bands[0].dynamics.threshold_db = -18.0;
    p.eq.bands[0].dynamics.mode = DetectorMode::Filtered;

    p.eq.bands[2].enabled = true;
    p.eq.bands[2].freq_hz = 240.0;
    p.eq.bands[2].q = 1.6;
    p.eq.bands[2].gain_db = -1.5;
    p.eq.bands[2].dynamics.dynamic_gain_db = -6.5;
    p.eq.bands[2].dynamics.threshold_db = -26.0;

    p.eq.bands[4].enabled = true;
    p.eq.bands[4].freq_hz = 1750.0;
    p.eq.bands[4].q = 1.1;
    p.eq.bands[4].gain_db = 1.5;
    p.eq.bands[4].dynamics.dynamic_gain_db = 5.0;
    p.eq.bands[4].dynamics.threshold_db = -30.0;
    p
}

fn preset_kick_ducked_sub() -> SynthPreset {
    let mut p = base_preset("Kick-Ducked Club Sub", "House / Techno");
    p.glide_ms = 20.0;
    p.kick_sc_enabled = true;
    p.kick_audible = true;

    p.osc[0].bank = 6; // Sub Harmonic
    p.osc[0].wt_pos = 0.42;
    p.osc[0].unison = 2;
    p.osc[0].detune = 0.1;
    p.osc[0].level = 0.8;

    p.sub.enabled = true;
    p.sub.shape = SubShape::RoundRect;
    p.sub.octave = -1;
    p.sub.level = 0.85;
    p.sub.direct_out = true;

    p.noise.enabled = true;
    p.noise.kind = NoiseType::SubClick;
    p.noise.level = 0.28;
    p.noise.one_shot = true;

    p.filter1 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::MgLow24,
        cutoff_hz: 380.0,
        resonance: 0.22,
        drive: 0.25,
        fat: 0.5,
        mix: 1.0,
        keytrack: 0.5,
    };
    p.mod_slots[0] = ModSlot { source: ModSource::Env2, dest: ModDest::Filter1Cutoff, amount: 0.55, bipolar: false };

    p.fx.dist_drive = 0.3;
    p.fx.dist_mix = 0.45;
    p.fx.dist_split_hz = 95.0;
    p.fx.hyper_enabled = false;
    p.fx.ott_depth = 0.25;

    // Classic MAutoDynamicEq Tutorial #2: Sidechain Kick Ducking Low-Shelf at 115 Hz (-18 dB dynamic!)
    p.eq.bands[0].enabled = true;
    p.eq.bands[0].filter_type = EqFilterType::LowShelf;
    p.eq.bands[0].freq_hz = 115.0;
    p.eq.bands[0].q = 0.65;
    p.eq.bands[0].gain_db = 1.5;
    p.eq.bands[0].dynamics.enabled = true;
    p.eq.bands[0].dynamics.sidechain = true;
    p.eq.bands[0].dynamics.mode = DetectorMode::EntireSpectrum;
    p.eq.bands[0].dynamics.dynamic_gain_db = -18.0;
    p.eq.bands[0].dynamics.threshold_db = -28.0;
    p.eq.bands[0].dynamics.attack_ms = 2.0;
    p.eq.bands[0].dynamics.release_ms = 140.0;
    p.eq.bands[0].dynamics.shape = TransferShape::Logarithmic;

    // Subtle transient accent on 1.2 kHz pluck
    p.eq.bands[4].enabled = true;
    p.eq.bands[4].freq_hz = 1200.0;
    p.eq.bands[4].gain_db = 0.0;
    p.eq.bands[4].dynamics.dynamic_gain_db = 6.0;
    p.eq.bands[4].dynamics.transient_mix = 0.85;
    p.eq.bands[4].dynamics.threshold_db = -32.0;
    p
}

fn preset_pitch_track_harmonic() -> SynthPreset {
    let mut p = base_preset("Pitch-Track Harmonic Bass", "Melda Pitch-Track");
    p.osc[0].bank = 1; // Analog Bass
    p.osc[0].wt_pos = 0.3;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.16;
    p.sub.enabled = true;
    p.sub.octave = -1;
    p.sub.level = 0.65;

    p.filter1.cutoff_hz = 1800.0;
    p.filter1.resonance = 0.18;
    p.fx.dist_drive = 0.25;
    p.fx.ott_depth = 0.22;

    // Classic MAutoDynamicEq Tutorial #3: Modulator 1 Pitch-Tracks fundamental + Linear Harmonics!
    p.eq.bands[0].enabled = true;
    p.eq.bands[0].filter_type = EqFilterType::Peak;
    p.eq.bands[0].freq_hz = 65.0;
    p.eq.bands[0].q = 2.8;
    p.eq.bands[0].gain_db = 2.5;
    p.eq.bands[0].dynamics.dynamic_gain_db = -5.0; // Levels uneven room/sub fundamental dynamically!
    p.eq.bands[0].dynamics.threshold_db = -22.0;
    p.eq.bands[0].dynamics.mode = DetectorMode::Filtered;

    // Band 2 tracks the octave (+12 st) and creates linear harmonic clones (2f, 3f, 4f, 5f)
    // so upper harmonics translate powerfully on small speakers & phones!
    p.eq.bands[1].enabled = true;
    p.eq.bands[1].filter_type = EqFilterType::Peak;
    p.eq.bands[1].freq_hz = 130.0;
    p.eq.bands[1].q = 3.2;
    p.eq.bands[1].gain_db = 2.5;
    p.eq.bands[1].dynamics.dynamic_gain_db = 4.5;
    p.eq.bands[1].dynamics.threshold_db = -28.0;
    p.eq.bands[1].harmonics.depth = 0.85;
    p.eq.bands[1].harmonics.linear = true;
    p.eq.bands[1].harmonics.semitones = 12.0;
    p.eq.bands[1].harmonics.max_count = 4;
    p.eq.bands[1].harmonics.grid_mask = 0b0000_1111;
    p.eq.bands[1].harmonics.dynamics_by_fundamental = true;

    p.eq.mods[0].enabled = true;
    p.eq.mods[0].mode = EqModMode::PitchTrack;
    p.eq.mods[0].target_band = 0;
    p.eq.mods[0].target_param = EqModTarget::BandFreq;
    p.eq.mods[0].pitch_offset_st = 0.0;

    p.eq.mods[1].enabled = true;
    p.eq.mods[1].mode = EqModMode::PitchTrack;
    p.eq.mods[1].target_band = 1;
    p.eq.mods[1].target_param = EqModTarget::BandFreq;
    p.eq.mods[1].pitch_offset_st = 12.0; // Track 2nd harmonic + harmonics clones!
    p
}

fn preset_dubstep_wobble() -> SynthPreset {
    let mut p = base_preset("Dubstep Wobble Growl", "Dubstep / Riddim");
    p.osc[0].bank = 2; // Monster Growl
    p.osc[0].wt_pos = 0.2;
    p.osc[0].unison = 4;
    p.osc[0].detune = 0.18;
    p.osc[0].warp1_mode = WarpMode::FmFromOther;
    p.osc[0].warp1_amt = 0.38;
    p.osc[0].warp2_mode = WarpMode::BendPlus;
    p.osc[0].warp2_amt = 0.35;

    p.osc[1].enabled = true;
    p.osc[1].bank = 0; // Sine FM modulator 1 octave up!
    p.osc[1].octave = 1;
    p.osc[1].wt_pos = 0.0;
    p.osc[1].route = OscRoute::None; // Modulator-only oscillator just like Serum 2!
    p.osc[1].level = 0.9;

    p.sub.enabled = true;
    p.sub.octave = -1;
    p.sub.level = 0.78;
    p.sub.direct_out = true;

    p.filter1 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::Formant,
        cutoff_hz: 450.0,
        resonance: 0.62,
        drive: 0.45,
        fat: 0.3,
        mix: 0.85,
        keytrack: 0.15,
    };
    p.filter2 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::MgLow24,
        cutoff_hz: 1600.0,
        resonance: 0.3,
        drive: 0.25,
        fat: 0.4,
        mix: 1.0,
        keytrack: 0.2,
    };

    p.lfos[0].shape = 6; // Sharkfin Growl
    p.lfos[0].sync_div = 5; // 1/8 wobble
    p.mod_slots[0] = ModSlot { source: ModSource::Lfo1, dest: ModDest::OscAWtPos, amount: 0.75, bipolar: false };
    p.mod_slots[1] = ModSlot { source: ModSource::Lfo1, dest: ModDest::Filter1Cutoff, amount: 0.65, bipolar: false };
    p.mod_slots[2] = ModSlot { source: ModSource::Lfo1, dest: ModDest::Filter2Cutoff, amount: 0.55, bipolar: false };
    p.mod_slots[3] = ModSlot { source: ModSource::Lfo1, dest: ModDest::OscAWarp1, amount: 0.45, bipolar: false };

    p.fx.dist_type = DistType::Diode;
    p.fx.dist_drive = 0.65;
    p.fx.dist_mix = 0.85;
    p.fx.ott_depth = 0.65;

    // Dynamic EQ taming harsh formant spike dynamically at 2.8 kHz + pumping Band-Shelf!
    p.eq.bands[3].enabled = true;
    p.eq.bands[3].filter_type = EqFilterType::BandShelf;
    p.eq.bands[3].freq_hz = 950.0;
    p.eq.bands[3].q = 1.4;
    p.eq.bands[3].gain_db = 2.0;
    p.eq.bands[3].dynamics.dynamic_gain_db = 4.5;
    p.eq.bands[3].dynamics.threshold_db = -26.0;

    p.eq.bands[5].enabled = true;
    p.eq.bands[5].freq_hz = 2900.0;
    p.eq.bands[5].q = 4.5;
    p.eq.bands[5].gain_db = 0.0;
    p.eq.bands[5].dynamics.dynamic_gain_db = -10.5;
    p.eq.bands[5].dynamics.threshold_db = -24.0;
    p
}

fn preset_chaos_acid() -> SynthPreset {
    let mut p = base_preset("Chaos Lorenz Acid 303", "Acid / Techno");
    p.glide_ms = 48.0;
    p.osc[0].bank = 5; // Acid 303
    p.osc[0].wt_pos = 0.35;
    p.osc[0].unison = 1;
    p.osc[0].warp1_mode = WarpMode::Sync;
    p.osc[0].warp1_amt = 0.18;
    p.sub.enabled = true;
    p.sub.shape = SubShape::Saw;
    p.sub.octave = -1;
    p.sub.level = 0.35;
    p.sub.direct_out = false;

    p.filter1 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::MgLow24,
        cutoff_hz: 320.0,
        resonance: 0.72,
        drive: 0.55,
        fat: 0.45,
        mix: 1.0,
        keytrack: 0.35,
    };

    p.envs[1].attack_ms = 2.0;
    p.envs[1].decay_ms = 240.0;
    p.envs[1].sustain = 0.05;
    p.lfos[1].mode = LfoMode::ChaosLorenz;
    p.lfos[1].rate_hz = 1.8;

    p.mod_slots[0] = ModSlot { source: ModSource::Env2, dest: ModDest::Filter1Cutoff, amount: 0.78, bipolar: false };
    p.mod_slots[1] = ModSlot { source: ModSource::Lfo2, dest: ModDest::OscAWtPos, amount: 0.55, bipolar: false };
    p.mod_slots[2] = ModSlot { source: ModSource::Lfo2, dest: ModDest::Filter1Res, amount: 0.2, bipolar: true };

    p.fx.dist_type = DistType::Diode;
    p.fx.dist_drive = 0.55;
    p.fx.dist_mix = 0.75;
    p.fx.delay_enabled = true;
    p.fx.delay_time_ms = 185.0;
    p.fx.delay_mix = 0.22;

    // Transient-decoupled Dynamic EQ controlling acid squelch peaks!
    p.eq.soft_saturation = 0.35;
    p.eq.analog = 0.45;
    p.eq.bands[4].enabled = true;
    p.eq.bands[4].freq_hz = 1450.0;
    p.eq.bands[4].q = 2.4;
    p.eq.bands[4].gain_db = 0.0;
    p.eq.bands[4].dynamics.dynamic_gain_db = -9.0;
    p.eq.bands[4].dynamics.transient_mix = 0.65;
    p.eq.bands[4].dynamics.threshold_db = -26.0;
    p
}

fn preset_spectral_formant() -> SynthPreset {
    let mut p = base_preset("Spectral Formant Bass", "Serum 2 Spectral");
    p.osc[0].mode = OscMode::Spectral;
    p.osc[0].wt_pos = 0.35;
    p.osc[0].warp1_amt = 0.35;
    p.osc[0].warp2_amt = 0.15;
    p.osc[0].spread = 0.7;

    p.osc[1].enabled = true;
    p.osc[1].mode = OscMode::Wavetable;
    p.osc[1].bank = 4; // FM Metallic
    p.osc[1].wt_pos = 0.3;
    p.osc[1].level = 0.48;

    p.sub.level = 0.75;
    p.filter1.kind = SynthFilterType::SvfLp24;
    p.filter1.cutoff_hz = 2200.0;
    p.filter1.resonance = 0.35;

    p.lfos[2].mode = LfoMode::Path;
    p.mod_slots[0] = ModSlot { source: ModSource::Lfo3, dest: ModDest::OscAWtPos, amount: 0.65, bipolar: false };
    p.mod_slots[1] = ModSlot { source: ModSource::Env2, dest: ModDest::Filter1Cutoff, amount: 0.45, bipolar: false };

    p.fx.dist_drive = 0.35;
    p.fx.ott_depth = 0.4;
    p.eq.soft_saturation = 0.25;
    p
}

fn preset_granular_drone() -> SynthPreset {
    let mut p = base_preset("Granular M/S Sub Drone", "Serum 2 Granular");
    p.mono = false;
    p.envs[0].attack_ms = 65.0;
    p.envs[0].release_ms = 650.0;

    p.osc[0].enabled = true;
    p.osc[0].bank = 6;
    p.osc[0].wt_pos = 0.28;
    p.osc[0].level = 0.55;

    p.osc[2].enabled = true;
    p.osc[2].mode = OscMode::Granular;
    p.osc[2].bank = 2; // Metallic Neuro sample cloud
    p.osc[2].wt_pos = 0.35;
    p.osc[2].warp1_amt = 0.55; // Grain density
    p.osc[2].warp2_amt = 0.45; // Grain length
    p.osc[2].detune = 0.35;
    p.osc[2].spread = 0.9;
    p.osc[2].level = 0.75;

    p.sub.level = 0.8;
    p.filter1.cutoff_hz = 1600.0;
    p.fx.delay_enabled = true;
    p.fx.delay_mix = 0.25;

    // MAutoDynamicEq in Mid/Side mode: High-Pass Side channel below 180 Hz + Dynamic Side Air Boost!
    p.eq.ms_mode = true;
    p.eq.bands[1].enabled = true;
    p.eq.bands[1].filter_type = EqFilterType::HighPass;
    p.eq.bands[1].freq_hz = 180.0;
    p.eq.bands[1].slope = 2; // 24 dB/oct Side HP
    p.eq.bands[1].channel = BandChannel::RightOrSide;

    p.eq.bands[6].enabled = true;
    p.eq.bands[6].filter_type = EqFilterType::HighShelf;
    p.eq.bands[6].freq_hz = 3200.0;
    p.eq.bands[6].gain_db = 2.0;
    p.eq.bands[6].channel = BandChannel::RightOrSide;
    p.eq.bands[6].dynamics.dynamic_gain_db = 5.5;
    p.eq.bands[6].dynamics.threshold_db = -34.0;
    p
}

fn preset_cyberpunk_fm() -> SynthPreset {
    let mut p = base_preset("Cyberpunk FM Mid-Bass", "Midtempo / Electro");
    p.osc[0].bank = 7; // Digital Brutal
    p.osc[0].wt_pos = 0.48;
    p.osc[0].unison = 4;
    p.osc[0].detune = 0.2;
    p.osc[0].warp1_mode = WarpMode::FmFromOther;
    p.osc[0].warp1_amt = 0.42;
    p.osc[0].warp2_mode = WarpMode::Wavefold;
    p.osc[0].warp2_amt = 0.32;

    p.osc[1].enabled = true;
    p.osc[1].bank = 4;
    p.osc[1].octave = 1;
    p.osc[1].semitone = 7; // +19 st fifth harmonic FM!
    p.osc[1].level = 0.65;
    p.osc[1].route = OscRoute::Filter2;

    p.sub.shape = SubShape::Square;
    p.sub.octave = -1;
    p.sub.level = 0.65;
    p.sub.direct_out = true;

    p.filter1 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::CombPlus,
        cutoff_hz: 240.0,
        resonance: 0.42,
        drive: 0.35,
        fat: 0.25,
        mix: 0.45,
        keytrack: 0.8,
    };
    p.filter2 = SynthFilterParams {
        enabled: true,
        kind: SynthFilterType::MgLow24,
        cutoff_hz: 2600.0,
        resonance: 0.28,
        drive: 0.4,
        fat: 0.4,
        mix: 1.0,
        keytrack: 0.3,
    };

    p.mod_slots[0] = ModSlot { source: ModSource::Env2, dest: ModDest::OscAWarp1, amount: 0.5, bipolar: false };
    p.mod_slots[1] = ModSlot { source: ModSource::Env2, dest: ModDest::Filter2Cutoff, amount: 0.55, bipolar: false };
    p.mod_slots[2] = ModSlot { source: ModSource::Lfo1, dest: ModDest::EqShift, amount: 0.25, bipolar: true };

    p.fx.dist_type = DistType::HardClip;
    p.fx.dist_drive = 0.55;
    p.fx.dist_mix = 0.65;
    p.fx.ott_depth = 0.58;
    p.eq.soft_saturation = 0.4;
    p.eq.analog = 0.3;
    p
}

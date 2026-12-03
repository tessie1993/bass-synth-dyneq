//! Factory Bass Synth + MAutoDynamicEq Presets showcasing Serum 2 synthesis
//! paired with Melda MAutoDynamicEq dynamic processing techniques.

use crate::dynamic_eq::detector::{DetectorMode, TransferShape};
use crate::dynamic_eq::filters::EqFilterType;
use crate::dynamic_eq::{BandChannel, DynamicEqParams, EqModMode, EqModTarget};
use crate::filter::{SynthFilterParams, SynthFilterType};
use crate::fx::{DistType, FxParams, M_CHORUS, M_REVERB, X_CHO, X_CMP, X_EQ, X_FLA, X_PHA, X_REV, X_SHF};
use crate::modulation::{
    EnvParams, LfoMode, LfoParams, ModDest, ModSlot, ModSource, NUM_ENVS, NUM_LFOS,
    NUM_MOD_SLOTS,
};
use crate::osc::{NoiseParams, NoiseType, OscMode, OscParams, OscRoute, SubParams, SubShape, WarpMode};

pub const NUM_PRESETS: usize = FACTORY.len();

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
    pub arp: crate::arp::ArpParams,
    pub eq: DynamicEqParams,
    pub kick_sc_enabled: bool,
    pub kick_audible: bool,
}

const FACTORY: [fn() -> SynthPreset; 42] = [
    preset_neuro_reese,
    preset_kick_ducked_sub,
    preset_pitch_track_harmonic,
    preset_dubstep_wobble,
    preset_chaos_acid,
    preset_spectral_formant,
    preset_granular_drone,
    preset_cyberpunk_fm,
    preset_808_long_sub,
    preset_garage_organ,
    preset_dnb_foghorn,
    preset_riddim_yoi,
    preset_techno_rumble,
    preset_talking_vowel,
    preset_house_pluck,
    preset_detuned_hoover,
    preset_wavefold_screech,
    preset_trap_glide_808,
    preset_fm_donk,
    preset_liquid_roller,
    preset_tearout_laser,
    preset_sah_robot,
    preset_pwm_synthwave,
    preset_macro_morph,
    preset_arp_acid_runner,
    preset_reverb_cathedral_sub,
    preset_chorus_juno,
    preset_flanger_jet_reese,
    preset_phaser_funk,
    preset_freq_shift_alien,
    preset_drawn_stutter,
    preset_multisample_slap,
    preset_compressed_punch,
    preset_env4_zap,
    preset_eight_macro,
    preset_lfo_stack,
    preset_random_arp_garage,
    preset_pump_bass,
    preset_wide_side_reese,
    preset_velocity_pluck,
    preset_dub_techno_stab,
    preset_jump_up_wobble,
];

pub fn preset_name(index: usize) -> &'static str {
    load_preset(index).name
}

pub fn preset_category(index: usize) -> &'static str {
    load_preset(index).category
}

pub fn load_preset(index: usize) -> SynthPreset {
    FACTORY[index % NUM_PRESETS]()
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
        arp: crate::arp::ArpParams::default(),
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
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWtPos, 0.45, true);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.38, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo2, ModDest::Filter2Cutoff, 0.35, true);
    p.mod_slots[3] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.42, false);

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
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.55, false);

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
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWtPos, 0.75, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.65, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo1, ModDest::Filter2Cutoff, 0.55, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.45, false);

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

    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.78, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo2, ModDest::OscAWtPos, 0.55, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo2, ModDest::Filter1Res, 0.2, true);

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
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo3, ModDest::OscAWtPos, 0.65, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.45, false);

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

    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::OscAWarp1, 0.5, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::Filter2Cutoff, 0.55, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo1, ModDest::EqShift, 0.25, true);

    p.fx.dist_type = DistType::HardClip;
    p.fx.dist_drive = 0.55;
    p.fx.dist_mix = 0.65;
    p.fx.ott_depth = 0.58;
    p.eq.soft_saturation = 0.4;
    p.eq.analog = 0.3;
    p
}

fn lp(kind: SynthFilterType, cutoff_hz: f32, resonance: f32, drive: f32) -> SynthFilterParams {
    SynthFilterParams { enabled: true, kind, cutoff_hz, resonance, drive, fat: 0.3, mix: 1.0, keytrack: 0.25 }
}

fn env(attack_ms: f32, decay_ms: f32, sustain: f32, release_ms: f32) -> EnvParams {
    EnvParams { attack_ms, hold_ms: 0.0, decay_ms, sustain, release_ms }
}

fn preset_808_long_sub() -> SynthPreset {
    let mut p = base_preset("808 Long Sub", "Sub / 808");
    p.glide_ms = 60.0;
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.0;
    p.osc[0].unison = 1;
    p.osc[0].level = 0.9;
    p.sub.level = 0.85;
    p.noise.enabled = true;
    p.noise.level = 0.3;
    p.filter1 = lp(SynthFilterType::MgLow24, 260.0, 0.1, 0.35);
    p.envs[0] = env(1.0, 1800.0, 0.0, 420.0);
    p.envs[2] = env(0.5, 55.0, 0.0, 40.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env3, ModDest::PitchAll, 0.55, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env3, ModDest::Filter1Cutoff, 0.5, false);
    p.fx.dist_type = DistType::SoftClip;
    p.fx.dist_drive = 0.45;
    p.fx.dist_split_hz = 20.0;
    p.fx.hyper_enabled = false;
    p
}

fn preset_garage_organ() -> SynthPreset {
    let mut p = base_preset("UK Garage Organ Bass", "Garage / House");
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.1;
    p.osc[0].unison = 1;
    p.osc[1].enabled = true;
    p.osc[1].bank = 0;
    p.osc[1].octave = 1;
    p.osc[1].level = 0.45;
    p.osc[2].enabled = true;
    p.osc[2].bank = 0;
    p.osc[2].octave = 1;
    p.osc[2].semitone = 7;
    p.osc[2].level = 0.25;
    p.sub.level = 0.6;
    p.filter1 = lp(SynthFilterType::SvfLp12, 1100.0, 0.12, 0.1);
    p.envs[0] = env(2.0, 260.0, 0.35, 90.0);
    p.envs[1] = env(1.0, 140.0, 0.0, 80.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.35, false);
    p.mod_slots[1] = ModSlot::to(ModSource::Velocity, 138, 0.3, false);
    p.fx.dist_drive = 0.2;
    p.fx.ott_depth = 0.2;
    p
}

fn preset_dnb_foghorn() -> SynthPreset {
    let mut p = base_preset("DnB Foghorn", "Drum & Bass");
    p.osc[0].bank = 3;
    p.osc[0].wt_pos = 0.55;
    p.osc[0].unison = 5;
    p.osc[0].detune = 0.3;
    p.osc[0].warp1_mode = WarpMode::AsymPlus;
    p.osc[0].warp1_amt = 0.3;
    p.osc[1].enabled = true;
    p.osc[1].bank = 1;
    p.osc[1].unison = 3;
    p.osc[1].detune = 0.22;
    p.osc[1].level = 0.6;
    p.filter1 = lp(SynthFilterType::MgLow24, 420.0, 0.35, 0.5);
    p.envs[1] = env(180.0, 900.0, 0.6, 300.0);
    p.lfos[1].rate_hz = 0.35;
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.5, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo2, ModDest::OscAWtPos, 0.3, true);
    p.mod_slots[2] = ModSlot::to(ModSource::Env2, 108, 0.25, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Macro1, ModDest::DistDrive, 0.5, false);
    p.fx.dist_type = DistType::Tube;
    p.fx.dist_drive = 0.5;
    p.fx.ott_depth = 0.55;
    p
}

fn preset_riddim_yoi() -> SynthPreset {
    let mut p = base_preset("Riddim Yoi", "Dubstep / Riddim");
    p.osc[0].bank = 2;
    p.osc[0].wt_pos = 0.1;
    p.osc[0].unison = 2;
    p.osc[0].detune = 0.08;
    p.osc[0].warp1_mode = WarpMode::Sync;
    p.osc[0].warp1_amt = 0.2;
    p.filter1 = SynthFilterParams { kind: SynthFilterType::Formant, cutoff_hz: 380.0, resonance: 0.7, drive: 0.5, ..lp(SynthFilterType::Formant, 380.0, 0.7, 0.5) };
    p.filter2 = lp(SynthFilterType::SvfNotch, 1200.0, 0.5, 0.2);
    p.lfos[0].shape = 2;
    p.lfos[0].sync_div = 4;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.7, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWtPos, 0.8, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.5, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Lfo1, ModDest::Filter2Cutoff, 0.4, true);
    p.mod_slots[4] = ModSlot::to(ModSource::Macro1, 233, 0.6, true);
    p.fx.dist_type = DistType::HardClip;
    p.fx.dist_drive = 0.7;
    p.fx.dist_mix = 0.9;
    p.fx.ott_depth = 0.7;
    p
}

fn preset_techno_rumble() -> SynthPreset {
    let mut p = base_preset("Techno Rumble", "Acid / Techno");
    p.osc[0].bank = 6;
    p.osc[0].wt_pos = 0.3;
    p.osc[0].unison = 1;
    p.noise.enabled = true;
    p.noise.kind = NoiseType::Pink;
    p.noise.one_shot = false;
    p.noise.level = 0.35;
    p.filter1 = lp(SynthFilterType::MgLow24, 140.0, 0.3, 0.6);
    p.envs[0] = env(12.0, 380.0, 0.25, 260.0);
    p.lfos[0].shape = 3;
    p.lfos[0].sync_div = 4;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.3, false);
    p.mod_slots[1] = ModSlot::to(ModSource::Lfo1, 172, 0.4, false);
    p.mod_slots[2] = ModSlot::to(ModSource::Lfo1, 286, 0.3, false);
    p.fx.dist_type = DistType::Tube;
    p.fx.dist_drive = 0.6;
    p.fx.dist_split_hz = 20.0;
    p.fx.delay_enabled = true;
    p.fx.delay_time_ms = 117.0;
    p.fx.delay_feedback = 0.55;
    p.fx.delay_mix = 0.3;
    p.fx.mono_below_hz = 200.0;
    p.kick_sc_enabled = true;
    p
}

fn preset_talking_vowel() -> SynthPreset {
    let mut p = base_preset("Talking Vowel Bass", "Dubstep / Riddim");
    p.osc[0].mode = OscMode::Spectral;
    p.osc[0].bank = 2;
    p.osc[0].wt_pos = 0.4;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.12;
    p.filter1 = lp(SynthFilterType::Formant, 500.0, 0.75, 0.35);
    p.filter2 = lp(SynthFilterType::SvfBp12, 1400.0, 0.45, 0.2);
    p.filter2.mix = 0.5;
    p.lfos[2].sync_div = 3;
    p.lfos[3].sync_div = 5;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo3, ModDest::Filter1Cutoff, 0.6, true);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo4, ModDest::Filter2Cutoff, 0.5, true);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo3, ModDest::OscAWtPos, 0.5, true);
    p.mod_slots[3] = ModSlot::to(ModSource::Lfo4, 196, 0.4, false);
    p.fx.dist_type = DistType::Diode;
    p.fx.dist_drive = 0.5;
    p.fx.ott_depth = 0.6;
    p
}

fn preset_house_pluck() -> SynthPreset {
    let mut p = base_preset("House Pluck Bass", "Garage / House");
    p.osc[0].bank = 1;
    p.osc[0].wt_pos = 0.45;
    p.osc[0].unison = 2;
    p.osc[0].detune = 0.1;
    p.sub.level = 0.55;
    p.filter1 = lp(SynthFilterType::MgLow12, 240.0, 0.3, 0.25);
    p.envs[0] = env(1.0, 220.0, 0.1, 110.0);
    p.envs[1] = env(0.5, 130.0, 0.0, 90.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.7, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Velocity, ModDest::Filter1Cutoff, 0.25, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Env2, ModDest::OscAWtPos, 0.3, false);
    p.fx.dist_drive = 0.3;
    p.kick_sc_enabled = true;
    p
}

fn preset_detuned_hoover() -> SynthPreset {
    let mut p = base_preset("Detuned Hoover Bass", "Rave / Hardcore");
    p.glide_ms = 90.0;
    for (i, o) in p.osc.iter_mut().enumerate() {
        o.enabled = true;
        o.bank = 1;
        o.wt_pos = 0.6;
        o.unison = 5;
        o.detune = 0.45;
        o.spread = 0.8;
        o.octave = i as i32 - 1;
        o.level = 0.6;
        o.warp1_mode = WarpMode::Pwm;
        o.warp1_amt = 0.3;
    }
    p.filter1 = lp(SynthFilterType::SvfLp24, 1800.0, 0.2, 0.3);
    p.envs[2] = env(1.0, 320.0, 0.0, 100.0);
    p.lfos[0].shape = 1;
    p.lfos[0].bpm_sync = false;
    p.lfos[0].rate_hz = 5.5;
    p.mod_slots[0] = ModSlot::new(ModSource::Env3, ModDest::PitchAll, -0.35, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.3, true);
    p.mod_slots[2] = ModSlot::to(ModSource::Lfo1, 134, 0.3, true);
    p.mod_slots[3] = ModSlot::to(ModSource::Lfo1, 154, -0.3, true);
    p.fx.hyper_mix = 0.5;
    p.fx.dim_mix = 0.4;
    p.fx.mono_below_hz = 140.0;
    p
}

fn preset_wavefold_screech() -> SynthPreset {
    let mut p = base_preset("Wavefold Screech", "Neuro / Tearout");
    p.osc[0].bank = 7;
    p.osc[0].wt_pos = 0.25;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.15;
    p.osc[0].warp1_mode = WarpMode::Wavefold;
    p.osc[0].warp1_amt = 0.3;
    p.osc[0].warp2_mode = WarpMode::Mirror;
    p.osc[0].warp2_amt = 0.2;
    p.filter1 = lp(SynthFilterType::SvfBp12, 700.0, 0.55, 0.5);
    p.filter2 = lp(SynthFilterType::CombPlus, 900.0, 0.5, 0.2);
    p.filter2.mix = 0.45;
    p.lfos[0].shape = 6;
    p.lfos[0].sync_div = 5;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.6, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.55, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo2, ModDest::Filter2Cutoff, 0.4, true);
    p.mod_slots[3] = ModSlot::new(ModSource::Lfo2, ModDest::OscAWarp2, 0.4, true);
    p.fx.dist_type = DistType::Wavefold;
    p.fx.dist_drive = 0.55;
    p.fx.dist_mix = 0.8;
    p.fx.ott_depth = 0.7;
    p
}

fn preset_trap_glide_808() -> SynthPreset {
    let mut p = base_preset("Trap Glide 808", "Sub / 808");
    p.glide_ms = 220.0;
    p.osc[0].bank = 6;
    p.osc[0].wt_pos = 0.2;
    p.osc[0].unison = 1;
    p.sub.shape = SubShape::Triangle;
    p.sub.level = 0.9;
    p.filter1 = lp(SynthFilterType::MgLow24, 520.0, 0.15, 0.55);
    p.envs[0] = env(1.0, 2600.0, 0.3, 500.0);
    p.envs[2] = env(0.5, 70.0, 0.0, 50.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env3, ModDest::PitchAll, 0.4, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env1, ModDest::DistDrive, 0.3, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Macro1, ModDest::Filter1Cutoff, 0.6, false);
    p.fx.dist_type = DistType::Tube;
    p.fx.dist_drive = 0.6;
    p.fx.dist_split_hz = 20.0;
    p.fx.hyper_enabled = false;
    p
}

fn preset_fm_donk() -> SynthPreset {
    let mut p = base_preset("FM Donk", "Rave / Hardcore");
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.0;
    p.osc[0].unison = 1;
    p.osc[0].warp1_mode = WarpMode::FmFromOther;
    p.osc[0].warp1_amt = 0.15;
    p.osc[1].enabled = true;
    p.osc[1].bank = 0;
    p.osc[1].octave = 1;
    p.osc[1].semitone = 7;
    p.osc[1].route = OscRoute::None;
    p.filter1 = lp(SynthFilterType::SvfLp12, 2400.0, 0.1, 0.2);
    p.envs[0] = env(0.5, 260.0, 0.0, 120.0);
    p.envs[1] = env(0.5, 85.0, 0.0, 60.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::OscAWarp1, 0.8, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::PitchAll, 0.2, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Velocity, ModDest::OscAWarp1, 0.25, false);
    p.fx.dist_type = DistType::SoftClip;
    p.fx.dist_drive = 0.4;
    p
}

fn preset_liquid_roller() -> SynthPreset {
    let mut p = base_preset("Liquid Roller", "Drum & Bass");
    p.osc[0].bank = 3;
    p.osc[0].wt_pos = 0.3;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.14;
    p.sub.level = 0.8;
    p.filter1 = lp(SynthFilterType::MgLow24, 300.0, 0.2, 0.3);
    p.lfos[0].shape = 1;
    p.lfos[0].sync_div = 3;
    p.lfos[0].trig = crate::modulation::LfoTrig::Free;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.3, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.3, false);
    p.mod_slots[2] = ModSlot::to(ModSource::Lfo1, 108, 0.15, false);
    p.mod_slots[3] = ModSlot::to(ModSource::NotePitch, 183, 0.2, false);
    p.fx.dist_drive = 0.25;
    p.fx.dim_mix = 0.35;
    p
}

fn preset_tearout_laser() -> SynthPreset {
    let mut p = base_preset("Tearout Laser", "Neuro / Tearout");
    p.osc[0].bank = 4;
    p.osc[0].wt_pos = 0.5;
    p.osc[0].unison = 4;
    p.osc[0].detune = 0.2;
    p.osc[0].warp1_mode = WarpMode::Sync;
    p.osc[0].warp1_amt = 0.6;
    p.osc[0].warp2_mode = WarpMode::Quantize;
    p.osc[0].warp2_amt = 0.15;
    p.filter1 = lp(SynthFilterType::SvfHp12, 90.0, 0.3, 0.4);
    p.filter2 = lp(SynthFilterType::Phaser, 1100.0, 0.6, 0.2);
    p.envs[1] = env(0.5, 480.0, 0.0, 200.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::OscAWarp1, -0.55, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::PitchAll, 0.5, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo2, ModDest::Filter2Cutoff, 0.5, true);
    p.mod_slots[3] = ModSlot::new(ModSource::Env2, ModDest::OscAWtPos, 0.4, false);
    p.fx.dist_type = DistType::Bitcrush;
    p.fx.dist_drive = 0.35;
    p.fx.ott_depth = 0.75;
    p.fx.delay_enabled = true;
    p.fx.delay_mix = 0.15;
    p
}

fn preset_sah_robot() -> SynthPreset {
    let mut p = base_preset("S&H Robot Bass", "Experimental");
    p.osc[0].bank = 7;
    p.osc[0].wt_pos = 0.5;
    p.osc[0].unison = 2;
    p.osc[0].warp1_mode = WarpMode::Quantize;
    p.osc[0].warp1_amt = 0.3;
    p.filter1 = lp(SynthFilterType::SvfBp12, 600.0, 0.6, 0.3);
    p.lfos[3].sync_div = 7;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo4, ModDest::Filter1Cutoff, 0.7, true);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo4, ModDest::OscAWtPos, 0.6, true);
    p.mod_slots[2] = ModSlot::to(ModSource::Lfo4, 117, 0.6, true);
    p.mod_slots[3] = ModSlot::new(ModSource::Lfo4, ModDest::EqBand4Freq, 0.3, true);
    p.fx.dist_type = DistType::Bitcrush;
    p.fx.dist_drive = 0.45;
    p.eq.bands[3].enabled = true;
    p.eq.bands[3].freq_hz = 900.0;
    p.eq.bands[3].q = 3.0;
    p.eq.bands[3].gain_db = 5.0;
    p
}

fn preset_pwm_synthwave() -> SynthPreset {
    let mut p = base_preset("PWM Synthwave Bass", "Retro");
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 1.0;
    p.osc[0].unison = 2;
    p.osc[0].detune = 0.1;
    p.osc[0].warp1_mode = WarpMode::Pwm;
    p.osc[0].warp1_amt = 0.4;
    p.osc[1].enabled = true;
    p.osc[1].bank = 1;
    p.osc[1].wt_pos = 0.5;
    p.osc[1].level = 0.5;
    p.filter1 = lp(SynthFilterType::MgLow24, 380.0, 0.3, 0.2);
    p.envs[0] = env(2.0, 400.0, 0.6, 180.0);
    p.envs[1] = env(1.0, 300.0, 0.1, 150.0);
    p.lfos[0].shape = 0;
    p.lfos[0].bpm_sync = false;
    p.lfos[0].rate_hz = 0.8;
    p.lfos[0].trig = crate::modulation::LfoTrig::Free;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.3, true);
    p.mod_slots[1] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.55, false);
    p.fx.dist_drive = 0.2;
    p.fx.hyper_mix = 0.35;
    p.fx.dim_mix = 0.35;
    p.fx.delay_enabled = true;
    p.fx.delay_time_ms = 350.0;
    p.fx.delay_mix = 0.12;
    p
}

fn preset_macro_morph() -> SynthPreset {
    let mut p = base_preset("Macro Morph Playground", "Experimental");
    p.osc[0].bank = 2;
    p.osc[0].wt_pos = 0.0;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.1;
    p.osc[0].warp1_mode = WarpMode::BendPlus;
    p.osc[1].enabled = true;
    p.osc[1].bank = 4;
    p.osc[1].level = 0.0;
    p.filter1 = lp(SynthFilterType::MgLow24, 300.0, 0.3, 0.3);
    p.lfos[0].sync_div = 5;
    p.mod_slots[0] = ModSlot::new(ModSource::Macro1, ModDest::OscAWtPos, 1.0, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Macro1, ModDest::OscAWarp1, 0.6, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Macro2, ModDest::Filter1Cutoff, 0.8, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Macro2, ModDest::Filter1Res, 0.4, false);
    p.mod_slots[4] = ModSlot::to(ModSource::Macro3, 138, 0.9, false);
    p.mod_slots[5] = ModSlot::new(ModSource::Macro3, ModDest::DistDrive, 0.5, false);
    p.mod_slots[6] = ModSlot::to(ModSource::Macro4, 233, 0.8, false);
    p.mod_slots[7] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.35, false);
    p.mod_slots[8] = ModSlot::to(ModSource::Macro4, 276, 0.6, false);
    p
}

fn preset_arp_acid_runner() -> SynthPreset {
    let mut p = preset_chaos_acid();
    p.name = "Arp Acid Runner";
    p.category = "Arp / Sequence";
    p.glide_ms = 20.0;
    p.arp.enabled = true;
    p.arp.mode = 0;
    p.arp.rate_div = 3;
    p.arp.octaves = 2;
    p.arp.gate = 0.55;
    p.envs[0] = env(1.0, 180.0, 0.3, 80.0);
    p
}

fn preset_reverb_cathedral_sub() -> SynthPreset {
    let mut p = base_preset("Cathedral Sub", "Sub / 808");
    p.osc[0].bank = 6;
    p.osc[0].wt_pos = 0.4;
    p.osc[0].unison = 1;
    p.filter1 = lp(SynthFilterType::MgLow24, 700.0, 0.15, 0.2);
    p.envs[0] = env(3.0, 900.0, 0.4, 600.0);
    p.fx.ext[X_REV] = 1.0;
    p.fx.ext[X_REV + 1] = 0.85;
    p.fx.ext[X_REV + 4] = 0.45;
    p.fx.split[M_REVERB as usize] = 1;
    p.fx.split_hz = 180.0;
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.4, false);
    p
}

fn preset_chorus_juno() -> SynthPreset {
    let mut p = base_preset("Chorus Juno Bass", "Retro");
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.66;
    p.osc[0].unison = 1;
    p.sub.shape = SubShape::Square;
    p.sub.level = 0.5;
    p.sub.direct_out = false;
    p.filter1 = lp(SynthFilterType::MgLow24, 420.0, 0.35, 0.15);
    p.envs[0] = env(2.0, 500.0, 0.5, 200.0);
    p.envs[1] = env(1.0, 280.0, 0.1, 180.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.5, false);
    p.fx.dist_drive = 0.15;
    p.fx.hyper_enabled = false;
    p.fx.ext[X_CHO] = 1.0;
    p.fx.ext[X_CHO + 1] = 0.6;
    p.fx.ext[X_CHO + 2] = 0.55;
    p.fx.ext[X_CHO + 3] = 0.7;
    p.fx.split[M_CHORUS as usize] = 1;
    p
}

fn preset_flanger_jet_reese() -> SynthPreset {
    let mut p = preset_neuro_reese();
    p.name = "Flanger Jet Reese";
    p.category = "Neuro / Tearout";
    p.fx.ext[X_FLA] = 1.0;
    p.fx.ext[X_FLA + 1] = 0.12;
    p.fx.ext[X_FLA + 2] = 0.8;
    p.fx.ext[X_FLA + 3] = 0.7;
    p.fx.ext[X_FLA + 4] = 0.6;
    p.mod_slots[8] = ModSlot::to(ModSource::Macro1, 1448, 0.4, false);
    p
}

fn preset_phaser_funk() -> SynthPreset {
    let mut p = base_preset("Phaser Funk Bass", "Garage / House");
    p.osc[0].bank = 1;
    p.osc[0].wt_pos = 0.3;
    p.osc[0].unison = 1;
    p.osc[1].enabled = true;
    p.osc[1].bank = 0;
    p.osc[1].wt_pos = 1.0;
    p.osc[1].level = 0.4;
    p.filter1 = lp(SynthFilterType::SvfLp12, 900.0, 0.3, 0.2);
    p.envs[0] = env(1.0, 240.0, 0.25, 100.0);
    p.envs[1] = env(1.0, 160.0, 0.0, 100.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.6, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Velocity, ModDest::Filter1Cutoff, 0.3, false);
    p.fx.ext[X_PHA] = 1.0;
    p.fx.ext[X_PHA + 1] = 0.5;
    p.fx.ext[X_PHA + 3] = 0.6;
    p.fx.ext[X_PHA + 4] = 0.7;
    p
}

fn preset_freq_shift_alien() -> SynthPreset {
    let mut p = base_preset("Freq Shift Alien", "Experimental");
    p.osc[0].bank = 4;
    p.osc[0].wt_pos = 0.4;
    p.osc[0].unison = 2;
    p.filter1 = lp(SynthFilterType::SvfBp12, 800.0, 0.4, 0.3);
    p.fx.ext[X_SHF] = 1.0;
    p.fx.ext[X_SHF + 1] = 35.0;
    p.fx.ext[X_SHF + 2] = 0.6;
    p.fx.ext[X_SHF + 3] = 0.6;
    p.fx.split[crate::fx::M_SHIFT as usize] = 1;
    p.mod_slots[0] = ModSlot::to(ModSource::Lfo2, 1441, 0.2, true);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo3, ModDest::Filter1Cutoff, 0.5, true);
    p
}

fn preset_drawn_stutter() -> SynthPreset {
    let mut p = preset_dubstep_wobble();
    p.name = "Drawn LFO Stutter";
    p.category = "Dubstep / Riddim";
    p.lfos[0].mode = LfoMode::Custom;
    p.lfos[0].sync_div = 2;
    p.lfos[0].custom = [1.0, 0.1, 0.9, 0.1, 0.7, 0.7, 0.1, 0.1, 1.0, 0.6, 0.3, 0.0, 0.8, 0.0, 0.8, 0.0];
    p.lfos[0].smooth = 0.0;
    p
}

fn preset_multisample_slap() -> SynthPreset {
    let mut p = base_preset("Multisample Slap Bass", "Sampled");
    p.mono = false;
    p.osc[0].mode = OscMode::Multisample;
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.0;
    p.osc[0].unison = 1;
    p.sub.level = 0.45;
    p.filter1 = lp(SynthFilterType::SvfLp12, 2600.0, 0.15, 0.1);
    p.envs[0] = env(1.0, 700.0, 0.2, 200.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Velocity, ModDest::Filter1Cutoff, 0.4, false);
    p.fx.dist_drive = 0.2;
    p.fx.ext[X_CMP] = 1.0;
    p.fx.ext[X_CMP + 5] = 4.0;
    p
}

fn preset_compressed_punch() -> SynthPreset {
    let mut p = base_preset("Compressed Punch Bass", "Garage / House");
    p.osc[0].bank = 1;
    p.osc[0].wt_pos = 0.2;
    p.osc[0].unison = 2;
    p.osc[0].detune = 0.08;
    p.noise.enabled = true;
    p.filter1 = lp(SynthFilterType::MgLow24, 360.0, 0.25, 0.4);
    p.envs[0] = env(1.0, 320.0, 0.4, 120.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env3, ModDest::Filter1Cutoff, 0.7, false);
    p.fx.ext[X_CMP] = 1.0;
    p.fx.ext[X_CMP + 1] = -24.0;
    p.fx.ext[X_CMP + 2] = 6.0;
    p.fx.ext[X_CMP + 3] = 25.0;
    p.fx.ext[X_CMP + 5] = 6.0;
    p.fx.ext[X_EQ] = 1.0;
    p.fx.ext[X_EQ + 1] = 4.0;
    p.fx.ext[X_EQ + 3] = -3.0;
    p.fx.ext[X_EQ + 4] = 350.0;
    p.fx.ext[X_EQ + 6] = 3.0;
    p
}

fn preset_env4_zap() -> SynthPreset {
    let mut p = base_preset("ENV 4 Pitch Zap", "Rave / Hardcore");
    p.osc[0].bank = 0;
    p.osc[0].wt_pos = 0.33;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.12;
    p.filter1 = lp(SynthFilterType::MgLow24, 900.0, 0.3, 0.5);
    p.envs[3] = env(0.5, 140.0, 0.0, 80.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env4, ModDest::PitchAll, 1.0, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Env4, ModDest::Filter1Cutoff, 0.5, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Env4, ModDest::DistDrive, 0.4, false);
    p.fx.dist_type = DistType::HardClip;
    p.fx.dist_drive = 0.5;
    p
}

fn preset_eight_macro() -> SynthPreset {
    let mut p = base_preset("8 Macro Performance", "Experimental");
    p.osc[0].bank = 3;
    p.osc[0].unison = 4;
    p.osc[0].detune = 0.1;
    p.osc[0].warp1_mode = WarpMode::BendPlus;
    p.filter1 = lp(SynthFilterType::MgLow24, 280.0, 0.25, 0.3);
    p.fx.ext[X_REV] = 1.0;
    p.fx.ext[X_REV + 4] = 0.0;
    p.fx.ext[X_CHO] = 1.0;
    p.fx.ext[X_CHO + 3] = 0.0;
    p.fx.delay_enabled = true;
    p.fx.delay_mix = 0.01;
    p.mod_slots[0] = ModSlot::new(ModSource::Macro1, ModDest::Filter1Cutoff, 0.9, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Macro2, ModDest::Filter1Res, 0.8, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Macro3, ModDest::OscAWtPos, 1.0, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Macro4, ModDest::OscAWarp1, 0.8, false);
    p.mod_slots[4] = ModSlot::new(ModSource::Macro5, ModDest::DistDrive, 0.6, false);
    p.mod_slots[5] = ModSlot::to(ModSource::Macro6, 1443, 0.8, false);
    p.mod_slots[6] = ModSlot::to(ModSource::Macro7, 286, 0.5, false);
    p.mod_slots[7] = ModSlot::to(ModSource::Macro8, 1459, 0.6, false);
    p
}

fn preset_lfo_stack() -> SynthPreset {
    let mut p = base_preset("LFO Stack Evolver", "Experimental");
    p.osc[0].bank = 7;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.14;
    p.osc[0].warp1_mode = WarpMode::Mirror;
    p.osc[0].warp2_mode = WarpMode::AsymPlus;
    p.filter1 = lp(SynthFilterType::MgLow24, 500.0, 0.35, 0.3);
    p.filter2 = lp(SynthFilterType::SvfNotch, 1500.0, 0.4, 0.1);
    for (i, div) in [(4usize, 0u8), (5, 1), (6, 2), (7, 3)] {
        p.lfos[i].sync_div = div;
        p.lfos[i].shape = (i % 2) as u8;
        p.lfos[i].trig = crate::modulation::LfoTrig::Free;
    }
    p.lfos[8].mode = LfoMode::ChaosRossler;
    p.lfos[8].bpm_sync = false;
    p.lfos[8].rate_hz = 0.7;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo5, ModDest::OscAWtPos, 0.9, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo6, ModDest::Filter1Cutoff, 0.5, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo7, ModDest::OscAWarp1, 0.6, false);
    p.mod_slots[3] = ModSlot::new(ModSource::Lfo8, ModDest::OscAWarp2, 0.5, false);
    p.mod_slots[4] = ModSlot::new(ModSource::Lfo9, ModDest::Filter2Cutoff, 0.5, true);
    p
}

fn preset_random_arp_garage() -> SynthPreset {
    let mut p = preset_garage_organ();
    p.name = "Random Arp Garage";
    p.category = "Arp / Sequence";
    p.mono = false;
    p.arp.enabled = true;
    p.arp.mode = 3;
    p.arp.rate_div = 3;
    p.arp.octaves = 2;
    p.arp.gate = 0.4;
    p.arp.swing = 0.25;
    p.fx.delay_enabled = true;
    p.fx.delay_time_ms = 351.0;
    p.fx.delay_mix = 0.2;
    p
}

fn preset_pump_bass() -> SynthPreset {
    let mut p = base_preset("LFO Pump Bass", "Garage / House");
    p.osc[0].bank = 3;
    p.osc[0].wt_pos = 0.4;
    p.osc[0].unison = 5;
    p.osc[0].detune = 0.2;
    p.sub.level = 0.7;
    p.filter1 = lp(SynthFilterType::MgLow24, 900.0, 0.15, 0.2);
    p.envs[0] = env(5.0, 400.0, 0.9, 200.0);
    p.lfos[0].shape = 3;
    p.lfos[0].sync_div = 4;
    p.lfos[0].trig = crate::modulation::LfoTrig::Free;
    p.mod_slots[0] = ModSlot::to(ModSource::Lfo1, 118, -0.9, false);
    p.mod_slots[1] = ModSlot::to(ModSource::Lfo1, 163, -0.6, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.25, false);
    p.mod_slots[0].curve = -0.5;
    p
}

fn preset_wide_side_reese() -> SynthPreset {
    let mut p = preset_liquid_roller();
    p.name = "Wide Side Reese";
    p.category = "Drum & Bass";
    p.osc[0].unison = 5;
    p.osc[0].detune = 0.22;
    p.fx.ext[X_CHO] = 1.0;
    p.fx.ext[X_CHO + 2] = 0.7;
    p.fx.ext[X_CHO + 3] = 0.9;
    p.fx.split[M_CHORUS as usize] = 4;
    p.fx.ext[X_REV] = 1.0;
    p.fx.ext[X_REV + 4] = 0.25;
    p.fx.split[M_REVERB as usize] = 4;
    p
}

fn preset_velocity_pluck() -> SynthPreset {
    let mut p = preset_house_pluck();
    p.name = "Velocity Curve Pluck";
    p.category = "Garage / House";
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.9, false);
    p.mod_slots[0].aux = ModSource::Velocity;
    p.mod_slots[0].curve = 0.5;
    p.mod_slots[1] = ModSlot::to(ModSource::Velocity, 118, 0.4, false);
    p.mod_slots[1].curve = -0.6;
    p.kick_sc_enabled = false;
    p
}

fn preset_dub_techno_stab() -> SynthPreset {
    let mut p = base_preset("Dub Techno Stab", "Acid / Techno");
    p.mono = false;
    for (i, st) in [0, 3, 7].into_iter().enumerate() {
        p.osc[i].enabled = true;
        p.osc[i].bank = 1;
        p.osc[i].wt_pos = 0.5;
        p.osc[i].unison = 2;
        p.osc[i].detune = 0.1;
        p.osc[i].octave = 1;
        p.osc[i].semitone = st;
        p.osc[i].level = 0.55;
    }
    p.sub.enabled = false;
    p.filter1 = lp(SynthFilterType::SvfBp12, 600.0, 0.35, 0.2);
    p.envs[0] = env(1.0, 220.0, 0.0, 180.0);
    p.envs[1] = env(1.0, 200.0, 0.0, 150.0);
    p.mod_slots[0] = ModSlot::new(ModSource::Env2, ModDest::Filter1Cutoff, 0.5, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo2, ModDest::Filter1Cutoff, 0.3, true);
    p.fx.delay_enabled = true;
    p.fx.delay_time_ms = 351.0;
    p.fx.delay_feedback = 0.65;
    p.fx.delay_mix = 0.45;
    p.fx.ext[X_REV] = 1.0;
    p.fx.ext[X_REV + 1] = 0.75;
    p.fx.ext[X_REV + 4] = 0.35;
    p.fx.mono_below_hz = 150.0;
    p
}

fn preset_jump_up_wobble() -> SynthPreset {
    let mut p = base_preset("Jump-Up Wobble", "Drum & Bass");
    p.osc[0].bank = 2;
    p.osc[0].wt_pos = 0.3;
    p.osc[0].unison = 3;
    p.osc[0].detune = 0.12;
    p.osc[0].warp1_mode = WarpMode::Sync;
    p.osc[0].warp1_amt = 0.25;
    p.filter1 = lp(SynthFilterType::MgLow24, 260.0, 0.45, 0.5);
    p.lfos[0].mode = LfoMode::Custom;
    p.lfos[0].sync_div = 3;
    p.lfos[0].custom = [0.0, 0.5, 1.0, 0.5, 0.0, 0.5, 1.0, 0.5, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.2, 0.6];
    p.lfos[0].rise_ms = 300.0;
    p.mod_slots[0] = ModSlot::new(ModSource::Lfo1, ModDest::Filter1Cutoff, 0.75, false);
    p.mod_slots[1] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWtPos, 0.6, false);
    p.mod_slots[2] = ModSlot::new(ModSource::Lfo1, ModDest::OscAWarp1, 0.4, false);
    p.fx.dist_type = DistType::Diode;
    p.fx.dist_drive = 0.6;
    p.fx.ott_depth = 0.6;
    p.fx.ext[X_PHA] = 1.0;
    p.fx.ext[X_PHA + 4] = 0.3;
    p
}

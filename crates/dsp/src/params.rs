//! The parameter values the engine holds: the one store the audio path reads. Every param of the param table is
//! stored here (`Params`) and nowhere else; the component modules keep only their laws and DSP state (phases,
//! filter memory, the values a block runs on after modulation). It lives only in the engine (the audio worklet's
//! instance); the page holds no copy. `BassSynthEngine::set_param` writes it, `Params::value` reads it.
//!
//! Inputs (param changes, knob and wheel gestures, notes) carry the page time they were made at; `Inputs` turns
//! that into a sample one block later and `BassSynthEngine::render_inputs` applies each at its sample.

use crate::dynamic_eq::DynamicEqParams;
use crate::knob::{self, Knob};
use crate::midi_map::MidiAction;
use crate::param_meta::{meta, ParamMeta};
#[allow(unused_imports)]
use crate::*;
use std::collections::VecDeque;

pub const MOD_WHEEL: u32 = 1800;
pub const AFTERTOUCH: u32 = 1801;

/// The controllers stored as plain values, in storage order.
const CONTROLLERS: [u32; 2] = [MOD_WHEEL, AFTERTOUCH];

/// Every param id of the param table, each stored here.
fn param_step_size(m: &ParamMeta) -> f32 {
    if m.step > 0.0 {
        m.step
    } else {
        1.0
    }
}

pub fn held() -> impl Iterator<Item = u32> {
    crate::param_meta::param_table().into_iter().map(|m| m.id)
}

#[derive(Clone)]
pub struct Params {
    values: [f32; CONTROLLERS.len()],
    pub bpm: f32,
    pub master_gain: f32,
    pub mono_mode: bool,
    pub legato: bool,
    pub porta_always: bool,
    /// Swing division of the global SWING (index into `SWING_DIV_BEATS`), param 3711.
    pub swing_div: u8,
    /// Disable Smoothing: FX modulation follows the matrix sample by sample, gliding only across a note hand-over.
    pub fx_mod_exact: bool,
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
    pub osc_params: [OscParams; 3],
    pub sub_params: SubParams,
    pub noise_params: NoiseParams,
    pub filter1_params: SynthFilterParams,
    pub filter2_params: SynthFilterParams,
    pub filter_extra: [FilterExtra; 2],
    pub filter_series: bool,
    pub mix: mixer::MixParams,
    pub env_params: [EnvParams; NUM_ENVS],
    pub lfo_params: [LfoParams; NUM_LFOS],
    pub macros: [f32; NUM_MACROS],
    pub mod_slots: [ModSlot; NUM_MOD_SLOTS],
    pub fx_params: FxParams,
    pub arp_params: ArpParams,
    pub arp_slot: u8,
    pub clip_params: ClipParams,
    /// Clip slot the clip parameters (1925.., 1940..) edit and `clip` plays.
    pub clip_slot: u8,
    /// TRIGGER MODE: 0 Mono (one clip plays at a time), 1 Poly.
    pub clip_trigger: u8,
    pub clip_rack_params: [ClipParams; seqbank::SLOTS],
    /// MIDI Input Trigger Octave of the clip and the arp: 0 Off, k the octave from MIDI note 12 (k - 1).
    pub clip_trig_oct: u8,
    pub arp_trig_oct: u8,
    /// Settings of the other arp slots, for trigger notes; entry `arp_slot` is unused.
    pub arp_rack: [ArpParams; seqbank::SLOTS],
    pub clip_notes: [i8; CLIP_STEPS],
    pub clip_vels: [f32; CLIP_STEPS],
    pub clip_len: usize,
    pub pattern_playing: bool,
    pub pattern_index: usize,
    /// Sidechain params of the FX modules and the dynamic EQ bands (2600..).
    pub sc: [f32; sidechain::SC_LEN],
    /// Dynamic EQ params (400..752).
    pub eq: DynamicEqParams,
    /// Bands the EQ analyser writes and whether it is paused (421, 422).
    pub eq_analyser_bands: usize,
    pub eq_analyser_paused: bool,
    /// TRANSPOSE, KEY, SCALE, HOLD and the pitch bend.
    pub kb: keyboard::KbSettings,
    /// The selected clip slot's notes and macro lane points.
    pub clip_pattern: clip::ClipPattern,
    /// Master soft clipper params (8000..=8003).
    pub soft_clip: soft_clip::SoftClipParams,
    /// Per-voice calibration grid (8010..=8034) and per-note randomizer (8035..=8038).
    pub voice_control: voice_control::VoiceControlParams,
    pub per_note_rand: voice_control::PerNoteRandParams,
    /// Companion mono acid bass params (8050..=8058).
    pub acid_bass: acid_bass::AcidBassParams,
    /// 12-voice procedural drum machine params (8100..=8179).
    pub drum_playing: bool,
    pub drum_active_pattern: u8,
    pub drum_chain_enabled: bool,
    pub drum_chain_len: u8,
    pub drum_level: f32,
    pub drum_bus: u8,
    pub drum_kit: u8,
    pub drum_voices: [drum_machine::DrumVoiceParams; drum_machine::NUM_DRUM_VOICES],
}

impl Default for Params {
    fn default() -> Self {
        Self::new()
    }
}

impl Params {
    /// Every held param at its default.
    pub fn new() -> Self {
        Params {
            // The table takes its defaults from a fresh engine, so the controllers rest at 0 here.
            values: [0.0; CONTROLLERS.len()],
            bpm: 128.0,
            master_gain: DEFAULT_MASTER_GAIN,
            mono_mode: true,
            legato: false,
            porta_always: true,
            swing_div: modulation::DEFAULT_SWING_DIV,
            fx_mod_exact: false,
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
            osc_params: osc_opts::default_osc_params(),
            sub_params: SubParams::default(),
            noise_params: NoiseParams::default(),
            filter1_params: SynthFilterParams::default(),
            filter2_params: SynthFilterParams::default(),
            filter_extra: [FilterExtra::default(); 2],
            filter_series: true,
            mix: mixer::MixParams::default(),
            env_params: [EnvParams::default(); NUM_ENVS],
            lfo_params: [LfoParams::default(); NUM_LFOS],
            macros: [0.0; NUM_MACROS],
            mod_slots: [ModSlot::default(); NUM_MOD_SLOTS],
            fx_params: FxParams::default(),
            arp_params: ArpParams::default(),
            arp_slot: 0,
            clip_params: ClipParams::default(),
            clip_slot: 0,
            clip_trigger: 0,
            clip_rack_params: [ClipParams::default(); seqbank::SLOTS],
            clip_trig_oct: 1,
            arp_trig_oct: 1,
            arp_rack: [ArpParams::default(); seqbank::SLOTS],
            clip_notes: core::array::from_fn(|i| PATTERNS[0][i & 15].0),
            clip_vels: core::array::from_fn(|i| PATTERNS[0][i & 15].1),
            clip_len: 16,
            pattern_playing: false,
            pattern_index: 0,
            sc: sidechain::sc_defaults(),
            eq: DynamicEqParams::default(),
            eq_analyser_bands: 6,
            eq_analyser_paused: false,
            kb: keyboard::KbSettings::default(),
            clip_pattern: {
                let mut c = clip::ClipPattern::default();
                c.set_from_steps(&PATTERNS[0]);
                c
            },
            soft_clip: soft_clip::SoftClipParams::default(),
            voice_control: voice_control::VoiceControlParams::default(),
            per_note_rand: voice_control::PerNoteRandParams::default(),
            acid_bass: acid_bass::AcidBassParams::default(),
            drum_playing: false,
            drum_active_pattern: 0,
            drum_chain_enabled: false,
            drum_chain_len: 1,
            drum_level: 0.8,
            drum_bus: 0,
            drum_kit: 0,
            drum_voices: {
                let mut dm = drum_machine::DrumMachine::new(48_000.0);
                dm.load_kit(0);
                dm.voices_params
            },
        }
    }

    fn slot(id: u32) -> Option<usize> {
        CONTROLLERS.iter().position(|&h| h == id)
    }

    /// Whether param `id` is stored here: every id of the param table.
    pub fn holds(id: u32) -> bool {
        meta(id).is_some()
    }

    /// The stored value of param `id`; None for an id the param table does not have.
    pub fn get(&self, id: u32) -> Option<f32> {
        Self::holds(id).then(|| self.value(id))
    }

    /// Stores controller `id` (mod wheel, aftertouch) at `v`, clamped to its range; false (nothing stored) for
    /// another id or a value that is not finite. Every other param is stored by `BassSynthEngine::set_param`.
    pub fn set(&mut self, id: u32, v: f32) -> bool {
        let (Some(s), Some(m)) = (Self::slot(id), meta(id)) else {
            return false;
        };
        if !v.is_finite() {
            return false;
        }
        self.values[s] = v.clamp(m.min, m.max);
        true
    }

    /// The value of param `id`; 0 for an id the param table does not have.
    pub fn value(&self, id: u32) -> f32 {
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
            MOD_WHEEL => self.mod_wheel(),
            AFTERTOUCH => self.aftertouch(),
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
            2600..=2823 => sidechain::sc_value(&self.sc, id),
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
            1940..=1999 | 7000..=7963 => {
                seqbank::clip_note_index(id).map_or(0.0, |k| self.clip_pattern.notes[k].pack())
            }
            5400..=5463 => self.clip_pattern.lanes[(id - 5400) as usize].pack(),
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
                if self.eq.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            401 => self.eq.dry_wet,
            402 => self.eq.shift_st,
            403 => self.eq.input_gain_db,
            404 => self.eq.output_gain_db,
            405 => self.eq.soft_saturation,
            406 => self.eq.analog,
            407 => self.eq.smoothness_pct,
            408 => self.eq.nonlinear_gain,
            409 => {
                if self.eq.ms_mode {
                    1.0
                } else {
                    0.0
                }
            }
            410 => {
                if self.eq.agc_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            411 => {
                if self.eq.safety_limiter {
                    1.0
                } else {
                    0.0
                }
            }
            412 => {
                if self.eq.hp_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            413 => self.eq.hp_freq_hz,
            414 => self.eq.hp_slope_db as f32,
            415 => {
                if self.eq.lp_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            416 => self.eq.lp_freq_hz,
            417 => self.eq.lp_slope_db as f32,
            418 => {
                if self.eq.auto_listen_active {
                    1.0
                } else {
                    0.0
                }
            }
            419 => self.eq.auto_listen_freq_hz,
            420 => self.eq.auto_listen_q,
            421 => self.eq_analyser_bands as f32,
            422 => {
                if self.eq_analyser_paused {
                    1.0
                } else {
                    0.0
                }
            }
            500..=709 => {
                let b = &self.eq.bands[((id - 500) / 30) as usize];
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
                if self.eq.bands[(id - 710) as usize].harmonics.dynamics_by_fundamental {
                    1.0
                } else {
                    0.0
                }
            }
            720..=751 => {
                let mp = &self.eq.mods[((id - 720) / 8) as usize];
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
            8000 => self.soft_clip.drive_db,
            8001 => self.soft_clip.thresh_db,
            8002 => self.soft_clip.post_db,
            8003 => self.soft_clip.mix,
            8010 => {
                if self.voice_control.enabled {
                    1.0
                } else {
                    0.0
                }
            }
            8011..=8018 => self.voice_control.detune_ct[(id - 8011) as usize],
            8019..=8026 => self.voice_control.pan[(id - 8019) as usize],
            8027..=8034 => self.voice_control.voice_mod[(id - 8027) as usize],
            8035 => self.per_note_rand.rand_cut,
            8036 => self.per_note_rand.rand_tun_ct,
            8037 => self.per_note_rand.rand_pan,
            8038 => self.per_note_rand.rand_vol_db,
            8050 => self.acid_bass.wave as u8 as f32,
            8051 => self.acid_bass.cutoff,
            8052 => self.acid_bass.reso,
            8053 => self.acid_bass.env_mod,
            8054 => self.acid_bass.decay,
            8055 => self.acid_bass.accent,
            8056 => self.acid_bass.glide,
            8057 => self.acid_bass.level,
            8058 => self.acid_bass.bus as f32,
            8100 => {
                if self.drum_playing {
                    1.0
                } else {
                    0.0
                }
            }
            8101 => self.drum_active_pattern as f32,
            8102 => {
                if self.drum_chain_enabled {
                    1.0
                } else {
                    0.0
                }
            }
            8103 => self.drum_chain_len as f32,
            8104 => self.drum_level,
            8105 => self.drum_bus as f32,
            8106 => self.drum_kit as f32,
            8108..=8179 => {
                let off = (id - 8108) as usize;
                let v = off / 6;
                let k = off % 6;
                let vp = self.drum_voices[v];
                match k {
                    0 => vp.trans,
                    1 => vp.pitch,
                    2 => vp.bend,
                    3 => vp.decay,
                    4 => vp.level,
                    5 => {
                        if vp.mute {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    _ => 0.0,
                }
            }
            _ => 0.0,
        }
    }

    pub fn mod_wheel(&self) -> f32 {
        self.values[0]
    }

    pub fn aftertouch(&self) -> f32 {
        self.values[1]
    }
}

/// An input applied at a sample: a param change or a note (the actions a MIDI message plays).
pub type Input = MidiAction;

/// Samples between an input's time and the sample it is applied at: one block, so that the jitter of message
/// delivery becomes a constant latency.
pub const SCHEDULE_DELAY: u64 = 128;

/// The sample an input at page time `event_ms` (ms on the page's performance clock) is applied at, given an
/// output timestamp pair from the page (`ts_context_s` audio-context seconds at `ts_perf_ms`). None when a time is
/// not finite.
pub fn event_frame(event_ms: f64, ts_context_s: f64, ts_perf_ms: f64, sample_rate: f32) -> Option<u64> {
    let t = ts_context_s + (event_ms - ts_perf_ms) / 1000.0;
    if !t.is_finite() || !sample_rate.is_finite() {
        return None;
    }
    Some((t * sample_rate as f64).round().max(0.0) as u64 + SCHEDULE_DELAY)
}

/// Inputs waiting for their sample, in arrival order. An input timed before one already queued is moved up to it,
/// so inputs apply in the order they were made; one timed before the block being rendered applies at its sample 0.
#[derive(Clone, Debug, Default)]
pub struct InputQueue {
    items: VecDeque<(u64, Input)>,
}

impl InputQueue {
    pub fn with_capacity(n: usize) -> Self {
        InputQueue {
            items: VecDeque::with_capacity(n),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Sample of the last queued input, 0 when empty: `push` moves earlier inputs up to it.
    pub fn last_at(&self) -> u64 {
        self.items.back().map_or(0, |&(at, _)| at)
    }

    /// Queues `input` for sample `at`.
    pub fn push(&mut self, at: u64, input: Input) {
        let at = self.items.back().map_or(at, |&(last, _)| at.max(last));
        self.items.push_back((at, input));
    }

    /// The next input due in the block of `n` samples from sample `start`, with its offset in the block (0 for one
    /// that is late); None when the next one is due after the block.
    pub fn pop_due(&mut self, start: u64, n: usize) -> Option<(usize, Input)> {
        let &(at, _) = self.items.front()?;
        if at >= start + n as u64 {
            return None;
        }
        let (_, input) = self.items.pop_front()?;
        Some((at.saturating_sub(start) as usize, input))
    }

    /// The value the last queued input gives param `id`, if one does.
    pub fn pending(&self, id: u32) -> Option<f32> {
        self.items.iter().rev().find_map(|(_, i)| match *i {
            MidiAction::Param { id: p, value } if p == id => Some(value),
            _ => None,
        })
    }

    /// Every queued input, in order, whatever its time (when no block will render them, e.g. the audio is off).
    pub fn pop_any(&mut self) -> Option<Input> {
        self.items.pop_front().map(|(_, i)| i)
    }
}

/// Inputs waiting for their sample, the sample clock of the block about to render, the page's output timestamp,
/// and the knob drags in progress (each runs the knob law on the value it started from).
#[derive(Clone, Debug)]
pub struct Inputs {
    pub queue: InputQueue,
    pub clock: u64,
    time_ref: Option<(f64, f64)>,
    drags: Vec<(u32, Knob)>,
    /// Samples rendered since the last report to the page.
    since_report: u64,
    hold: Option<Hold>,
}

/// A held step button: `delta` again at sample `next`, every `HOLD_RATE_MS`, until sample `until`.
#[derive(Clone, Copy, Debug)]
struct Hold {
    id: u32,
    delta: f32,
    next: u64,
    until: u64,
}

/// A held step button repeats after this long ...
pub const HOLD_DELAY_MS: f64 = 400.0;
/// ... this often.
pub const HOLD_RATE_MS: f64 = 80.0;

/// Inputs the queue holds without growing.
const INPUT_QUEUE: usize = 1024;

impl Default for Inputs {
    fn default() -> Self {
        Inputs {
            queue: InputQueue::with_capacity(INPUT_QUEUE),
            clock: 0,
            time_ref: None,
            drags: Vec::with_capacity(4),
            since_report: 0,
            hold: None,
        }
    }
}

/// Reports to the page per second (telemetry and the param report).
pub const REPORT_HZ: f32 = 30.0;

/// Size of an LFO's synced-rate menu.
const RATE_MENU_MAX: usize = 64;

impl BassSynthEngine {
    /// The block about to render starts at sample `frame` (the worklet's `currentFrame`).
    pub fn set_clock(&mut self, frame: f64) {
        if frame.is_finite() && frame >= 0.0 {
            self.inputs.clock = frame as u64;
        }
    }

    /// The page's output timestamp: audio-context time `context_s` was output at performance time `perf_ms`.
    pub fn set_time_ref(&mut self, context_s: f64, perf_ms: f64) {
        self.inputs.time_ref = (context_s.is_finite() && perf_ms.is_finite()).then_some((context_s, perf_ms));
    }

    /// The sample an input made at page time `event_ms` applies at: from the time ref, else the start of the next
    /// block.
    pub fn input_frame(&self, event_ms: f64) -> u64 {
        self.inputs
            .time_ref
            .and_then(|(ctx, perf)| event_frame(event_ms, ctx, perf, self.sample_rate))
            .unwrap_or(self.inputs.clock)
    }

    /// Queues `input` for sample `at`.
    pub fn queue_input(&mut self, at: u64, input: Input) {
        self.inputs.queue.push(at, input);
    }

    /// Queues `input`, made at page time `event_ms`, for its sample.
    pub fn input_at(&mut self, event_ms: f64, input: Input) {
        let at = self.input_frame(event_ms);
        self.queue_input(at, input);
    }

    /// A key of the page's keyboard at page time `event_ms`: `on` plays `note` at `vel` (`keyboard::key_velocity`),
    /// else releases it (release velocity `vel`, or none when negative).
    pub fn key_input(&mut self, note: u8, on: bool, vel: f32, event_ms: f64) {
        let note = note & 0x7F;
        let input = if on {
            MidiAction::NoteOn {
                note,
                velocity: keyboard::key_velocity(vel),
            }
        } else {
            MidiAction::NoteOff {
                note,
                velocity: (vel >= 0.0).then_some(vel),
            }
        };
        self.input_at(event_ms, input);
    }

    /// Plays one input and writes the telemetry a param change moves.
    pub fn apply_input_reporting(&mut self, input: Input, telemetry: &mut [f32]) {
        self.apply_input(input);
        if let MidiAction::Param { id, .. } = input {
            self.write_param_telemetry(id, telemetry);
        }
    }

    /// Sets param `id` now and writes the telemetry it moves.
    pub fn set_param_reporting(&mut self, id: u32, v: f32, telemetry: &mut [f32]) {
        self.set_param(id, v);
        self.write_param_telemetry(id, telemetry);
    }

    /// Renders `n` samples from the clock: `render` renders a range of the block, and each queued input applies at
    /// its sample between two ranges. The clock moves on by `n`.
    pub fn render_inputs(
        &mut self,
        n: usize,
        telemetry: &mut [f32],
        mut render: impl FnMut(&mut Self, core::ops::Range<usize>),
    ) {
        let start = self.inputs.clock;
        let mut pos = 0;
        self.hold_due(start + n as u64);
        while let Some((off, input)) = self.inputs.queue.pop_due(start, n) {
            if off > pos {
                render(self, pos..off);
                pos = off;
            }
            self.apply_input_reporting(input, telemetry);
        }
        if pos < n {
            render(self, pos..n);
        }
        self.inputs.clock = start + n as u64;
    }

    /// Counts `frames` rendered samples; true when the next report to the page is due (`REPORT_HZ`, on the audio
    /// clock).
    pub fn report_due(&mut self, frames: usize) -> bool {
        self.inputs.since_report += frames as u64;
        let every = (self.sample_rate / REPORT_HZ).round().max(1.0) as u64;
        if self.inputs.since_report < every {
            return false;
        }
        self.inputs.since_report %= every;
        true
    }

    /// Applies every queued input now, in order (while the audio is off no block renders them).
    pub fn flush_inputs(&mut self, telemetry: &mut [f32]) {
        while let Some(input) = self.inputs.queue.pop_any() {
            self.apply_input_reporting(input, telemetry);
        }
    }

    fn rate_menu(&self, lfo: usize) -> Option<([(u8, u8); RATE_MENU_MAX], usize, usize)> {
        let p = self.params.lfo_params.get(lfo)?;
        let mut menu = [(0u8, 0u8); RATE_MENU_MAX];
        let (n, cur) = crate::lfo_edit::rate_menu(p, &mut menu);
        Some((menu, n, cur))
    }

    /// The knob law of knob `target` (`knob::target_*`) and the value stored for it, in the knob's units (a param's
    /// value, or a 0..1 position).
    fn knob_now(&self, target: u32) -> Option<(Option<&'static ParamMeta>, f32)> {
        match knob::Target::of(target)? {
            knob::Target::Param(id) => meta(id).map(|m| (Some(m), self.get_param(id))),
            knob::Target::Env(e, f) => {
                let p = &self.params.env_params[e];
                let v = self.get_param(envelope::knob_param(e, p, f));
                Some((None, envelope::knob_pos(e, p, f, v)))
            }
            knob::Target::LfoRate(l) => {
                let (_, n, cur) = self.rate_menu(l)?;
                Some((None, if n > 1 { cur as f32 / (n - 1) as f32 } else { 0.0 }))
            }
        }
    }

    /// The value stored for knob `target`, in the knob's units (for the env and LFO RATE knobs a 0..1 position);
    /// 0 for an unknown target.
    pub fn knob_value(&self, target: u32) -> f32 {
        self.knob_now(target).map_or(0.0, |(_, v)| v)
    }

    /// Queues the value `v` (in the knob's units) of knob `target` for sample `at`.
    fn knob_write(&mut self, target: u32, v: f32, at: u64) {
        let set = |e: &mut Self, id: u32, value: f32| e.queue_input(at, MidiAction::Param { id, value });
        match knob::Target::of(target) {
            Some(knob::Target::Param(id)) => set(self, id, v),
            Some(knob::Target::Env(e, f)) => {
                let p = self.params.env_params[e];
                set(self, envelope::knob_param(e, &p, f), envelope::knob_value(e, &p, f, v));
            }
            Some(knob::Target::LfoRate(l)) => {
                let Some((menu, n, _)) = self.rate_menu(l) else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let i = knob::round_half_up(v.clamp(0.0, 1.0) as f64 * (n - 1) as f64) as usize;
                let (div, td) = menu[i.min(n - 1)];
                set(self, modulation::lfo_param_id(l, knob::LFO_SYNC_DIV), div as f32);
                set(self, knob::lfo_trip_dot_param(l), td as f32);
            }
            None => {}
        }
    }

    /// A knob gesture (`knob::GESTURE_*`) on knob `target`, run on the stored value: PRESS (`x`, `y` px) starts a
    /// drag, DRAG moves it (`flags` as `knob::FLAG_*`), RELEASE ends it, WHEEL turns by `y` (deltaY), KEY steps by
    /// `x` (+1 / -1). The value it gives applies at the sample of page time `event_ms`. True when it queued a value.
    #[allow(clippy::too_many_arguments)]
    pub fn knob_gesture(&mut self, target: u32, gesture: u32, flags: u32, x: f64, y: f64, event_ms: f64) -> bool {
        let at = self.inputs.drags.iter().position(|(t, _)| *t == target);
        let value = match gesture {
            knob::GESTURE_PRESS => {
                let Some((m, cur)) = self.knob_now(target) else {
                    return false;
                };
                let mut k = Knob::new(m, knob::shortest(cur), f64::NAN);
                k.begin(x, y);
                match at {
                    Some(i) => self.inputs.drags[i].1 = k,
                    None => self.inputs.drags.push((target, k)),
                }
                return false;
            }
            knob::GESTURE_DRAG => {
                let Some(i) = at else { return false };
                let k = &mut self.inputs.drags[i].1;
                if k.drag(flags, x, y) == knob::Move::None {
                    return false;
                }
                k.value()
            }
            knob::GESTURE_RELEASE => {
                if let Some(i) = at {
                    self.inputs.drags.swap_remove(i);
                }
                return false;
            }
            knob::GESTURE_WHEEL | knob::GESTURE_KEY => {
                let Some((m, cur)) = self.knob_now(target) else {
                    return false;
                };
                let mut k = Knob::new(m, knob::shortest(cur), f64::NAN);
                if gesture == knob::GESTURE_WHEEL {
                    k.wheel(flags, y);
                } else if x != 0.0 {
                    k.step(flags, x);
                } else {
                    return false;
                }
                k.value()
            }
            _ => return false,
        };
        let at = self.input_frame(event_ms);
        self.knob_write(target, value as f32, at);
        true
    }

    /// Param `id` as the page will next see it: its queued value, else its value now.
    fn param_now(&self, id: u32) -> Option<(&'static ParamMeta, f32)> {
        let m = meta(id)?;
        Some((
            m,
            self.inputs.queue.pending(id).unwrap_or_else(|| self.params.value(id)),
        ))
    }

    fn param_queue(&mut self, id: u32, value: f32, event_ms: f64) -> bool {
        let at = self.input_frame(event_ms);
        self.queue_input(at, MidiAction::Param { id, value });
        true
    }

    /// An on/off button of param `id` at page time `event_ms`: an upper-half value goes to its minimum, else to its maximum.
    pub fn param_toggle(&mut self, id: u32, event_ms: f64) -> bool {
        let Some((m, cur)) = self.param_now(id) else {
            return false;
        };
        let v = if cur > (m.min + m.max) * 0.5 { m.min } else { m.max };
        self.param_queue(id, v, event_ms)
    }

    /// A stepper of param `id` at page time `event_ms`: one step (its meta step, else 1) in the sign of `dir`,
    /// on its step grid, inside its range.
    pub fn param_step(&mut self, id: u32, dir: f32, event_ms: f64) -> bool {
        let Some((m, cur)) = self.param_now(id) else {
            return false;
        };
        if !(dir.is_finite() && dir != 0.0) {
            return false;
        }
        let step = param_step_size(m);
        let k = ((cur - m.min) / step).round() + dir.signum();
        let v = (m.min + k * step).clamp(m.min, m.max);
        if v == cur {
            return false;
        }
        self.param_queue(id, v, event_ms)
    }

    fn hold_samples(&self, ms: f64) -> u64 {
        (ms * 0.001 * self.sample_rate as f64).round().max(1.0) as u64
    }

    fn hold_step(&mut self, id: u32, delta: f32, at: u64) -> bool {
        let Some((m, cur)) = self.param_now(id) else {
            return false;
        };
        let step = param_step_size(m);
        let v = (m.min + ((cur + delta - m.min) / step).round() * step).clamp(m.min, m.max);
        if v != cur {
            self.queue_input(at, MidiAction::Param { id, value: v });
        }
        true
    }

    /// A step button of param `id` pressed at page time `event_ms`: `delta` now, then again after `HOLD_DELAY_MS`
    /// every `HOLD_RATE_MS` until `param_hold_end`, each at its sample.
    pub fn param_hold(&mut self, id: u32, delta: f32, event_ms: f64) -> bool {
        if !delta.is_finite() || delta == 0.0 {
            return false;
        }
        let at = self.input_frame(event_ms);
        if !self.hold_step(id, delta, at) {
            return false;
        }
        self.inputs.hold = Some(Hold {
            id,
            delta,
            next: at + self.hold_samples(HOLD_DELAY_MS),
            until: u64::MAX,
        });
        true
    }

    /// The held step button let go at page time `event_ms`: no repeat after that sample.
    pub fn param_hold_end(&mut self, event_ms: f64) {
        let at = self.input_frame(event_ms);
        if let Some(h) = &mut self.inputs.hold {
            h.until = at;
        }
    }

    /// Queues the repeats of a held step button due before sample `end`.
    fn hold_due(&mut self, end: u64) {
        while let Some(h) = self.inputs.hold {
            if h.next >= h.until {
                self.inputs.hold = None;
                return;
            }
            if h.next >= end {
                return;
            }
            // A later input already in the queue would move this repeat up to its sample. If that is past
            // the release, the repeat must not be left to apply after the button was let go.
            if self.inputs.queue.last_at() < h.until {
                self.hold_step(h.id, h.delta, h.next);
            }
            let rate = self.hold_samples(HOLD_RATE_MS);
            if let Some(h) = &mut self.inputs.hold {
                h.next += rate;
            }
        }
    }

    /// Entry `index` of the menu or segmented button of param `id` at page time `event_ms`: the `index`th step
    /// from its minimum; false when past its maximum.
    pub fn param_pick(&mut self, id: u32, index: u32, event_ms: f64) -> bool {
        let Some(m) = meta(id) else {
            return false;
        };
        let v = m.min + index as f32 * param_step_size(m);
        if v > m.max + 1e-4 {
            return false;
        }
        self.param_queue(id, v.min(m.max), event_ms)
    }

    /// A pointer on keyboard wheel `wheel` (`knob::WHEEL_*`) at page time `event_ms`: at `y` px on its track (top
    /// `top`, `height` px tall); `release` lets go, which springs the pitch wheel back to the middle. Queues the
    /// wheel's param at the event's sample.
    pub fn wheel_input(&mut self, wheel: u32, release: bool, y: f32, top: f32, height: f32, event_ms: f64) {
        if let Some((id, value)) = knob::wheel_gesture(wheel, release, y, top, height) {
            self.input_at(event_ms, MidiAction::Param { id, value });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: u32, value: f32) -> Input {
        Input::Param { id, value }
    }

    #[test]
    fn inputs_come_due_at_their_offset_in_the_block() {
        let mut q = InputQueue::with_capacity(8);
        q.push(1000 + 37, set(1, 0.5));
        q.push(1000 + 90, set(2, 0.5));
        q.push(1000 + 200, set(3, 0.5));
        assert_eq!(q.pop_due(1000, 128), Some((37, set(1, 0.5))));
        assert_eq!(q.pop_due(1000, 128), Some((90, set(2, 0.5))));
        assert_eq!(q.pop_due(1000, 128), None, "due in a later block");
        assert_eq!(q.pop_due(1128, 128), Some((72, set(3, 0.5))));
        assert!(q.is_empty());
    }

    #[test]
    fn late_and_out_of_order_inputs_clamp() {
        let mut q = InputQueue::with_capacity(8);
        q.push(10, set(1, 0.1));
        assert_eq!(
            q.pop_due(1000, 128),
            Some((0, set(1, 0.1))),
            "late: sample 0 of the current block"
        );
        q.push(1100, set(2, 0.2));
        q.push(1050, set(2, 0.3));
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop_due(1000, 128), Some((100, set(2, 0.2))));
        assert_eq!(
            q.pop_due(1000, 128),
            Some((100, set(2, 0.3))),
            "after the input made before it"
        );
        q.push(5, set(4, 0.4));
        assert_eq!(q.pop_any(), Some(set(4, 0.4)));
        assert_eq!(q.pop_any(), None);
    }

    #[test]
    fn page_times_become_samples_one_block_later() {
        assert_eq!(
            event_frame(1000.0, 2.0, 1000.0, 48_000.0),
            Some(96_000 + SCHEDULE_DELAY)
        );
        assert_eq!(
            event_frame(1010.0, 2.0, 1000.0, 48_000.0),
            Some(96_480 + SCHEDULE_DELAY)
        );
        assert_eq!(
            event_frame(0.0, 0.0, 1000.0, 48_000.0),
            Some(SCHEDULE_DELAY),
            "before the context: its start"
        );
        assert_eq!(event_frame(f64::NAN, 2.0, 1000.0, 48_000.0), None);
    }

    #[test]
    fn the_store_starts_at_the_defaults_and_clamps() {
        let mut p = Params::new();
        for id in CONTROLLERS {
            assert_eq!(p.get(id), Some(meta(id).unwrap().default), "param {id}");
        }
        assert!(p.set(MOD_WHEEL, 0.25));
        assert_eq!(p.mod_wheel(), 0.25);
        assert!(p.set(MOD_WHEEL, 7.0));
        assert_eq!(p.get(MOD_WHEEL), Some(1.0));
        assert!(p.set(AFTERTOUCH, -1.0));
        assert_eq!(p.aftertouch(), 0.0);
        assert!(!p.set(MOD_WHEEL, f32::NAN));
        assert_eq!(p.mod_wheel(), 1.0);
    }

    #[test]
    fn ids_outside_the_param_table_are_refused() {
        let mut p = Params::new();
        assert!(Params::holds(0) && Params::holds(MOD_WHEEL));
        assert!(!Params::holds(999_999));
        assert_eq!(p.get(999_999), None);
        assert!(
            !p.set(0, 0.5),
            "a param that is not a controller is stored by set_param"
        );
        assert!(!p.set(999_999, 0.5));
        assert_eq!(p.get(0), Some(Params::new().value(0)));
    }

    #[test]
    fn every_param_of_the_table_is_held() {
        let p = Params::new();
        let mut n = 0;
        for id in held() {
            assert!(Params::holds(id), "param {id}");
            assert!(p.get(id).is_some_and(f32::is_finite), "param {id}");
            n += 1;
        }
        assert_eq!(n, crate::param_meta::param_table().len());
    }

    use crate::param_meta::Kind;

    /// `input` given to a fresh engine, flushed; the value of `id` before and after.
    fn after_input(id: u32, input: impl Fn(&mut BassSynthEngine) -> bool) -> Option<(f32, f32)> {
        let mut e = BassSynthEngine::new(48_000.0);
        let before = e.params.value(id);
        if !input(&mut e) {
            return None;
        }
        e.flush_inputs(&mut []);
        Some((before, e.params.value(id)))
    }

    #[test]
    fn a_toggle_flips_an_on_off_param_and_twice_flips_it_back() {
        let mut n = 0;
        for m in crate::param_meta::param_table().iter().filter(|m| m.kind == Kind::Bool) {
            let (before, after) = after_input(m.id, |e| e.param_toggle(m.id, 0.0)).unwrap();
            let want = if before > 0.5 { m.min } else { m.max };
            let mut r = BassSynthEngine::new(48_000.0);
            r.set_param(m.id, want);
            assert_eq!(after, r.params.value(m.id), "param {}", m.id);
            let (b2, a2) = after_input(m.id, |e| e.param_toggle(m.id, 0.0) && e.param_toggle(m.id, 0.0)).unwrap();
            assert_eq!(a2, b2, "param {}", m.id);
            n += 1;
        }
        assert!(n > 10);
        assert!(after_input(99_999, |e| e.param_toggle(99_999, 0.0)).is_none());
    }

    #[test]
    fn a_step_moves_one_step_and_stops_at_the_range() {
        let mut n = 0;
        for m in crate::param_meta::param_table()
            .iter()
            .filter(|m| m.kind == Kind::Int || m.kind == Kind::Enum)
        {
            let Some((before, after)) = after_input(m.id, |e| e.param_step(m.id, 1.0, 0.0)) else {
                continue;
            };
            let mut r = BassSynthEngine::new(48_000.0);
            r.set_param(m.id, (before + param_step_size(m)).min(m.max));
            assert_eq!(after, r.params.value(m.id), "param {}", m.id);
            n += 1;
        }
        assert!(n > 10);
        let m = crate::param_meta::param_table()
            .into_iter()
            .find(|m| m.kind == Kind::Enum && m.max - m.min >= 2.0)
            .unwrap();
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(m.id, m.max);
        assert!(!e.param_step(m.id, 1.0, 0.0));
        assert!(e.param_step(m.id, -3.0, 0.0));
        assert!(e.param_step(m.id, -1.0, 0.0));
        e.flush_inputs(&mut []);
        assert_eq!(e.params.value(m.id), m.max - 2.0 * param_step_size(&m));
        assert!(!e.param_step(m.id, 0.0, 0.0));
        assert!(!e.param_step(99_999, 1.0, 0.0));
    }

    #[test]
    fn a_pick_gives_the_entry_of_its_index() {
        let m = crate::param_meta::param_table()
            .into_iter()
            .find(|m| m.kind == Kind::Enum && m.max - m.min >= 2.0)
            .unwrap();
        let count = ((m.max - m.min) / param_step_size(&m)).round() as u32 + 1;
        for i in 0..count {
            let (_, after) = after_input(m.id, |e| e.param_pick(m.id, i, 0.0)).unwrap();
            assert_eq!(
                after,
                m.min + i as f32 * param_step_size(&m),
                "param {} entry {i}",
                m.id
            );
        }
        assert!(after_input(m.id, |e| e.param_pick(m.id, count, 0.0)).is_none());
        assert!(after_input(99_999, |e| e.param_pick(99_999, 0, 0.0)).is_none());
    }

    #[test]
    fn toggles_steps_and_picks_land_at_their_sample() {
        let m = crate::param_meta::param_table()
            .into_iter()
            .find(|m| m.kind == Kind::Enum && m.max - m.min >= 2.0)
            .unwrap();
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_clock(4096.0);
        e.set_time_ref(4096.0 / 48_000.0, 1000.0);
        assert!(e.param_pick(m.id, 2, 1000.0 + 37_000.0 / 48_000.0));
        let at = e.inputs.queue.items.front().unwrap().0;
        assert_eq!(at, e.input_frame(1000.0 + 37_000.0 / 48_000.0));
        assert_eq!(e.inputs.queue.pending(m.id), Some(m.min + 2.0 * param_step_size(&m)));
    }

    /// A value of param `id` other than `before`, inside its range.
    fn other_value(m: &ParamMeta, before: f32) -> f32 {
        match m.kind {
            Kind::Bool => {
                if before >= 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
            Kind::Int | Kind::Enum => {
                let v = (m.min + 1.0).min(m.max);
                if v == before {
                    m.min
                } else {
                    v
                }
            }
            Kind::Float => {
                let v = m.min + 0.3 * (m.max - m.min);
                if (v - before).abs() < 1e-6 {
                    m.min + 0.7 * (m.max - m.min)
                } else {
                    v
                }
            }
        }
    }

    /// Each param of `ids` changed through the input queue at sample 37 of a block: the block renders up to 37 with
    /// the stored value as it was and from 37 with the new one, read back from `params.rs`.
    fn lands_at_its_offset(group: &str, ids: &[u32]) {
        for &id in ids {
            let m = meta(id).unwrap_or_else(|| panic!("{group}: param {id} is in the param table"));
            assert!(Params::holds(id), "{group}: param {id}");
            let mut e = BassSynthEngine::new(48_000.0);
            let before = e.params.get(id).unwrap();
            let want = other_value(m, before);
            let mut r = BassSynthEngine::new(48_000.0);
            r.set_param(id, want);
            let after = r.params.get(id).unwrap();
            assert_ne!(after, before, "{group}: param {id} takes {want}");
            e.set_clock(4096.0);
            e.queue_input(4096 + 37, Input::Param { id, value: want });
            let (mut l, mut rr) = (vec![0.0; 128], vec![0.0; 128]);
            let mut telemetry = vec![0.0; TELEMETRY_LEN];
            let mut seen = Vec::new();
            e.render_inputs(128, &mut telemetry, |e, range| {
                seen.push((range.clone(), e.params.get(id).unwrap()));
                e.process_block(&mut l[range.clone()], &mut rr[range]);
            });
            assert_eq!(seen, vec![(0..37, before), (37..128, after)], "{group}: param {id}");
            assert_eq!(e.get_param(id), after, "{group}: param {id}");
            assert_eq!(e.inputs.clock, 4096 + 128);
        }
    }

    #[test]
    fn the_page_gets_a_report_thirty_times_a_second_of_audio() {
        let mut e = BassSynthEngine::new(48_000.0);
        let due = (0..375).filter(|_| e.report_due(128)).count();
        assert_eq!(due, 30, "375 blocks of 128 are one second at 48 kHz");
        let mut e = BassSynthEngine::new(48_000.0);
        assert!(!e.report_due(1599));
        assert!(e.report_due(1));
        assert!(e.report_due(4000), "a long block reports at once");
    }

    fn hold_run(e: &mut BassSynthEngine, ms: f64) {
        let n = (ms * 48.0) as usize;
        let mut t = vec![0.0; crate::TELEMETRY_LEN];
        let (mut l, mut r) = ([0.0_f32; 128], [0.0_f32; 128]);
        let mut done = 0;
        while done < n {
            let k = (n - done).min(128);
            e.render_inputs(k, &mut t, |e, range| {
                e.process_block(&mut l[range.clone()], &mut r[range])
            });
            done += k;
        }
    }

    #[test]
    fn a_held_step_repeats_only_after_the_delay() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1, 120.0);
        assert!(e.param_hold(1, 0.5, 0.0));
        hold_run(&mut e, 1.0);
        assert_eq!(e.get_param(1), 120.5, "the press steps at once");
        hold_run(&mut e, HOLD_DELAY_MS - 2.0);
        assert_eq!(e.get_param(1), 120.5, "no repeat before the delay");
        hold_run(&mut e, 2.0);
        assert_eq!(e.get_param(1), 121.0, "the first repeat at the delay");
    }

    #[test]
    fn held_steps_repeat_at_the_rate() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1, 100.0);
        e.param_hold(1, 5.0, 0.0);
        hold_run(&mut e, HOLD_DELAY_MS + 1.0);
        assert_eq!(e.get_param(1), 110.0);
        for k in 1..=5 {
            hold_run(&mut e, HOLD_RATE_MS);
            assert_eq!(e.get_param(1), 110.0 + 5.0 * k as f32, "repeat {k}");
        }
    }

    #[test]
    fn letting_go_stops_the_repeats() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1, 100.0);
        e.param_hold(1, -0.5, 0.0);
        hold_run(&mut e, HOLD_DELAY_MS + HOLD_RATE_MS + 1.0);
        assert_eq!(e.get_param(1), 98.5);
        e.param_hold_end(0.0);
        hold_run(&mut e, 2000.0);
        assert_eq!(e.get_param(1), 98.5);
        e.param_hold(1, 0.5, 0.0);
        e.param_hold_end(0.0);
        hold_run(&mut e, 2000.0);
        assert_eq!(e.get_param(1), 99.0, "a tap steps once");
    }

    #[test]
    fn a_repeat_is_not_moved_past_the_release_by_a_later_input() {
        let mut e = BassSynthEngine::new(48_000.0);
        e.set_param(1, 100.0);
        e.param_hold(1, 0.5, 0.0);
        e.queue_input(28_800, MidiAction::Param { id: 2, value: 0.0 });
        e.inputs.clock = 24_000;
        e.param_hold_end(0.0);
        hold_run(&mut e, 700.0);
        assert_eq!(
            e.get_param(1),
            100.5,
            "a repeat must not apply after the release sample"
        );
    }

    #[test]
    fn osc_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("osc", &[2500, 2502, 2509, 2210, 1810, 1816, 3700]);
    }

    #[test]
    fn sub_and_noise_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("sub/noise", &[160, 162, 163, 164, 170, 172, 173, 176, 177]);
    }

    #[test]
    fn filter_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("filters", &[180, 182, 183, 190, 192, 193]);
    }

    #[test]
    fn env_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("env", &[200, 201, 202, 203, 210, 212, 1806]);
    }

    #[test]
    fn lfo_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("LFO", &[230, 231, 233, 1100, 1780, 1790]);
    }

    #[test]
    fn fx_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("fx", &[270, 271, 1440, 1441, 1852]);
    }

    #[test]
    fn eq_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("EQ", &[400, 401, 402, 413, 421, 500, 502, 720]);
    }

    #[test]
    fn sidechain_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("sidechain", &[2600, 2601]);
    }

    #[test]
    fn keyboard_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("keyboard", &[1507, 1508, 1510, 1511]);
    }

    #[test]
    fn arp_and_clip_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("arp/clip", &[1501, 1504, 1505, 1903, 1930, 1932, 1937, 5400]);
    }

    #[test]
    fn macro_and_matrix_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("macros/matrix", &[10, 11, 17, 1820, 2360, MOD_WHEEL, AFTERTOUCH]);
    }

    #[test]
    fn global_params_land_at_their_sample_in_the_store() {
        lands_at_its_offset("global", &[0, 1, 3, 18, 19, 1803, 1804]);
    }

    #[test]
    fn a_mod_wheel_change_at_an_offset_moves_its_destination_from_that_sample() {
        let mk = || {
            let mut e = BassSynthEngine::new(48_000.0);
            e.init_patch();
            e.set_param(180, 1.0);
            e.set_param(182, 200.0);
            e.note_on(36, 0.9);
            e.set_clock(0.0);
            e
        };
        let (mut a, mut b) = (mk(), mk());
        let mut telemetry = vec![0.0; TELEMETRY_LEN];
        let block = |e: &mut BassSynthEngine, t: &mut Vec<f32>| {
            let (mut l, mut r) = (vec![0.0; 128], vec![0.0; 128]);
            e.render_inputs(128, t, |e, range| e.process_block(&mut l[range.clone()], &mut r[range]));
            l
        };
        for _ in 0..8 {
            assert_eq!(block(&mut a, &mut telemetry), block(&mut b, &mut telemetry));
        }
        // The wheel is routed to Filter 1's cutoff when the patch has no Mod Wheel row
        let at = b.inputs.clock + 64;
        b.queue_input(
            at,
            Input::Param {
                id: MOD_WHEEL,
                value: 1.0,
            },
        );
        let (mut la, mut lb) = (Vec::new(), Vec::new());
        for _ in 0..40 {
            la.extend(block(&mut a, &mut telemetry));
            lb.extend(block(&mut b, &mut telemetry));
        }
        let first = la
            .iter()
            .zip(&lb)
            .position(|(x, y)| x != y)
            .expect("the wheel moves the cutoff");
        assert!(first >= 64, "nothing moves before the wheel's sample: {first}");
        assert!(first < 128, "the cutoff moves from the wheel's sample on: {first}");
    }
}

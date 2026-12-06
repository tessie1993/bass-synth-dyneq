// Canonical Parameter IDs, Enums, Metadata, Math Utilities, and Shared Touch-First Knob Widget
// 100% Parity with crates/dsp/src/lib.rs (lines 749-1210) & crates/wasm/src/lib.rs

export const PARAM_ID = Object.freeze({
  // Global (0..13)
  MASTER_GAIN: 0,
  BPM: 1,
  MONO: 2,
  GLIDE_MS: 3,
  PITCH_BEND_ST: 4,
  FILTER_SERIES: 5,
  PATTERN_PLAY: 8,
  PATTERN_IDX: 9,
  LEGATO: 18,
  PORTA_ALWAYS: 19,
  MACRO_1: 10,
  MACRO_2: 11,
  MACRO_3: 12,
  MACRO_4: 13,
  MOD_WHEEL: 1800,
  AFTERTOUCH: 1801,
  PORTA_CURVE: 1803,
  PORTA_SCALED: 1804,
  NOTE_FOLLOWS_PORTA: 1805,
  ENV_LEGATO_INV_BASE: 1806,
  DISABLE_SMOOTHING: 1852,
  OSC_STACK_BASE: 1810,
  MOD_SLOT_OUTPUT_BASE: 1820,
  OSC_SAMPLE_BASE: 2200,
  OSC_SAMPLE_STRIDE: 12,
  OSC_PANEL_BASE: 2500,
  OSC_PANEL_STRIDE: 20,

  // OSC A (100..119)
  OSC_A_ENABLED: 100,
  OSC_A_MODE: 101,
  OSC_A_BANK: 102,
  OSC_A_OCTAVE: 103,
  OSC_A_SEMITONE: 104,
  OSC_A_FINE: 105,
  OSC_A_WT_POS: 106,
  OSC_A_UNISON: 107,
  OSC_A_DETUNE: 108,
  OSC_A_BLEND: 109,
  OSC_A_SPREAD: 110,
  OSC_A_PHASE: 111,
  OSC_A_PHASE_RAND: 112,
  OSC_A_WARP1_MODE: 113,
  OSC_A_WARP1_AMT: 114,
  OSC_A_WARP2_MODE: 115,
  OSC_A_WARP2_AMT: 116,
  OSC_A_PAN: 117,
  OSC_A_LEVEL: 118,
  OSC_A_ROUTE: 119,

  // OSC B (120..139)
  OSC_B_ENABLED: 120,
  OSC_B_MODE: 121,
  OSC_B_BANK: 122,
  OSC_B_OCTAVE: 123,
  OSC_B_SEMITONE: 124,
  OSC_B_FINE: 125,
  OSC_B_WT_POS: 126,
  OSC_B_UNISON: 127,
  OSC_B_DETUNE: 128,
  OSC_B_BLEND: 129,
  OSC_B_SPREAD: 130,
  OSC_B_PHASE: 131,
  OSC_B_PHASE_RAND: 132,
  OSC_B_WARP1_MODE: 133,
  OSC_B_WARP1_AMT: 134,
  OSC_B_WARP2_MODE: 135,
  OSC_B_WARP2_AMT: 136,
  OSC_B_PAN: 137,
  OSC_B_LEVEL: 138,
  OSC_B_ROUTE: 139,

  // OSC C (140..159)
  OSC_C_ENABLED: 140,
  OSC_C_MODE: 141,
  OSC_C_BANK: 142,
  OSC_C_OCTAVE: 143,
  OSC_C_SEMITONE: 144,
  OSC_C_FINE: 145,
  OSC_C_WT_POS: 146,
  OSC_C_UNISON: 147,
  OSC_C_DETUNE: 148,
  OSC_C_BLEND: 149,
  OSC_C_SPREAD: 150,
  OSC_C_PHASE: 151,
  OSC_C_PHASE_RAND: 152,
  OSC_C_WARP1_MODE: 153,
  OSC_C_WARP1_AMT: 154,
  OSC_C_WARP2_MODE: 155,
  OSC_C_WARP2_AMT: 156,
  OSC_C_PAN: 157,
  OSC_C_LEVEL: 158,
  OSC_C_ROUTE: 159,

  // SUB (160..165)
  SUB_ENABLED: 160,
  SUB_SHAPE: 161,
  SUB_OCTAVE: 162,
  SUB_LEVEL: 163,
  SUB_PAN: 164,
  SUB_DIRECT_OUT: 165,
  VELO_AMP: 2400,
  POLY: 2401,
  LIMIT_SAME_NOTE: 2402,
  STEAL_PRIORITY: 2403,
  SUB_ROUTE: 2404,
  ENV_STAGE_CURVE_BASE: 2410,
  ENV_EXTRA_BASE: 4600,

  // NOISE (170..175)
  NOISE_ENABLED: 170,
  NOISE_TYPE: 171,
  NOISE_LEVEL: 172,
  NOISE_PITCH: 173,
  NOISE_ONE_SHOT: 174,
  NOISE_ROUTE: 175,

  // FILTER 1 (180..187)
  FILTER1_ENABLED: 180,
  FILTER1_TYPE: 181,
  FILTER1_CUTOFF: 182,
  FILTER1_RES: 183,
  FILTER1_DRIVE: 184,
  FILTER1_FAT: 185,
  FILTER1_MIX: 186,
  FILTER1_KEYTRACK: 187,
  FILTER1_PAN: 188,
  FILTER1_CLEAN: 189,

  // FILTER 2 (190..197)
  FILTER2_ENABLED: 190,
  FILTER2_TYPE: 191,
  FILTER2_CUTOFF: 192,
  FILTER2_RES: 193,
  FILTER2_DRIVE: 194,
  FILTER2_FAT: 195,
  FILTER2_MIX: 196,
  FILTER2_KEYTRACK: 197,
  FILTER2_PAN: 198,
  FILTER2_CLEAN: 199,

  // ENV 1..3 (200..224)
  ENV1_ATK: 200,
  ENV1_HOLD: 201,
  ENV1_DEC: 202,
  ENV1_SUS: 203,
  ENV1_REL: 204,
  ENV2_ATK: 210,
  ENV2_HOLD: 211,
  ENV2_DEC: 212,
  ENV2_SUS: 213,
  ENV2_REL: 214,
  ENV3_ATK: 220,
  ENV3_HOLD: 221,
  ENV3_DEC: 222,
  ENV3_SUS: 223,
  ENV3_REL: 224,

  // LFO 1..4 (230..267)
  LFO1_MODE: 230,
  LFO1_SHAPE: 231,
  LFO1_TRIG: 232,
  LFO1_RATE_HZ: 233,
  LFO1_BPM_SYNC: 234,
  LFO1_SYNC_DIV: 235,
  LFO1_SMOOTH: 236,
  LFO1_PHASE: 237,
  LFO2_MODE: 240,
  LFO2_SHAPE: 241,
  LFO2_TRIG: 242,
  LFO2_RATE_HZ: 243,
  LFO2_BPM_SYNC: 244,
  LFO2_SYNC_DIV: 245,
  LFO2_SMOOTH: 246,
  LFO2_PHASE: 247,
  LFO3_MODE: 250,
  LFO3_SHAPE: 251,
  LFO3_TRIG: 252,
  LFO3_RATE_HZ: 253,
  LFO3_BPM_SYNC: 254,
  LFO3_SYNC_DIV: 255,
  LFO3_SMOOTH: 256,
  LFO3_PHASE: 257,
  LFO4_MODE: 260,
  LFO4_SHAPE: 261,
  LFO4_TRIG: 262,
  LFO4_RATE_HZ: 263,
  LFO4_BPM_SYNC: 264,
  LFO4_SYNC_DIV: 265,
  LFO4_SMOOTH: 266,
  LFO4_PHASE: 267,

  // FX RACK (270..287)
  FX_DIST_EN: 270,
  FX_DIST_TYPE: 271,
  FX_DIST_DRIVE: 272,
  FX_DIST_MIX: 273,
  FX_DIST_SPLIT_HZ: 274,
  FX_HYPER_EN: 275,
  FX_HYPER_MIX: 276,
  FX_HYPER_DETUNE: 277,
  FX_DIM_SIZE: 278,
  FX_DIM_MIX: 279,
  FX_OTT_EN: 280,
  FX_OTT_DEPTH: 281,
  FX_OTT_TIME: 282,
  FX_DELAY_EN: 283,
  FX_DELAY_MS: 284,
  FX_DELAY_FB: 285,
  FX_DELAY_MIX: 286,
  FX_MONO_BELOW_HZ: 287,

  // MAutoDynamicEq Global (400..422)
  EQ_ENABLED: 400,
  EQ_DRY_WET: 401,
  EQ_SHIFT_ST: 402,
  EQ_INPUT_GAIN_DB: 403,
  EQ_OUTPUT_GAIN_DB: 404,
  EQ_SOFT_SAT: 405,
  EQ_ANALOG: 406,
  EQ_SMOOTHNESS_PCT: 407,
  EQ_NONLINEAR_GAIN: 408,
  EQ_MS_MODE: 409,
  EQ_AGC: 410,
  EQ_SAFETY_LIMITER: 411,
  EQ_HP_ENABLED: 412,
  EQ_HP_FREQ: 413,
  EQ_HP_SLOPE_DB: 414,
  EQ_LP_ENABLED: 415,
  EQ_LP_FREQ: 416,
  EQ_LP_SLOPE_DB: 417,
  EQ_AUTO_LISTEN_ACTIVE: 418,
  EQ_AUTO_LISTEN_FREQ: 419,
  EQ_AUTO_LISTEN_Q: 420,
  EQ_AUTO_EQ_MAX_BANDS: 421,
  EQ_ANALYZER_PAUSED: 422,

  // EQ Band Offsets (500 + band*30 + k)
  EQ_BAND_K_ENABLED: 0,
  EQ_BAND_K_FILTER_TYPE: 1,
  EQ_BAND_K_FREQ_HZ: 2,
  EQ_BAND_K_GAIN_DB: 3,
  EQ_BAND_K_Q: 4,
  EQ_BAND_K_SLOPE: 5,
  EQ_BAND_K_CHANNEL: 6,
  EQ_BAND_K_DYN_ENABLED: 7,
  EQ_BAND_K_DYN_GAIN_DB: 8,
  EQ_BAND_K_THRESHOLD_DB: 9,
  EQ_BAND_K_LEVEL_GAIN_DB: 10,
  EQ_BAND_K_ATTACK_MS: 11,
  EQ_BAND_K_RELEASE_MS: 12,
  EQ_BAND_K_TRANSIENT_MIX: 13,
  EQ_BAND_K_RMS_MS: 14,
  EQ_BAND_K_PEAK_HOLD_MS: 15,
  EQ_BAND_K_DET_DELAY_MS: 16,
  EQ_BAND_K_LINK_CH: 17,
  EQ_BAND_K_DET_MODE: 18,
  EQ_BAND_K_INPUT_TAP: 20,
  EQ_BAND_K_SHAPE: 21,
  EQ_BAND_K_BP_ENABLED: 22,
  EQ_BAND_K_BP_FREQ: 23,
  EQ_BAND_K_BP_Q: 24,
  EQ_BAND_K_HARM_DEPTH: 25,
  EQ_BAND_K_HARM_LINEAR: 26,
  EQ_BAND_K_HARM_SEMITONES: 27,
  EQ_BAND_K_HARM_MAX_COUNT: 28,
  EQ_BAND_K_HARM_GRID_MASK: 29,

  // EQ Modulator Offsets (720 + mod*8 + k)
  EQ_MOD_K_ENABLED: 0,
  EQ_MOD_K_MODE: 1,
  EQ_MOD_K_TARGET_BAND: 2,
  EQ_MOD_K_TARGET_PARAM: 3,
  EQ_MOD_K_RATE_HZ: 4,
  EQ_MOD_K_DEPTH: 5,
  EQ_MOD_K_PITCH_OFFSET_ST: 6,
});

// Address helpers matching crates/dsp/src/lib.rs
export function oscParam(oscIdx, k) {
  return 100 + (oscIdx | 0) * 20 + (k | 0);
}
export function envParam(envIdx, k) {
  return (envIdx | 0) < 3 ? 200 + (envIdx | 0) * 10 + (k | 0) : 290 + (k | 0);
}
export function lfoParam(lfoIdx, k) {
  return (lfoIdx | 0) < 4 ? 230 + (lfoIdx | 0) * 10 + (k | 0) : 1100 + ((lfoIdx | 0) - 4) * 10 + (k | 0);
}
export function lfoExtParam(lfoIdx, k) {
  return 1360 + (lfoIdx | 0) * 4 + (k | 0);
}
export function lfoPointParam(lfoIdx, point) {
  return 1200 + (lfoIdx | 0) * 16 + (point | 0);
}
export function clipParam(step, k) {
  return 1600 + (step | 0) * 2 + (k | 0);
}
export function macroParam(m) {
  return 10 + (m | 0);
}
export const NUM_ENVS = 4;
export const NUM_LFOS = 10;
export const NUM_MACROS = 8;
export const CLIP_STEPS = 32;
export const CLIP_PATTERN_INDEX = 4;
export function matrixParam(slot, k) {
  const s = slot | 0;
  return (s < 32 ? 800 + s * 8 : 3000 + (s - 32) * 8) + (k | 0);
}
export function matrixOutputParam(slot) {
  const s = slot | 0;
  return s < 32 ? 1820 + s : 3256 + (s - 32);
}
export function matrixAuxCurveParam(slot) {
  const s = slot | 0;
  return s < 32 ? 2360 + s : 3288 + (s - 32);
}
export function eqBandParam(bandIdx, k) {
  return 500 + (bandIdx | 0) * 30 + (k | 0);
}
export function eqHarmDynFundParam(bandIdx) {
  return 710 + (bandIdx | 0);
}
export function eqModParam(modIdx, k) {
  return 720 + (modIdx | 0) * 8 + (k | 0);
}

// Canonical Enum Lists
export const PRESET_NAMES = Object.freeze([
  'Floor Sine',
  'Rounded Floor',
  'Drop 808',
  'Gravel Slide 808',
  'Knock 808',
  'Steel Reese',
  'Tidal Reese',
  'Drift Phase Reese',
  'Gunshot Neuro',
  'Yawn Growl',
  'Circuit Talker',
  'Twin Notch Tear',
  'Half Note Wub',
  'Triplet Gobble',
  'Step Wob',
  'Acid Slide',
  'Square Squelch',
  'Rubber Pluck',
  'Wood Knock',
  'Wow Bassline',
  'Velvet FM House',
  'Rumble FM',
  'Bounce Donk',
  'Brass Hit Bass',
  'Swoop Hoover',
  'Two-Step Fifth',
  'Octave Roller Arp',
  'Acid Run',
  'Shuffle Pump Bass',
  'Clay Pluck',
  'Kalimba Tine',
  'Hollow Mallet',
  'Dust Pad',
  'Breath Swell',
  'Round Sub House',
  'Airy Arp',
  'Felt Keys',
  'Glass Chord',
  'Night Drive Bass',
  'Rumble Floor',
  'Acid Walker',
  'Dub Chord Stab',
  'Metal Hit',
  'Hypnotic Pulse',
  'Iron Drone',
  'Warehouse Stab',
  'Pipe Perc',
  'Sample Hold Seq',
  'Offbeat Grit',
  'Donk Metal',
  'Coin Bass',
  'Shiny Chord',
  'Bend Lead',
  'Bounce Pluck Bass',
  'Vowel Hit Bass',
  'Elastic Wobble',
  'Club Organ',
  'Rolling Sixteenth',
  'Gallop Roll',
  'Squelch Lead',
  'Laser Zap',
  'Noise Riser',
  'Gated Pad',
  'Twisted Lead',
  'Bubble Seq',
  'Click Sub',
  'Low Drift Reese',
  'Gnash Growl',
  'Comb Chew',
  'Lucid Arp',
  'Silk Lead',
  'Tidal Pad',
  'Afterglow Stab',
  'Driving Pulse Bass',
  'Choir Breath',
  'String Pluck',
  'Marimba Run',
  'Hazy Keys',
  'Deep Sub Pluck',
  'Distant Clang',
  'Modular Blip',
  'Tunnel Drone',
  'Rave Stab',
  'Ghost Chord',
  'Acid Squeal',
  'Peak Time Bass',
  'Bleep Seq',
  'Rattle Perc',
  'Saw Throb',
  'Slap House Bass',
  'Bright Saw Stab',
  'Rubber Donk',
  'Gliss Lead',
  'Metal Pluck Bass',
  'Chop Vox',
  'Laser Bass',
  'Night Roll',
  'Forest Twitter',
  'Acid Spiral',
  'Psy Pluck',
  'Downlifter',
  'Hollow Gate Pad',
  'Fizz Lead',
  'Wide Reese Grind',
  'Hollow Sub',
  'Snarl Growl',
  'Rubber 808',
  'Tape Sub',
  'Neuro Sweep',
  'Glass EP',
  'Drawbar Organ',
  'Toy Bell',
  'Warm Analog Pad',
  'Shimmer Pad',
  'Grain Cloud',
  'Slow Sweep Pad',
  'Square Lead',
  'Sync Lead',
  'Whistle Lead',
  'Brass Lead',
  'Harp Pluck',
  'Bell Pluck',
  'Snap Pluck',
  'Rise Sweep',
  'Impact Boom',
  'Siren',
  'Synth Kick',
  'Synth Snare',
  'Metal Hat',
]);

export const PRESET_CATEGORIES = Object.freeze([
  'Sub',
  'Sub',
  '808',
  '808',
  '808',
  'Reese',
  'Reese',
  'Reese',
  'Growl / Neuro',
  'Growl / Neuro',
  'Growl / Neuro',
  'Growl / Neuro',
  'Wobble',
  'Wobble',
  'Wobble',
  'Acid',
  'Acid',
  'Pluck',
  'Pluck',
  'FM',
  'FM',
  'FM',
  'FM',
  'Stab',
  'Stab',
  'Stab',
  'Arp',
  'Acid',
  'FM',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Organic House',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Sub',
  'Reese',
  'Growl / Neuro',
  'Growl / Neuro',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Melodic House',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Techno',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Future House',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Psytrance',
  'Reese',
  'Sub',
  'Growl / Neuro',
  '808',
  'Sub',
  'Growl / Neuro',
  'Keys',
  'Keys',
  'Keys',
  'Pad',
  'Pad',
  'Pad',
  'Pad',
  'Lead',
  'Lead',
  'Lead',
  'Lead',
  'Pluck',
  'Pluck',
  'Pluck',
  'FX',
  'FX',
  'FX',
  'Drums',
  'Drums',
  'Drums',
]);

export const WT_BANK_NAMES = Object.freeze([
  'Basic Shapes',
  'Analog Bass',
  'Monster Growl',
  'Reese Detune',
  'FM Metallic',
  'Acid 303',
  'Sub Harmonic',
  'Digital Brutal',
  'User',
]);

export const SAMPLE_BANK_NAMES = Object.freeze([
  'Reese Slab', 'Sub Pluck 808', 'Metallic Bow', 'Acid Slap', 'User 1', 'User 2', 'User 3', 'User 4', 'Reese Slab',
]);

export const SAMPLE_LOOP_NAMES = Object.freeze(['Scan Loop', 'One-Shot', 'Fwd Loop', 'Rev Loop', 'Fwd/Rwd']);

export const OSC_MODE_NAMES = Object.freeze([
  'Wavetable',
  'Sample',
  'Granular',
  'Spectral',
  'Multisample',
]);

export const WARP_MODE_NAMES = Object.freeze([
  'Off',
  'Sync',
  'Bend +',
  'Bend -',
  'Bend +/-',
  'PWM',
  'Asym +',
  'Asym -',
  'Flip',
  'Mirror',
  'Quantize',
  'FM (Other)',
  'PD (Other)',
  'AM (Other)',
  'RM (Other)',
  'Sine Fold',
  'Asym +/-',
  'Odd/Even',
  'LPF',
  'HPF',
  'Tube',
  'Soft Clip',
  'Hard Clip',
  'Diode 1',
  'Diode 2',
  'Linear Fold',
  'Zero-Square',
  'Asym',
  'Rectify',
  'Sine Shaper',
  'Stomp Box',
  'Tape Sat.',
  'Soft Sat.',
  'Remap 3',
]);

// Menu order and categories from the manual's warp table; values are engine indices.
export const WARP_MENU = Object.freeze([
  ['', [0, 1]],
  ['Alt Warp', [2, 3, 4, 5, 6, 7, 16, 8, 9, 33, 10, 17]],
  ['Filter', [18, 19]],
  ['Distortion', [20, 21, 22, 23, 24, 25, 15, 26, 27, 28, 29, 30, 31, 32]],
  ['FM / PD / AM / RM', [11, 12, 13, 14]],
]);

// Modes that reshape the waveform cycle; sample-based sources skip them.
export const WARP_CYCLE_MODES = Object.freeze([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 17, 33]);

export const UNISON_MODE_NAMES = Object.freeze(['Linear', 'Super', 'Exp', 'Inv', 'Random']);
export const GRAIN_WINDOW_NAMES = Object.freeze([
  'Hann', 'Welch', 'Gaussian', 'Blackman-Harris', 'Sinc', 'Tukey', 'Triangle', 'Trapezoid', 'ExpDec', 'Exp Dec Rev',
]);
export const SPEC_FILTER_NAMES = Object.freeze(['Low Pass', 'High Pass', 'Band Pass', 'Notch', 'Comb']);
export const OSC_ROUTE_SHORT = Object.freeze(['F1', 'F2', 'F1+F2', 'MAIN', 'DIRECT', 'NONE']);

export const OSC_ROUTE_NAMES = Object.freeze([
  'Filter 1',
  'Filter 2',
  'F1 + F2',
  'Main FX',
  'Direct Out',
  'None (Mod)',
]);

export const MIX_CHANNEL_NAMES = Object.freeze(['SUB', 'OSC A', 'OSC B', 'OSC C', 'NOISE', 'FILTER 1', 'FILTER 2']);
export const MIX_PARAM = Object.freeze({
  BALANCE: 2300,
  SUB_ROUTE: 2305,
  SEND: 2310,
  FILTER_LEVEL: 2330,
  FILTER_OUT: 2332,
  BUS_LEVEL: 2340,
  BUS_OUT: 2342,
  MAIN_LEVEL: 2344,
  DIRECT_LEVEL: 2345,
  AUX_CURVE: 2360,
});

export const SUB_SHAPE_NAMES = Object.freeze([
  'Sine',
  'Triangle',
  'Saw',
  'Square',
  'Pulse',
  'RoundRect',
]);

export const NOISE_TYPE_NAMES = Object.freeze([
  'White',
  'Pink',
  'Crackle',
  'SubClick',
]);

export const FILTER_TYPE_NAMES = Object.freeze([
  'MG Low 12',
  'MG Low 24',
  'Low 12',
  'Low 24',
  'High 12',
  'Band 12',
  'Notch 12',
  'Peak 12',
  'Cmb +',
  'Cmb -',
  'Phaser',
  'Formant (legacy)',
  'High 24',
  'Band 24',
  'Acid 18',
  'LBH',
  'Ring Mod (legacy)',
  'SampHold',
  'Resonator',
  'Scream (legacy)',
  'MG Low 6',
  'MG Low 18',
  'Low 6',
  'Low 18',
  'High 6',
  'High 18',
  'Notch 24',
  'Peak 24',
  'LH',
  'LB',
  'LP',
  'LN',
  'HB',
  'HP',
  'HN',
  'BP',
  'BN',
  'PP',
  'PN',
  'NN',
  'LPH',
  'LNH',
  'BPN',
  'Cmb L',
  'Flg L',
  'Phs L',
  'Cmb H',
  'Flg H',
  'Phs H',
  'Cmb HL',
  'Flg HL',
  'Phs HL',
  'Low EQ 6',
  'Low EQ 12',
  'Band EQ 12',
  'High EQ 6',
  'High EQ 12',
  'Ring Modx2',
  'SampHold-',
  'Combs',
  'Allpasses',
  'Reverb',
  'French LP',
  'German LP',
  'Add Bass',
  'Formant-II',
  'Formant-III',
  'Bandreject',
  'Dist.Comb 1 LP',
  'Dist.Comb 1 BP',
  'Dist.Comb 2 LP',
  'Dist.Comb 2 BP',
  'Scream BP',
  'Wsp',
  'DJ Mixer',
  'Diffusor',
  'MG Ladder',
  'EMS Ladder',
  'MG Dirty',
  'PZ SVF',
  'Comb 2',
  'Exp MM',
  'Exp BPF',
  'Acid Ladder',
  'Formant-I',
  'Scream LP',
  'Ring Mod',
]);

export const STEAL_PRIORITY_NAMES = Object.freeze(['Newest', 'Oldest', 'Highest', 'Lowest', 'Velocity']);

export const LFO_MODE_NAMES = Object.freeze([
  'Normal',
  'Chaos Lorenz',
  'Chaos Rossler',
  'S&H',
  'Path',
  'Custom (Draw)',
]);

export const LFO_SHAPE_NAMES = Object.freeze([
  'Triangle',
  'Sine Wobble',
  'Pluck Decay',
  'Swell Rise',
  'Double Bump',
  'Step 8',
  'Sharkfin Growl',
  'Gate Square',
  'Saw Down',
  'Saw Up',
  'Exp Spike',
  'Wub Triplet',
  'Trance Gate',
  'Double Pluck',
]);

export const LFO_TRIG_NAMES = Object.freeze(['Free', 'Retrig', 'Env']);

export const LFO_SYNC_DIV_NAMES = Object.freeze([
  '4 Bars',
  '2 Bars',
  '1 Bar',
  '1/2',
  '1/4',
  '1/8',
  '1/8T',
  '1/16',
  '1/16T',
  '1/32',
  '8 Bars',
  '1/64',
  '16 Bars',
  '32 Bars',
  '1/128',
]);

export const LFO_DIRECTION_NAMES = Object.freeze(['Forward', 'Reverse', 'Ping Pong']);
export const LFO_TRIPDOT_NAMES = Object.freeze(['Straight', 'Triplet', 'Dotted']);
export function lfoAuxParam(lfoIdx, k) {
  return 1700 + (lfoIdx | 0) * 8 + (k | 0);
}
// Point modulation busses: matrix-only destinations that move LFO graph points (bus k is 0-based here).
export const LFO_BUSSES = 8;
export function lfoBusParam(lfoIdx, k) {
  return 3400 + (lfoIdx | 0) * 8 + (k | 0);
}

export const DIST_TYPE_NAMES = Object.freeze([
  'Tube',
  'SoftClip',
  'HardClip',
  'Diode',
  'Wavefold',
  'Bitcrush',
  'Lin Fold',
  'Zero-Square',
  'Downsample',
  'Asym',
  'Rectify',
  'Sine Shaper',
]);

export const MOD_SOURCE_NAMES = Object.freeze([
  'None',
  'ENV 1',
  'ENV 2',
  'ENV 3',
  'LFO 1',
  'LFO 2',
  'LFO 3',
  'LFO 4',
  'Macro 1',
  'Macro 2',
  'Macro 3',
  'Macro 4',
  'Velocity',
  'Note Pitch',
  'ENV 4',
  'LFO 5',
  'LFO 6',
  'LFO 7',
  'LFO 8',
  'LFO 9',
  'LFO 10',
  'Macro 5',
  'Macro 6',
  'Macro 7',
  'Macro 8',
  'Mod Wheel',
  'Aftertouch',
  'Pitch Bend',
  'Note-On Rand 1',
  'Note-On Rand 2',
  'Note-On Rand (Discrete)',
  'Note-On Alt 1',
  'Note-On Alt 2',
  'Release Velocity',
  'Fixed',
  'Active Voices',
  'EQ Band 1 GR', 'EQ Band 2 GR', 'EQ Band 3 GR', 'EQ Band 4 GR', 'EQ Band 5 GR', 'EQ Band 6 GR', 'EQ Band 7 GR',
  'EQ Band 1 Level', 'EQ Band 2 Level', 'EQ Band 3 Level', 'EQ Band 4 Level', 'EQ Band 5 Level', 'EQ Band 6 Level', 'EQ Band 7 Level',
  'EQ Input',
  '', '', '', '', '', '', '', '', '', '', '',
  'LFO 1 Y', 'LFO 2 Y', 'LFO 3 Y', 'LFO 4 Y', 'LFO 5 Y', 'LFO 6 Y', 'LFO 7 Y', 'LFO 8 Y', 'LFO 9 Y', 'LFO 10 Y',
]);

// Sidechain field offsets within a module (crates/dsp/src/sidechain.rs F_*)
export const SC_F = Object.freeze({
  MODE: 0, SRC: 1, AMOUNT: 2, ATTACK: 3, RELEASE: 4, HP: 5, LP: 6, TARGET: 7,
  LISTEN: 8, GAIN: 9, DURATION: 10, SHAPE: 11, DEPTH: 12, RECOVERY: 13, SMOOTH: 14, THRESH: 15,
});
export function scParam(m, f) {
  return 2600 + m * 16 + f;
}
export const SC_EQ_SRC = 2810;
export const SC_EQ_LISTEN = 2817;
export const SC_MODE_NAMES = Object.freeze(['Off', 'Follow', 'Loop', 'Trigger']);
export const SC_SHAPE_NAMES = Object.freeze(['Fast', 'Smooth', 'Round', 'Late']);
export const SC_DURATION_NAMES = Object.freeze(['1/16', '1/8', '1/4', '1/2', '1 Bar']);
// TARGET per module: [main, param]; 2 is always the module output
export const SC_TARGET_NAMES = Object.freeze([
  ['Wet', 'Drive'], ['Wet', 'Detune'], ['Detector', 'Depth'], ['Wet', 'Feedback'], ['Wet', 'Depth'], ['Wet', 'Depth'],
  ['Wet', 'Depth'], ['Wet', 'Size'], ['Detector', 'Threshold'], ['Wet', 'Mid Gain'], ['Wet', 'Shift'], ['Wet', 'Cutoff'], ['Gain', 'Width'],
]);
export const SC_AUDIO_SOURCES = Object.freeze([
  [0, 'Own input'], [1, 'Previous module'], [2, 'OSC A'], [3, 'OSC B'], [4, 'OSC C'], [5, 'Sub'], [6, 'Noise'],
  [7, 'Filter 1'], [8, 'Filter 2'], [9, 'Pre-FX mix'], [10, 'Main bus in'], [11, 'Bus 1 in'], [12, 'Bus 2 in'],
]);
export function scSourceName(id) {
  const n = Number(id) | 0;
  const a = SC_AUDIO_SOURCES.find((x) => x[0] === n);
  if (a) return a[1];
  if (n >= 32 && n < 96 && MOD_SOURCE_NAMES[n - 32]) return MOD_SOURCE_NAMES[n - 32];
  return `Source ${n}`;
}

export const UNISON_STACK_NAMES = Object.freeze([
  'Stack Off', '12 (1x)', '12 (2x)', '12 (3x)', '12+7 (1x)', '12+7 (2x)', '12+7 (3x)', 'Center-12', 'Center-24',
]);

export const MOD_SLOT_COUNT = 64;

export const MOD_SOURCE_SHORT = Object.freeze([
  '', 'E1', 'E2', 'E3', 'L1', 'L2', 'L3', 'L4', 'M1', 'M2', 'M3', 'M4', 'VEL', 'NOTE',
  'E4', 'L5', 'L6', 'L7', 'L8', 'L9', 'L10', 'M5', 'M6', 'M7', 'M8',
  'MW', 'AT', 'PB', 'RND1', 'RND2', 'RNDD', 'ALT1', 'ALT2', 'RVEL', 'FIX', 'VOX',
  'GR1', 'GR2', 'GR3', 'GR4', 'GR5', 'GR6', 'GR7', 'DL1', 'DL2', 'DL3', 'DL4', 'DL5', 'DL6', 'DL7', 'EQIN',
]);

const _ENV_C = '#f2a33a';
const _LFO_C = '#2ba6e1';
const _MAC_C = '#c77dff';
const _KEY_C = '#ff6b8b';
const _EQ_C = '#4fd1a5';
export const MOD_SOURCE_COLORS = Object.freeze([
  _LFO_C, _ENV_C, _ENV_C, _ENV_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _MAC_C, _MAC_C, _MAC_C, _MAC_C, _KEY_C, _KEY_C,
  _ENV_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _MAC_C, _MAC_C, _MAC_C, _MAC_C,
  _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C,
  _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C, _EQ_C,
  _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C, _KEY_C,
  _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C, _LFO_C,
]);

// Source ids in display order (envelopes, LFOs, macros, then key sources)
export const MOD_SOURCE_ORDER = Object.freeze([
  1, 2, 3, 14, 4, 5, 6, 7, 15, 16, 17, 18, 19, 20, 8, 9, 10, 11, 21, 22, 23, 24, 12, 13, 25, 26, 27,
]);

export function envSourceId(e) {
  return e < 3 ? 1 + e : 14;
}
export function lfoSourceId(l) {
  return l < 4 ? 4 + l : 11 + l;
}
// Second output of LFO l: the Path curve's x, the chaos attractor's second axis
export function lfoYSourceId(l) {
  return 62 + l;
}
export function macroSourceId(m) {
  return m < 4 ? 8 + m : 17 + m;
}

// Rack module names in module id order (engine param_meta::FX_MODULE_NAMES)
export const FX_MODULE_NAMES = [];
export const FX_SPLIT_NAMES = Object.freeze(['All', 'Highs', 'Lows', 'Mid', 'Side']);
export const ARP_MODE_NAMES = Object.freeze(['Up', 'Down', 'Up-Down', 'Random', 'As Played']);
export const ARP_RATE_NAMES = Object.freeze(['1/4', '1/8', '1/8T', '1/16', '1/16T', '1/32']);

// FX buttons and selectors the matrix can drive (engine fx_switch_spec, carried in PARAM_META)
export function isFxSwitchDest(id) {
  const m = PARAM_META[Number(id) | 0];
  return !!(m && m.fxSwitch);
}
// Dynamic EQ params reached through the EQ's own params (engine: eq_mod_spec); toggles flagged separately
const EQ_BAND_MOD_FIELDS = new Set([4, 9, 10, 11, 12, 13, 14, 15, 16, 17, 23, 24, 25, 27]);
const EQ_BAND_SWITCH_FIELDS = new Set([0, 7, 20, 22, 26]);
export function isEqSwitchDest(id) {
  const n = Number(id) | 0;
  if (n === 410 || n === 411 || n === 412 || n === 415) return true;
  return n >= 500 && n <= 709 && EQ_BAND_SWITCH_FIELDS.has((n - 500) % 30);
}
export function isEqParamDest(id) {
  const n = Number(id) | 0;
  if ([401, 402, 403, 404, 405, 406, 407, 408, 413, 416, 419, 420].includes(n) || isEqSwitchDest(n)) return true;
  if (n >= 500 && n <= 709) return [2, 3, 8].includes((n - 500) % 30) || EQ_BAND_MOD_FIELDS.has((n - 500) % 30);
  return false;
}
export function isEnvDest(id) {
  const n = Number(id) | 0;
  return ((n >= 200 && n <= 229) || (n >= 290 && n <= 297)) && n % 10 <= 6;
}

// Engine is_mod_dest(), carried in PARAM_META
export function isModDest(id) {
  const m = PARAM_META[Number(id) | 0];
  return !!(m && m.mod);
}

// ModDest enum values used by version 1 patch files -> parameter ids
export const LEGACY_MOD_DEST_PARAM = Object.freeze([
  0, 106, 114, 116, 126, 134, 146, 182, 183, 192, 193, 272, 4, 402, 502, 532, 562, 568, 592, 593,
]);

export const BASS_PATTERN_NAMES = Object.freeze([
  'Club Rolling Bass (F1)',
  'DnB Neuro Reese (D1)',
  'Dubstep Wobble (E1)',
  'Acid 303 Line (G1)',
  'User Clip',
]);

// Melda MAutoDynamicEq Enums & Constants
export const EQ_FILTER_TYPE_NAMES = Object.freeze([
  'Peak',
  'Low Shelf',
  'High Shelf',
  'Res Low Shelf',
  'Res High Shelf',
  'Band Shelf',
  'Band Shelf Steep',
  'High Pass',
  'Low Pass',
  'High Pass 1P',
  'Low Pass 1P',
  'Band Pass',
  'Notch',
  'Tilt',
]);

export const EQ_BAND_COLORS = Object.freeze([
  '#8f6ce0',
  '#4f7be6',
  '#2fa3c4',
  '#3ca668',
  '#89b842',
  '#c99c3c',
  '#cf5955',
]);

export const EQ_ACTION = Object.freeze({
  EQUALIZE: 0,
  SEPARATE: 1,
  REMOVE_RESONANCES: 2,
  TOGGLE_ANALYZE_SOURCE: 3,
  TOGGLE_ANALYZE_TARGET: 4,
  SWAP_SOURCE_TARGET: 5,
  RESET_ANALYSIS: 6,
  SWAP_GAINS: 7,
  INVERT_GAINS: 8,
  RESET_BANDS: 9,
  LOAD_PROFILE_0: 10,
  LOAD_PROFILE_1: 11,
  LOAD_PROFILE_2: 12,
  LOAD_PROFILE_3: 13,
  LOAD_PROFILE_4: 14,
  LOAD_PROFILE_5: 15,
});

export const EQ_SOURCE_PROFILES = Object.freeze([
  'Club Sub Bass',
  'Neuro / DnB Bass',
  'Modern Trap 808',
  'Warm Analog Moog',
  'Pink Reference (-3 dB/oct)',
]);

export const EQ_DETECTOR_MODES = Object.freeze([
  'Filtered Compensated',
  'Filtered',
  'Entire Spectrum',
]);

export const EQ_TRANSFER_SHAPES = Object.freeze([
  'Linear',
  'Squared',
  'Logarithmic',
]);

export const EQ_MOD_TYPES = Object.freeze([
  'Off',
  'LFO',
  'Follower',
  'Pitch Track',
  'Random',
]);

export const EQ_MOD_TARGETS = Object.freeze([
  'Band Freq',
  'Band Gain',
  'Band Dyn Gain',
  'Band Q',
]);

// Matches crates/dsp/src/dynamic_eq/mod.rs BandChannel (0=Both, 1=LeftOrMid, 2=RightOrSide)
export const EQ_BAND_CHANNELS = Object.freeze([
  'L+R / M+S',
  'Left / Mid',
  'Right / Side',
]);

// Logarithmic 20 Hz..20 kHz mapping of the engine (math::norm_to_freq / freq_to_norm)
export function normToFreq(t) {
  return _pmEx.engine_norm_to_freq(Number(t) || 0);
}

export function freqToNorm(hz) {
  return _pmEx.engine_freq_to_norm(Number(hz) || 20);
}

export function freqToNoteName(hz) {
  const f = Number(hz);
  if (!Number.isFinite(f) || f <= 0) return '--';
  const noteNames = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  const midi = Math.round(69 + 12 * Math.log2(f / 440));
  if (midi < 0 || midi > 127) return '--';
  const name = noteNames[((midi % 12) + 12) % 12];
  const octave = Math.floor(midi / 12) - 1;
  return name + octave;
}

// Filled from the engine tables by installEngineTables(), before any UI mounts.
export const PARAM_META = {};
export const MOD_DEST_IDS = [];
export const MOD_DEST_GROUPS = [];
// Named telemetry offsets (crates/dsp/src/telemetry.rs), e.g. TELE.meterOutL
export const TELE = {};
// Filter type menu: [{ label, types: [{ id, name, v }] }], v = label of the type's VAR knob
export const FILTER_TYPE_GROUPS = [];
export const FILTER_TYPE_ORDER = [];
// Factory FX module presets: [{ index, module, name }]
export const FX_MODULE_PRESET_LIST = [];
export const EQ_EDGE_SLOPES = [];
export const EQ_BAND_SLOPES = [];

const _PM_KINDS = ['float', 'int', 'enum', 'bool'];
const _PM_T = { PARAMS: 0, UNITS: 1, FX_MODULES: 2, TELEMETRY: 3, FILTER_TYPES: 4, FX_MODULE_PRESETS: 5, EQ_EDGE: 6, EQ_BAND: 7 };
let _pmEx = null;

function _pmTable(ex, kind) {
  const p = ex.engine_table_ptr(kind);
  const n = ex.engine_table_len(kind);
  const tp = ex.engine_table_text_ptr(kind);
  const tn = ex.engine_table_text_len(kind);
  const nums = n ? new Float64Array(ex.memory.buffer, p, n).slice() : new Float64Array(0);
  const text = tn ? new TextDecoder().decode(new Uint8Array(ex.memory.buffer, tp, tn).slice()).split('\n') : [];
  return { nums, text };
}

function _pmInstallParams(ex) {
  const units = _pmTable(ex, _PM_T.UNITS).text;
  const { nums, text } = _pmTable(ex, _PM_T.PARAMS);
  for (let i = 0; i * 8 < nums.length; i++) {
    const r = i * 8;
    const flags = nums[r + 6];
    const id = nums[r];
    PARAM_META[id] = Object.freeze({
      id,
      name: text[i],
      min: nums[r + 1],
      max: nums[r + 2],
      default: nums[r + 3],
      step: nums[r + 4],
      unit: units[nums[r + 5]] || '',
      log: !!(flags & 4),
      type: _PM_KINDS[flags & 3],
      mod: !!(flags & 8),
      fxSwitch: !!(flags & 16),
    });
  }
  Object.freeze(PARAM_META);
}

function _pmInstallMenus(ex) {
  FX_MODULE_NAMES.push(..._pmTable(ex, _PM_T.FX_MODULES).text);
  const tl = _pmTable(ex, _PM_T.TELEMETRY);
  tl.text.forEach((k, i) => {
    TELE[k] = tl.nums[i];
  });
  const ft = _pmTable(ex, _PM_T.FILTER_TYPES);
  const info = ft.text.map((line) => line.split('\t'));
  ft.nums.forEach((id) => {
    const [name, label, v] = info[id];
    let g = FILTER_TYPE_GROUPS[FILTER_TYPE_GROUPS.length - 1];
    if (!g || g.label !== label) FILTER_TYPE_GROUPS.push((g = { label, types: [] }));
    const t = Object.freeze({ id, name, v });
    g.types.push(t);
    FILTER_TYPE_ORDER.push(t);
  });
  const mp = _pmTable(ex, _PM_T.FX_MODULE_PRESETS);
  mp.text.forEach((name, index) => FX_MODULE_PRESET_LIST.push(Object.freeze({ index, module: mp.nums[index], name })));
  EQ_EDGE_SLOPES.push(..._pmTable(ex, _PM_T.EQ_EDGE).nums);
  EQ_BAND_SLOPES.push(..._pmTable(ex, _PM_T.EQ_BAND).nums);
  [FX_MODULE_NAMES, FILTER_TYPE_GROUPS, FILTER_TYPE_ORDER, FX_MODULE_PRESET_LIST, EQ_EDGE_SLOPES, EQ_BAND_SLOPES, TELE].forEach(Object.freeze);
}

// Reads the engine's metadata tables (any instance of the wasm module). Safe to call more than once.
export function installEngineTables(ex) {
  if (_pmEx) return;
  _pmEx = ex;
  _pmInstallParams(ex);
  _pmInstallMenus(ex);
  MOD_DEST_IDS.push(...Object.keys(PARAM_META).map(Number).filter(isModDest).sort((x, y) => x - y));
  const groups = new Map();
  MOD_DEST_IDS.forEach((id) => {
    const g = modDestGroupIndex(id);
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(id);
  });
  const synth = ['Global & Macros', 'Oscillators', 'Sub & Noise', 'Filters', 'LFOs', 'Dynamic EQ', 'Envelopes'];
  const label = (g) => (g < 100 ? synth[g] : g - 100 < FX_MODULE_NAMES.length ? `FX · ${FX_MODULE_NAMES[g - 100]}` : 'FX · Output & Buses');
  [...groups.keys()].sort((x, y) => x - y).forEach((g) => MOD_DEST_GROUPS.push(Object.freeze([label(g), Object.freeze(groups.get(g))])));
  Object.freeze(MOD_DEST_IDS);
  Object.freeze(MOD_DEST_GROUPS);
}

export function filterTypeInfo(id) {
  const n = Math.round(Number(id)) || 0;
  return FILTER_TYPE_ORDER.find((t) => t.id === n) || FILTER_TYPE_ORDER[0];
}

function modDestGroupIndex(n) {
  const fx = [
    [[272, 274], [2070, 2073]], [[276, 279], [2076, 2078]], [[281, 282], [2080, 2084]], [[284, 286], [2086, 2095]],
    [[1440, 1444], [2098, 2101]], [[1445, 1449], [2104, 2104]], [[1450, 1454], [2106, 2108]], [[1455, 1459], [2110, 2112]],
    [[1460, 1469], [2062, 2062]], [[1470, 1479], [2116, 2119]], [[1480, 1484], [0, -1]], [[2126, 2132], [0, -1]], [[2136, 2144], [0, -1]],
  ];
  if (n >= 2016 && n < 2016 + fx.length) return 100 + n - 2016;
  if (n >= 2600 && n < 2808) return 100 + Math.floor((n - 2600) / 16);
  const fxPkg = { 150: 7, 151: 7, 152: 4, 153: 4, 158: 4, 154: 5, 155: 5, 159: 5, 156: 6, 157: 6, 160: 6, 161: 0, 162: 11, 163: 8 };
  if (n >= 2150 && n <= 2163 && fxPkg[n - 2000] !== undefined) return 100 + fxPkg[n - 2000];
  if (n >= 2164 && n <= 2166) return 100 + fx.length;
  const swMod = { 270: 0, 271: 0, 275: 1, 280: 2, 283: 3, 2053: 11, 2054: 12, 2055: 11, 2056: 12 };
  if (swMod[n] !== undefined) return 100 + swMod[n];
  if (n >= 1420 && n <= 1430) return 100 + n - 1420;
  if (n >= 2000 && n <= 2012) return 100 + n - 2000;
  if (n >= 2032 && n <= 2044) return 100 + n - 2032;
  for (let m = 0; m < fx.length; m++) {
    if (fx[m].some(([a, b]) => n >= a && n <= b)) return 100 + m;
  }
  if (n === 287 || n === 1431 || (n >= 2058 && n <= 2061)) return 100 + fx.length;
  if (n === 4 || (n >= 10 && n <= 17)) return 0;
  if ((n >= 100 && n <= 159) || (n >= 3700 && n <= 3702)) return 1;
  if (n >= 160 && n <= 179) return 2;
  if (n >= 180 && n <= 199) return 3;
  if ((n >= 230 && n <= 269) || (n >= 1100 && n <= 1159)) return 4;
  if (isEnvDest(n)) return 6;
  return 5;
}

export function modDestName(id) {
  const n = Number(id) | 0;
  if (!n) return 'None';
  if (n === 4) return 'Pitch (All)';
  return PARAM_META[n] ? PARAM_META[n].name : `Param ${n}`;
}

export function formatParamValue(id, val) {
  const m = PARAM_META[id];
  const v = Number(val);
  if (!Number.isFinite(v)) return '--';
  if (!m) return v.toFixed(2);

  if (m.type === 'bool') {
    return v >= 0.5 ? 'ON' : 'OFF';
  }
  if (m.unit === 'Hz') {
    if (v >= 1000) return (v / 1000).toFixed(v >= 10000 ? 1 : 2) + ' kHz';
    return (v >= 100 ? v.toFixed(0) : v.toFixed(1)) + ' Hz';
  }
  if (m.unit === 'ms') {
    if (id >= 500 && id <= 709) {
      const k = (id - 500) % 30;
      if ((k === 11 || k === 12) && v <= 0.01) return 'Auto';
    }
    if (v >= 1000) return (v / 1000).toFixed(2) + ' s';
    return (v >= 100 ? v.toFixed(0) : v.toFixed(1)) + ' ms';
  }
  if (m.unit === 'dB') {
    if (id >= 500 && id <= 709 && (id - 500) % 30 === 9 && v <= -59.9) {
      return 'Silence';
    }
    return (v > 0 ? '+' : '') + v.toFixed(2) + ' dB';
  }
  if (m.unit === '%') {
    if (id === 407) return v.toFixed(1) + '%'; // Smoothness already 0..20
    return Math.round(v * 100) + '%';
  }
  if (m.unit === 'deg') {
    return Math.round(v * 360) + '°';
  }
  if (m.unit === 'st' || m.unit === 'oct' || m.unit === 'ct') {
    const r = m.type === 'int' ? Math.round(v) : Number(v.toFixed(1));
    return (r > 0 ? '+' : '') + r + ' ' + m.unit;
  }
  if (m.unit === 'dB/oct') {
    return Math.round(v) + ' dB/oct';
  }
  if (m.unit === 'Q') {
    return v.toFixed(2);
  }
  if (m.unit === 'BPM') {
    return v.toFixed(1) + ' BPM';
  }
  if (m.type === 'int') {
    return String(Math.round(v));
  }
  return v.toFixed(2);
}

// Shared Touch-First Rotary Knob Widget (the reference synth & Melda compatible)
// Uses pointerdown + setPointerCapture, touch-action: none, double-tap reset, Shift fine-drag,
// and glowing cyan (#2ba6e1) modulation ring!
export function createKnob(container, opts) {
  const options = opts || {};
  const min = Number.isFinite(options.min) ? options.min : 0;
  const max = Number.isFinite(options.max) ? options.max : 1;
  const isLog = !!options.log && min > 0 && max > min;
  const defaultVal = Number.isFinite(options.defaultVal)
    ? options.defaultVal
    : Number.isFinite(options.value)
      ? options.value
      : (min + max) * 0.5;
  let currentVal = Number.isFinite(options.value) ? options.value : defaultVal;
  let modDepth = Number.isFinite(options.modAmount) ? options.modAmount : 0;
  let modLiveVal = null;
  const accentColor = options.color || '#2ba6e1';
  const size = options.size || 46;
  const bipolar = min < 0 && max > 0;

  const clampVal = (v) => Math.max(min, Math.min(max, v));
  const valToNorm = (v) => {
    const cv = clampVal(v);
    if (isLog) {
      return Math.log(cv / min) / Math.log(max / min);
    }
    return (cv - min) / (max - min || 1);
  };
  const normToVal = (t) => {
    const ct = Math.max(0, Math.min(1, t));
    if (isLog) {
      return min * Math.pow(max / min, ct);
    }
    return min + ct * (max - min);
  };

  const defaultFormat = (v) => {
    if (typeof options.format === 'function') return options.format(v);
    const u = options.unit || '';
    if (u === 'Hz') return v >= 1000 ? (v / 1000).toFixed(2) + 'k' : (v >= 100 ? Math.round(v) : v.toFixed(1)) + 'Hz';
    if (u === 'ms') return v >= 1000 ? (v / 1000).toFixed(2) + 's' : Math.round(v) + 'ms';
    if (u === 'dB') return (v > 0 ? '+' : '') + v.toFixed(1) + 'dB';
    if (u === '%') return Math.round(v * 100) + '%';
    if (u === 'deg') return Math.round(v * 360) + '°';
    if (u === 'st' || u === 'ct' || u === 'oct') return (v > 0 ? '+' : '') + (Math.round(v * 10) / 10) + u;
    return Math.abs(max - min) >= 10 ? v.toFixed(1) : v.toFixed(2);
  };

  const root = document.createElement('div');
  root.className = 'knob-widget' + (options.className ? ' ' + options.className : '');
  root.style.setProperty('--knob-accent', accentColor);

  const dialWrap = document.createElement('div');
  dialWrap.className = 'knob-dial';
  dialWrap.style.width = size + 'px';
  dialWrap.style.height = size + 'px';
  dialWrap.style.touchAction = 'none';
  dialWrap.setAttribute('role', 'slider');
  dialWrap.setAttribute('aria-label', options.label || 'Knob');
  dialWrap.setAttribute('aria-valuemin', String(min));
  dialWrap.setAttribute('aria-valuemax', String(max));
  dialWrap.setAttribute('aria-valuenow', String(currentVal));
  dialWrap.tabIndex = 0;

  const svgNS = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(svgNS, 'svg');
  svg.setAttribute('viewBox', '0 0 60 60');
  svg.setAttribute('class', 'knob-svg');

  const cx = 30;
  const cy = 30;
  const rTrack = 24;
  const rMod = 27.5;
  const startDeg = 135;
  const sweepDeg = 270;

  const polar = (radius, deg) => {
    const rad = (deg * Math.PI) / 180;
    return [cx + radius * Math.cos(rad), cy + radius * Math.sin(rad)];
  };
  const arcPath = (radius, a0, a1) => {
    const diff = a1 - a0;
    if (Math.abs(diff) < 0.1) return '';
    const s = Math.min(a0, a1);
    const e = Math.max(a0, a1);
    const [x0, y0] = polar(radius, s);
    const [x1, y1] = polar(radius, e);
    const large = e - s > 180 ? 1 : 0;
    return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${radius} ${radius} 0 ${large} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  };

  const trackBg = document.createElementNS(svgNS, 'path');
  trackBg.setAttribute('d', arcPath(rTrack, startDeg, startDeg + sweepDeg));
  trackBg.setAttribute('class', 'knob-track-bg');

  const trackVal = document.createElementNS(svgNS, 'path');
  trackVal.setAttribute('class', 'knob-track-val');
  trackVal.setAttribute('stroke', accentColor);

  const modRing = document.createElementNS(svgNS, 'path');
  modRing.setAttribute('class', 'knob-mod-ring');
  modRing.setAttribute('stroke', '#2ba6e1');

  const capBg = document.createElementNS(svgNS, 'circle');
  capBg.setAttribute('cx', '30');
  capBg.setAttribute('cy', '30');
  capBg.setAttribute('r', '18');
  capBg.setAttribute('class', 'knob-cap');

  const pointer = document.createElementNS(svgNS, 'line');
  pointer.setAttribute('class', 'knob-pointer');
  pointer.setAttribute('stroke', '#eefdff');
  pointer.setAttribute('stroke-width', '2.4');
  pointer.setAttribute('stroke-linecap', 'round');

  const modDot = document.createElementNS(svgNS, 'circle');
  modDot.setAttribute('r', '2.5');
  modDot.setAttribute('fill', '#8bcaf3');
  modDot.setAttribute('class', 'knob-mod-dot');
  modDot.style.display = 'none';

  svg.appendChild(trackBg);
  svg.appendChild(trackVal);
  svg.appendChild(modRing);
  svg.appendChild(capBg);
  svg.appendChild(pointer);
  svg.appendChild(modDot);
  dialWrap.appendChild(svg);

  const labelEl = document.createElement('div');
  labelEl.className = 'knob-label';
  labelEl.textContent = options.label || '';

  const valEl = document.createElement('div');
  valEl.className = 'knob-value';

  if (options.label) root.appendChild(labelEl);
  root.appendChild(dialWrap);
  root.appendChild(valEl);

  if (container) container.appendChild(root);

  const render = () => {
    const t = valToNorm(currentVal);
    const angle = startDeg + t * sweepDeg;
    const anchorT = bipolar ? valToNorm(0) : 0;
    const anchorAngle = startDeg + anchorT * sweepDeg;
    trackVal.setAttribute('d', arcPath(rTrack, anchorAngle, angle));

    const [px0, py0] = polar(6, angle);
    const [px1, py1] = polar(16.5, angle);
    pointer.setAttribute('x1', px0.toFixed(2));
    pointer.setAttribute('y1', py0.toFixed(2));
    pointer.setAttribute('x2', px1.toFixed(2));
    pointer.setAttribute('y2', py1.toFixed(2));

    if (Math.abs(modDepth) > 0.002) {
      const mT = Math.max(0, Math.min(1, t + modDepth));
      const mAngle = startDeg + mT * sweepDeg;
      modRing.setAttribute('d', arcPath(rMod, angle, mAngle));
      modRing.style.display = '';
      if (modLiveVal !== null && Number.isFinite(modLiveVal)) {
        const lT = Math.max(0, Math.min(1, valToNorm(modLiveVal)));
        const [dx, dy] = polar(rMod, startDeg + lT * sweepDeg);
        modDot.setAttribute('cx', dx.toFixed(2));
        modDot.setAttribute('cy', dy.toFixed(2));
        modDot.style.display = '';
      } else {
        modDot.style.display = 'none';
      }
    } else {
      modRing.setAttribute('d', '');
      modRing.style.display = 'none';
      modDot.style.display = 'none';
    }

    valEl.textContent = defaultFormat(currentVal);
    dialWrap.setAttribute('aria-valuenow', String(currentVal));
  };

  let dragging = false;
  let startY = 0;
  let startX = 0;
  let startNorm = 0;
  let lastTapTime = 0;
  let pressTimer = null;
  let pressMoved = false;
  const assign = options.modAssign || null;
  const clearPress = () => {
    if (pressTimer) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
  };

  const commitValue = (nextVal, emit) => {
    const clamped = clampVal(nextVal);
    currentVal = clamped;
    render();
    if (emit && typeof options.onChange === 'function') {
      options.onChange(clamped);
    }
  };

  dialWrap.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    e.preventDefault();
    const now = performance.now();
    if (assign && typeof assign.onLongPress === 'function') {
      pressMoved = false;
      clearPress();
      pressTimer = setTimeout(() => {
        pressTimer = null;
        if (pressMoved) return;
        dragging = false;
        dialWrap.classList.remove('is-dragging');
        if (typeof options.onEnd === 'function') options.onEnd();
        assign.onLongPress(dialWrap);
      }, 520);
    }
    const resetClick = e.ctrlKey || e.metaKey || e.altKey;
    if (now - lastTapTime < 280 || resetClick) {
      lastTapTime = 0;
      clearPress();
      if (!resetClick && assign && typeof assign.onTypeValue === 'function') {
        setTimeout(() => assign.onTypeValue(), 0);
        return;
      }
      if (typeof options.onStart === 'function') options.onStart();
      commitValue(defaultVal, true);
      if (typeof options.onEnd === 'function') options.onEnd();
      return;
    }
    lastTapTime = now;
    dragging = true;
    startY = e.clientY;
    startX = e.clientX;
    startNorm = valToNorm(currentVal);
    try {
      dialWrap.setPointerCapture(e.pointerId);
    } catch (_) {
      // Ignore if pointer capture unavailable in synthetic tests
    }
    dialWrap.classList.add('is-dragging');
    if (typeof options.onStart === 'function') options.onStart();
  });

  dialWrap.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    e.preventDefault();
    const sens = e.shiftKey ? 750 : 140;
    const dy = startY - e.clientY + (e.clientX - startX);
    if (Math.abs(dy) > 6) {
      pressMoved = true;
      clearPress();
    }
    const nextT = Math.max(0, Math.min(1, startNorm + dy / sens));
    commitValue(normToVal(nextT), true);
  });

  const endDrag = (e) => {
    clearPress();
    if (!dragging) return;
    dragging = false;
    dialWrap.classList.remove('is-dragging');
    try {
      dialWrap.releasePointerCapture(e.pointerId);
    } catch (_) {
      // Ignore
    }
    if (typeof options.onEnd === 'function') options.onEnd();
  };

  dialWrap.addEventListener('pointerup', endDrag);
  dialWrap.addEventListener('pointercancel', endDrag);
  dialWrap.addEventListener('contextmenu', (e) => {
    if (assign && typeof assign.onLongPress === 'function') {
      e.preventDefault();
      assign.onLongPress(dialWrap);
    }
  });
  dialWrap.addEventListener('dblclick', (e) => {
    e.preventDefault();
    if (assign && typeof assign.onTypeValue === 'function') return;
    if (typeof options.onStart === 'function') options.onStart();
    commitValue(defaultVal, true);
    if (typeof options.onEnd === 'function') options.onEnd();
  });

  dialWrap.addEventListener('wheel', (e) => {
    e.preventDefault();
    const stepNorm = (e.shiftKey ? 0.005 : 0.03) * (e.deltaY < 0 ? 1 : -1);
    const nextT = Math.max(0, Math.min(1, valToNorm(currentVal) + stepNorm));
    commitValue(normToVal(nextT), true);
  }, { passive: false });

  dialWrap.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 0.01 : 0.05;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
      e.preventDefault();
      commitValue(normToVal(valToNorm(currentVal) + step), true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
      e.preventDefault();
      commitValue(normToVal(valToNorm(currentVal) - step), true);
    }
  });

  render();

  return {
    el: root,
    setValue(v) {
      if (Number.isFinite(v)) {
        currentVal = clampVal(v);
        render();
      }
    },
    setModulation(depth, liveVal, color) {
      const d = Number.isFinite(depth) ? depth : 0;
      const l = Number.isFinite(liveVal) ? liveVal : null;
      const c = color || '#2ba6e1';
      if (d === modDepth && l === modLiveVal && c === modRing.getAttribute('stroke')) return;
      modDepth = d;
      modLiveVal = l;
      modRing.setAttribute('stroke', c);
      render();
    },
    dial: dialWrap,
    getValue() {
      return currentVal;
    },
  };
}

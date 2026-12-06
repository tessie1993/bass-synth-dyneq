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

// Sidechain (mirrors crates/dsp/src/sidechain.rs): [field, name, min, max, default, step, unit, log, type]
export const SC_FIELD_DEFS = Object.freeze([
  [0, 'Mode', 0, 3, 0, 1, '', false, 'enum'], [1, 'Source', 0, 255, 0, 1, '', false, 'enum'],
  [2, 'Amount', -1, 1, -1, 0.01, '%', false, 'float'], [3, 'Attack', 0.1, 200, 5, 0.1, 'ms', true, 'float'],
  [4, 'Release', 5, 2000, 150, 1, 'ms', true, 'float'], [5, 'Key HP', 20, 2000, 20, 1, 'Hz', true, 'float'],
  [6, 'Key LP', 200, 20000, 20000, 1, 'Hz', true, 'float'], [7, 'Target', 0, 2, 0, 1, '', false, 'enum'],
  [8, 'Listen', 0, 1, 0, 1, '', false, 'bool'], [9, 'Key Gain', -24, 24, 0, 0.1, 'dB', false, 'float'],
  [10, 'Duration', 0, 4, 2, 1, '', false, 'enum'], [11, 'Shape', 0, 3, 0, 1, '', false, 'enum'],
  [12, 'Depth', 0, 1, 0.75, 0.005, '%', false, 'float'], [13, 'Recovery', 0.1, 1, 0.6, 0.005, '%', false, 'float'],
  [14, 'Smooth', 0, 20, 3, 0.1, 'ms', false, 'float'], [15, 'Threshold', -60, 0, -20, 0.1, 'dB', false, 'float'],
]);
export const SC_F = Object.freeze({
  MODE: 0, SRC: 1, AMOUNT: 2, ATTACK: 3, RELEASE: 4, HP: 5, LP: 6, TARGET: 7,
  LISTEN: 8, GAIN: 9, DURATION: 10, SHAPE: 11, DEPTH: 12, RECOVERY: 13, SMOOTH: 14, THRESH: 15,
});
export function scParam(m, f) {
  return 2600 + m * 16 + f;
}
export const SC_EQ_SRC = 2810;
export const SC_EQ_LISTEN = 2817;
export const SC_TELE_BASE = 864;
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

export const FX_MODULE_NAMES = Object.freeze([
  'Distortion', 'Hyper / Dimension', 'OTT', 'Delay', 'Chorus', 'Flanger', 'Phaser', 'Reverb',
  'Compressor', 'EQ', 'Freq Shifter', 'Filter', 'Utility',
]);
export const FX_SPLIT_NAMES = Object.freeze(['All', 'Highs', 'Lows', 'Mid', 'Side']);
export const ARP_MODE_NAMES = Object.freeze(['Up', 'Down', 'Up-Down', 'Random', 'As Played']);
export const ARP_RATE_NAMES = Object.freeze(['1/4', '1/8', '1/8T', '1/16', '1/16T', '1/32']);

// Extended FX params from 1440: [name, min, max, default, unit, log, modulatable]
export const FX_EXT_DEFS = Object.freeze([
  ['Chorus On', 0, 1, 0, '', false, false], ['Chorus Rate', 0.05, 8, 0.8, 'Hz', true, true], ['Chorus Depth', 0, 1, 0.4, '%', false, true], ['Chorus Mix', 0, 1, 0.4, '%', false, true], null,
  ['Flanger On', 0, 1, 0, '', false, false], ['Flanger Rate', 0.02, 5, 0.25, 'Hz', true, true], ['Flanger Depth', 0, 1, 0.6, '%', false, true], ['Flanger Feedback', -0.95, 0.95, 0.5, '%', false, true], ['Flanger Mix', 0, 1, 0.5, '%', false, true],
  ['Phaser On', 0, 1, 0, '', false, false], ['Phaser Rate', 0.02, 8, 0.4, 'Hz', true, true], ['Phaser Depth', 0, 1, 0.7, '%', false, true], ['Phaser Feedback', 0, 0.95, 0.5, '%', false, true], ['Phaser Mix', 0, 1, 0.5, '%', false, true],
  ['Reverb On', 0, 1, 0, '', false, false], ['Reverb Size', 0, 1, 0.5, '%', false, true], ['Reverb Damp', 0, 1, 0.4, '%', false, true], ['Reverb Width', 0, 1, 1, '%', false, true], ['Reverb Mix', 0, 1, 0.2, '%', false, true],
  ['Comp On', 0, 1, 0, '', false, false], ['Comp Threshold', -60, 0, -18, 'dB', false, true], ['Comp Ratio', 1, 20, 4, '', false, true], ['Comp Attack', 0.1, 200, 10, 'ms', true, true], ['Comp Release', 5, 1000, 120, 'ms', true, true],
  ['Comp Makeup', 0, 24, 0, 'dB', false, true], null, null, null, null,
  ['FX EQ On', 0, 1, 0, '', false, false], ['FX EQ Low Gain', -18, 18, 0, 'dB', false, true], ['FX EQ Low Freq', 30, 600, 120, 'Hz', true, true], ['FX EQ Mid Gain', -18, 18, 0, 'dB', false, true], ['FX EQ Mid Freq', 100, 8000, 800, 'Hz', true, true],
  ['FX EQ Mid Q', 0.3, 8, 1, '', false, true], ['FX EQ High Gain', -18, 18, 0, 'dB', false, true], ['FX EQ High Freq', 1000, 16000, 5000, 'Hz', true, true], null, null,
  ['Shifter On', 0, 1, 0, '', false, false], ['Shifter Hz', -1000, 1000, 20, 'Hz', false, true], ['Shifter Feedback', 0, 0.9, 0, '%', false, true], ['Shifter Mix', 0, 1, 0.5, '%', false, true], null,
]);
export const DEFAULT_FX_ORDER = Object.freeze([9, 8, 0, 4, 5, 6, 1, 2, 10, 3, 7, 11, 12]);

// the reference synth rack params from 2000 (mirrors FX2 in crates/dsp/src/fx.rs): [offset, name, min, max, default, unit, log, type]
export const FX2_DEFS = Object.freeze((() => {
  const d = [];
  for (let m = 0; m < 13; m++) {
    d.push([m, `${FX_MODULE_NAMES[m]} Bypass`, 0, 1, 0, '', false, 'bool']);
    d.push([16 + m, `${FX_MODULE_NAMES[m]} Level`, -24, 12, 0, 'dB', false, 'float']);
    d.push([32 + m, `${FX_MODULE_NAMES[m]} Bus`, 0, 2, 0, '', false, 'enum']);
  }
  d.push(
    [48, 'FX Slot 12', 0, 12, 11, '', false, 'enum'], [49, 'FX Slot 13', 0, 12, 12, '', false, 'enum'],
    [53, 'Filter On', 0, 1, 0, '', false, 'bool'], [54, 'Utility On', 0, 1, 0, '', false, 'bool'],
    [55, 'Filter Split', 0, 4, 0, '', false, 'enum'], [56, 'Utility Split', 0, 4, 0, '', false, 'enum'],
    [58, 'Bus 1 Send', 0, 1, 0, '%', false, 'float'], [59, 'Bus 1 Level', -24, 12, 0, 'dB', false, 'float'],
    [60, 'Bus 2 Send', 0, 1, 0, '%', false, 'float'], [61, 'Bus 2 Level', -24, 12, 0, 'dB', false, 'float'],
    [62, 'Comp Mix', 0, 1, 1, '%', false, 'float'],
    [70, 'Dist Filter', 0, 2, 0, '', false, 'enum'], [71, 'Dist Filter Type', 0, 1, 0, '%', false, 'float'],
    [72, 'Dist Filter Freq', 20, 20000, 425, 'Hz', true, 'float'], [73, 'Dist Filter Q', 0.5, 12, 1.9, '', true, 'float'],
    [76, 'Hyper Rate', 0, 1, 0.5, '%', false, 'float'], [77, 'Hyper Unison', 0, 7, 4, '', false, 'int'], [78, 'Hyper Retrig', 0, 1, 0, '', false, 'bool'],
    [80, 'Multiband X-Low', 40, 1000, 160, 'Hz', true, 'float'], [81, 'Multiband X-High', 1000, 12000, 2400, 'Hz', true, 'float'],
    [82, 'Multiband Low Gain', -12, 12, 0, 'dB', false, 'float'], [83, 'Multiband Mid Gain', -12, 12, 0, 'dB', false, 'float'], [84, 'Multiband High Gain', -12, 12, 0, 'dB', false, 'float'],
    [86, 'Delay Mode', 0, 2, 1, '', false, 'enum'], [87, 'Delay Link', 0, 1, 1, '', false, 'bool'],
    [88, 'Delay L Scale', 0.5, 2, 1, '', false, 'float'], [89, 'Delay R Scale', 0.5, 2, 0.75, '', false, 'float'],
    [90, 'Delay R Time', 20, 900, 250, 'ms', false, 'float'], [91, 'Delay BPM Sync', 0, 1, 0, '', false, 'bool'],
    [92, 'Delay L Division', 0, 5, 2, '', false, 'enum'], [93, 'Delay R Division', 0, 5, 2, '', false, 'enum'],
    [94, 'Delay Filter Freq', 40, 12000, 700, 'Hz', true, 'float'], [95, 'Delay Filter Q', 0, 1, 0.2, '%', false, 'float'],
    [98, 'Chorus Delay 1', 0.5, 30, 12, 'ms', false, 'float'], [99, 'Chorus Delay 2', 0.5, 30, 17, 'ms', false, 'float'],
    [100, 'Chorus Feedback', 0, 0.95, 0, '%', false, 'float'], [101, 'Chorus LPF', 200, 20000, 20000, 'Hz', true, 'float'],
    [104, 'Flanger Phase', 0, 1, 0.25, 'deg', false, 'float'],
    [106, 'Phaser Poles', 2, 12, 6, '', false, 'int'], [107, 'Phaser Freq', 20, 2000, 220, 'Hz', true, 'float'], [108, 'Phaser Phase', 0, 1, 0.2, 'deg', false, 'float'],
    [110, 'Reverb Lo Cut', 0, 1, 0, '%', false, 'float'], [111, 'Reverb Hi Cut', 0, 1, 0, '%', false, 'float'], [112, 'Reverb Pre-Delay', 0, 250, 0, 'ms', false, 'float'],
    [116, 'FX EQ Low Type', 0, 2, 0, '', false, 'enum'], [117, 'FX EQ Low Q', 0.3, 8, 0.707, '', true, 'float'],
    [118, 'FX EQ High Type', 0, 2, 0, '', false, 'enum'], [119, 'FX EQ High Q', 0.3, 8, 0.707, '', true, 'float'],
    [126, 'FX Filter Type', 0, 86, 0, '', false, 'enum'], [127, 'FX Filter Cutoff', 20, 20000, 1200, 'Hz', true, 'float'],
    [128, 'FX Filter Res', 0, 1, 0.2, '%', false, 'float'], [129, 'FX Filter Drive', 0, 1, 0, '%', false, 'float'],
    [130, 'FX Filter Var', 0, 1, 0, '%', false, 'float'], [132, 'FX Filter Mix', 0, 1, 1, '%', false, 'float'],
    [136, 'Utility Invert L', 0, 1, 0, '', false, 'bool'], [137, 'Utility Invert R', 0, 1, 0, '', false, 'bool'],
    [138, 'Utility LPF', 200, 20000, 20000, 'Hz', true, 'float'], [139, 'Utility HPF', 20, 2000, 20, 'Hz', true, 'float'],
    [140, 'Utility Mono Bass', 0, 1, 0, '', false, 'bool'], [141, 'Utility Mono Freq', 20, 500, 120, 'Hz', true, 'float'],
    [142, 'Utility Width', 0, 2, 1, '%', false, 'float'], [143, 'Utility Pan', -1, 1, 0, '', false, 'float'], [144, 'Utility Mix', 0, 1, 1, '%', false, 'float'],
  );
  d.push(
    [150, 'Reverb Pre-Delay Sync', 0, 1, 0, '', false, 'bool'], [151, 'Reverb Pre-Delay Division', 0, 5, 3, '', false, 'enum'],
    [152, 'Chorus Sync', 0, 1, 0, '', false, 'bool'], [153, 'Chorus Division', 0, 6, 3, '', false, 'enum'],
    [154, 'Flanger Sync', 0, 1, 0, '', false, 'bool'], [155, 'Flanger Division', 0, 6, 3, '', false, 'enum'],
    [156, 'Phaser Sync', 0, 1, 0, '', false, 'bool'], [157, 'Phaser Division', 0, 6, 3, '', false, 'enum'],
    [158, 'Chorus Swing', 0, 1, 0, '%', false, 'float'], [159, 'Flanger Swing', 0, 1, 0, '%', false, 'float'], [160, 'Phaser Swing', 0, 1, 0, '%', false, 'float'],
    [161, 'Dist Filter Key Track', 0, 1, 0, '%', false, 'float'], [162, 'FX Filter Key Track', 0, 1, 0, '%', false, 'float'],
    [163, 'Comp Mix Compensated', 0, 1, 0, '', false, 'bool'],
    [164, 'Bypass All MAIN', 0, 1, 0, '', false, 'bool'], [165, 'Bypass All BUS 1', 0, 1, 0, '', false, 'bool'], [166, 'Bypass All BUS 2', 0, 1, 0, '', false, 'bool'],
  );
  return d;
})());

// Continuous rack params (offsets from 2000) the matrix can drive, mirrors fx_mod_spec() in crates/dsp/src/fx.rs
const FX2_MOD_OFFSETS = new Set([
  16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 58, 59, 60, 61, 62, 71, 72, 73, 76, 80, 81, 82, 83, 84,
  88, 89, 90, 94, 95, 98, 99, 100, 101, 104, 107, 108, 110, 111, 112, 117, 119, 127, 128, 129, 130, 132,
  138, 139, 141, 142, 143, 144, 158, 159, 160, 161, 162,
]);

// Mirrors is_mod_dest() in crates/dsp/src/modulation.rs
const FX2_SWITCH_OFFSETS = new Set([
  0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 53, 54, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44,
  55, 56, 70, 77, 78, 86, 87, 91, 92, 93, 106, 116, 118, 126, 136, 137, 140,
  150, 151, 152, 153, 154, 155, 156, 157, 163, 164, 165, 166,
]);
// FX buttons and selectors the matrix can drive (engine: fx_switch_spec)
export function isFxSwitchDest(id) {
  const n = Number(id) | 0;
  if (n === 270 || n === 271 || n === 275 || n === 280 || n === 283) return true;
  if (n >= 1420 && n <= 1430) return true;
  if (n >= 1440 && n <= 1484) return (n - 1440) % 5 === 0 && !!FX_EXT_DEFS[n - 1440] && !FX_EXT_DEFS[n - 1440][6];
  if (n >= 2000 && n <= 2199) return FX2_SWITCH_OFFSETS.has(n - 2000);
  return false;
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

export function isModDest(id) {
  const n = Number(id) | 0;
  if (isFxSwitchDest(n) || isEqParamDest(n) || isEnvDest(n)) return true;
  if (n === 4 || n === 402 || (n >= 10 && n <= 17)) return true;
  if (n >= 3700 && n <= 3702) return true;
  if (n >= 3400 && n < 3480) return true;
  if (n >= 100 && n <= 159) return [5, 6, 8, 9, 10, 14, 16, 17, 18].includes((n - 100) % 20);
  if (n === 163 || n === 164 || n === 172 || n === 173) return true;
  if (n >= 180 && n <= 199) return (n % 10 >= 2 && n % 10 <= 6) || n % 10 === 8;
  if ((n >= 230 && n <= 269) || (n >= 1100 && n <= 1159)) return n % 10 === 3 || n % 10 >= 6;
  if (n >= 1440 && n <= 1484) return !!(FX_EXT_DEFS[n - 1440] && FX_EXT_DEFS[n - 1440][6]);
  if (n >= 270 && n <= 287) return [272, 273, 274, 276, 277, 278, 279, 281, 282, 284, 285, 286, 287].includes(n);
  if (n === 1431) return true;
  if (n >= 2000 && n <= 2199) return FX2_MOD_OFFSETS.has(n - 2000);
  if (n >= 500 && n <= 709) return [2, 3, 8].includes((n - 500) % 30);
  if (n >= 2600 && n < 2808) return [2, 3, 4, 5, 6, 9, 12, 13, 14, 15].includes((n - 2600) % 16);
  return false;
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

// Logarithmic frequency mapping matching Rust crates/dsp/src/math.rs:220-227
export function normToFreq(t) {
  const clamped = Math.max(0, Math.min(1, Number(t) || 0));
  return 20.0 * Math.pow(1000.0, clamped);
}

export function freqToNorm(hz) {
  const clamped = Math.max(20.0, Math.min(20000.0, Number(hz) || 20.0));
  return Math.log10(clamped / 20.0) / 3.0;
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

// Build authoritative PARAM_META map (0..=751)
export const PARAM_META = (function buildParamMeta() {
  const meta = {};
  const def = (id, name, min, max, dflt, step, unit, log, type) => {
    meta[id] = {
      id,
      name,
      min,
      max,
      default: dflt,
      step: step || 0,
      unit: unit || '',
      log: !!log,
      type: type || 'float',
    };
  };

  // Global 0..13
  def(0, 'Master Gain', 0, 1.5, 0.78, 0.01, '%', false, 'float');
  def(1, 'BPM', 40, 240, 128, 0.5, 'BPM', false, 'float');
  def(2, 'Mono Mode', 0, 1, 1, 1, '', false, 'bool');
  def(3, 'Glide Time', 0, 1500, 105, 1, 'ms', false, 'float');
  def(1800, 'Mod Wheel', 0, 1, 0, 0.005, '%', false, 'float');
  def(1801, 'Aftertouch', 0, 1, 0, 0.005, '%', false, 'float');
  def(1803, 'Porta Curve', -1, 1, 0.5, 0.01, '', false, 'float');
  def(1804, 'Porta Scaled', 0, 1, 0, 1, '', false, 'bool');
  def(1805, 'Note Source Follows Porta', 0, 1, 0, 1, '', false, 'bool');
  for (let e = 0; e < 4; e++) def(1806 + e, `ENV ${e + 1} Legato Inverted`, 0, 1, 0, 1, '', false, 'bool');
  def(1852, 'Disable Smoothing', 0, 1, 0, 1, '', false, 'bool');
  for (let o = 0; o < 3; o++) def(1810 + o, `OSC ${'ABC'[o]} Unison Stack`, 0, 8, 0, 1, '', false, 'enum');
  for (let s = 0; s < MOD_SLOT_COUNT; s++) def(matrixOutputParam(s), `Matrix ${s + 1} Output`, 0, 1, 1, 0.01, '%', false, 'float');
  def(2400, 'Velocity > Amp', 0, 1, 0, 0.01, '%', false, 'float');
  def(2401, 'Polyphony', 1, 16, 8, 1, '', false, 'int');
  def(2402, 'Limit Same Note Poly', 0, 1, 0, 1, '', false, 'bool');
  def(2403, 'Voice Steal Priority', 0, 4, 0, 1, '', false, 'enum');
  def(2404, 'Sub Route', 0, 5, 3, 1, '', false, 'enum');
  for (let e = 0; e < 4; e++) {
    def(2410 + e * 3, `ENV ${e + 1} Attack Curve`, -1, 1, 0, 0.01, '', false, 'float');
    def(2411 + e * 3, `ENV ${e + 1} Decay Curve`, -1, 1, 0, 0.01, '', false, 'float');
    def(2412 + e * 3, `ENV ${e + 1} Release Curve`, -1, 1, 0, 0.01, '', false, 'float');
  }
  for (let o = 0; o < 3; o++) {
    const b = 2200 + o * 12;
    const p = `OSC ${'ABC'[o]} Sample`;
    def(b, `${p} Start`, 0, 1, 0, 0.001, '%', false, 'float');
    def(b + 1, `${p} End`, 0, 1, 1, 0.001, '%', false, 'float');
    def(b + 2, `${p} Loop Mode`, 0, 4, 0, 1, '', false, 'enum');
    def(b + 3, `${p} Loop Start`, 0, 1, 0, 0.001, '%', false, 'float');
    def(b + 4, `${p} Loop End`, 0, 1, 1, 0.001, '%', false, 'float');
    def(b + 5, `${p} Reverse`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 6, `${p} Key Track`, 0, 1, 1, 1, '', false, 'bool');
    def(b + 7, `${p} Root Note`, 0, 127, 36, 1, '', false, 'int');
    def(b + 8, `${p} Tempo Sync`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 9, `${p} Source BPM`, 0, 400, 0, 0.1, 'BPM', false, 'float');
    def(b + 10, `OSC ${'ABC'[o]} Pack Wavetable`, 0, 999999, 0, 1, '', false, 'int');
    def(b + 11, `${p} Pack Item`, 0, 999999, 0, 1, '', false, 'int');
  }
  for (let o = 0; o < 3; o++) {
    const b = 2500 + o * 20;
    const p = `OSC ${'ABC'[o]}`;
    def(b, `${p} Scan`, -2, 2, 1, 0.005, 'x', false, 'float');
    def(b + 1, `${p} Unison Mode`, 0, 4, 0, 1, '', false, 'enum');
    def(b + 2, `${p} Unison Range`, 0, 48, 2, 0.1, 'st', false, 'float');
    def(b + 3, `${p} Unison WT Pos`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 4, `${p} Unison Warp 1`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 5, `${p} Unison Warp 2`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 6, `${p} Unison Start`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 7, `${p} Unison Span`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 8, `${p} Grain Density`, 0.5, 500, 30, 0.5, 'Hz', true, 'float');
    def(b + 9, `${p} Grain Length`, 2, 2000, 100, 1, 'ms', true, 'float');
    ['Offset', 'Dir', 'Pitch', 'Length', 'Pan', 'Level'].forEach((n, k) =>
      def(b + 10 + k, `${p} Grain Rand ${n}`, 0, 1, 0, 0.005, '%', false, 'float'));
    def(b + 16, `${p} Grain Window`, 0, 9, 0, 1, '', false, 'enum');
    def(b + 17, `${p} Spectral Cut`, 0, 1, 1, 0.005, '%', false, 'float');
    def(b + 18, `${p} Spectral Filter`, 0, 4, 0, 1, '', false, 'enum');
    def(b + 19, `${p} Spectral Mix`, 0, 1, 1, 0.005, '%', false, 'float');
  }
  // Mixer 2300..2345 (channel order SUB, OSC A, OSC B, OSC C, NOISE, FILTER 1, FILTER 2), matrix aux curve 2360..2391
  MIX_CHANNEL_NAMES.forEach((n, c) => {
    if (c < 5) def(2300 + c, `${n} Filter Balance`, 0, 1, 0.5, 0.01, '%', false, 'float');
    def(2310 + c * 2, `${n} Bus 1 Send`, 0, 1, 0, 0.01, '%', false, 'float');
    def(2311 + c * 2, `${n} Bus 2 Send`, 0, 1, 0, 0.01, '%', false, 'float');
  });
  def(2305, 'SUB Route', 0, 5, 0, 1, '', false, 'enum');
  for (let f = 0; f < 2; f++) {
    def(2330 + f, `Filter ${f + 1} Level`, -36, 12, 0, 0.1, 'dB', false, 'float');
    def(2332 + f, `Filter ${f + 1} Output`, 0, 2, 0, 1, '', false, 'enum');
    def(2340 + f, `Bus ${f + 1} Level`, -36, 12, 0, 0.1, 'dB', false, 'float');
    def(2342 + f, `Bus ${f + 1} Output`, 0, 1, 0, 1, '', false, 'enum');
  }
  def(2344, 'Main Level', -48, 3, 0, 0.1, 'dB', false, 'float');
  def(2345, 'Direct Level', -48, 3, 0, 0.1, 'dB', false, 'float');
  for (let s = 0; s < MOD_SLOT_COUNT; s++) def(matrixAuxCurveParam(s), `Matrix ${s + 1} Aux Curve`, -1, 1, 0, 0.01, '', false, 'float');
  def(18, 'Legato', 0, 1, 0, 1, '', false, 'bool');
  def(19, 'Porta Always', 0, 1, 1, 1, '', false, 'bool');
  def(4, 'Pitch Bend', -24, 24, 0, 0.1, 'st', false, 'float');
  def(5, 'Filter Series', 0, 1, 1, 1, '', false, 'bool');
  def(8, 'Pattern Play', 0, 1, 0, 1, '', false, 'bool');
  def(9, 'Pattern Index', 0, 4, 0, 1, '', false, 'enum');
  for (let m = 0; m < 8; m++) {
    def(10 + m, `Macro ${m + 1}`, 0, 1, 0, 0.005, '%', false, 'float');
  }

  // OSC A/B/C (100..159)
  const oscLabels = ['OSC A', 'OSC B', 'OSC C'];
  for (let i = 0; i < 3; i++) {
    const b = 100 + i * 20;
    const p = oscLabels[i];
    def(b + 0, `${p} Enabled`, 0, 1, i === 0 ? 1 : 0, 1, '', false, 'bool');
    def(b + 1, `${p} Mode`, 0, 4, 0, 1, '', false, 'enum');
    def(b + 2, `${p} Bank`, 0, 8, 0, 1, '', false, 'enum');
    def(b + 3, `${p} Octave`, -4, 4, 0, 1, 'oct', false, 'int');
    def(b + 4, `${p} Semitone`, -12, 12, 0, 1, 'st', false, 'int');
    def(b + 5, `${p} Fine`, -100, 100, 0, 1, 'ct', false, 'float');
    def(b + 6, `${p} WT Pos`, 0, 1, 0.25, 0.005, '%', false, 'float');
    def(b + 7, `${p} Unison`, 1, 16, 1, 1, '', false, 'int');
    def(b + 8, `${p} Detune`, 0, 1, 0.22, 0.005, '%', false, 'float');
    def(b + 9, `${p} Blend`, 0, 1, 0.75, 0.005, '%', false, 'float');
    def(b + 10, `${p} Spread`, 0, 1, 0.65, 0.005, '%', false, 'float');
    def(b + 11, `${p} Phase`, 0, 1, 0, 0.005, 'deg', false, 'float');
    def(b + 12, `${p} Phase Rand`, 0, 1, 0.15, 0.005, '%', false, 'float');
    def(b + 13, `${p} Warp 1 Mode`, 0, 33, 0, 1, '', false, 'enum');
    def(b + 14, `${p} Warp 1 Amt`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 15, `${p} Warp 2 Mode`, 0, 33, 0, 1, '', false, 'enum');
    def(b + 16, `${p} Warp 2 Amt`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 17, `${p} Pan`, -1, 1, 0, 0.01, '', false, 'float');
    def(b + 18, `${p} Level`, 0, 1.25, 0.8, 0.005, '%', false, 'float');
    def(b + 19, `${p} Route`, 0, 5, 0, 1, '', false, 'enum');
  }

  // Sub (160..165)
  def(160, 'Sub Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(161, 'Sub Shape', 0, 5, 0, 1, '', false, 'enum');
  def(162, 'Sub Octave', -3, 2, -1, 1, 'oct', false, 'int');
  def(163, 'Sub Level', 0, 1.25, 0.75, 0.005, '%', false, 'float');
  def(164, 'Sub Pan', -1, 1, 0, 0.01, '', false, 'float');
  def(165, 'Sub Direct Out', 0, 1, 1, 1, '', false, 'bool');

  // Noise (170..175)
  def(170, 'Noise Enabled', 0, 1, 0, 1, '', false, 'bool');
  def(171, 'Noise Type', 0, 3, 3, 1, '', false, 'enum');
  def(172, 'Noise Level', 0, 1, 0.25, 0.005, '%', false, 'float');
  def(173, 'Noise Pitch', 0, 1, 0.55, 0.005, '%', false, 'float');
  def(174, 'Noise One-Shot', 0, 1, 1, 1, '', false, 'bool');
  def(175, 'Noise Route', 0, 5, 0, 1, '', false, 'enum');

  // Filters 1 & 2 (180..199)
  for (let f = 0; f < 2; f++) {
    const b = 180 + f * 10;
    const lbl = `Filter ${f + 1}`;
    def(b + 0, `${lbl} Enabled`, 0, 1, f === 0 ? 1 : 0, 1, '', false, 'bool');
    def(b + 1, `${lbl} Type`, 0, 86, 1, 1, '', false, 'enum');
    def(b + 2, `${lbl} Cutoff`, 20, 20000, 1400, 1, 'Hz', true, 'float');
    def(b + 3, `${lbl} Res`, 0, 0.98, 0.25, 0.005, '%', false, 'float');
    def(b + 4, `${lbl} Drive`, 0, 1, 0.15, 0.005, '%', false, 'float');
    def(b + 5, `${lbl} Fat`, 0, 1, 0.2, 0.005, '%', false, 'float');
    def(b + 6, `${lbl} Mix`, 0, 1, 1.0, 0.005, '%', false, 'float');
    def(b + 7, `${lbl} Keytrack`, 0, 1, 0.25, 0.005, '%', false, 'float');
    def(b + 8, `${lbl} Pan`, 0, 1, 0.5, 0.005, '%', false, 'float');
    def(b + 9, `${lbl} Drive Clean`, 0, 1, 0, 1, '', false, 'bool');
  }

  // Envelopes 1..3 (200..224)
  for (let e = 0; e < 4; e++) {
    const b = e < 3 ? 200 + e * 10 : 290;
    const lbl = `ENV ${e + 1}`;
    def(b + 0, `${lbl} Attack`, 0.5, 5000, 4, 0.5, 'ms', true, 'float');
    def(b + 1, `${lbl} Hold`, 0, 2000, 0, 1, 'ms', false, 'float');
    def(b + 2, `${lbl} Decay`, 5, 8000, 350, 1, 'ms', true, 'float');
    def(b + 3, `${lbl} Sustain`, 0, 1, 0.72, 0.005, '%', false, 'float');
    def(b + 4, `${lbl} Release`, 5, 8000, 180, 1, 'ms', true, 'float');
    def(b + 5, `${lbl} Delay`, 0, 2000, 0, 1, 'ms', false, 'float');
    def(b + 6, `${lbl} Curve`, -1, 1, 0, 0.01, '', false, 'float');
    def(b + 7, `${lbl} Loop`, 0, 1, 0, 1, '', false, 'bool');
  }

  // LFOs 1..4 (230..267)
  for (let l = 0; l < 10; l++) {
    const b = l < 4 ? 230 + l * 10 : 1100 + (l - 4) * 10;
    const lbl = `LFO ${l + 1}`;
    def(b + 8, `${lbl} Delay`, 0, 2000, 0, 1, 'ms', false, 'float');
    def(b + 9, `${lbl} Rise`, 0, 4000, 0, 1, 'ms', false, 'float');
    for (let i = 0; i < 16; i++) {
      def(1200 + l * 16 + i, `${lbl} Point ${i + 1}`, 0, 1, 1 - i / 15, 0.01, '', false, 'float');
    }
    def(b + 0, `${lbl} Mode`, 0, 5, 0, 1, '', false, 'enum');
    def(b + 1, `${lbl} Shape`, 0, 13, 0, 1, '', false, 'enum');
    def(1360 + l * 4, `${lbl} Depth`, 0, 1, 1, 0.005, '%', false, 'float');
    def(1361 + l * 4, `${lbl} Skew`, 0, 1, 0.5, 0.005, '%', false, 'float');
    def(1362 + l * 4, `${lbl} Steps`, 0, 32, 0, 1, '', false, 'int');
    def(1363 + l * 4, `${lbl} Invert`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 2, `${lbl} Trig`, 0, 2, 1, 1, '', false, 'enum');
    def(b + 3, `${lbl} Rate`, 0.05, 1000, 2.0, 0.05, 'Hz', true, 'float');
    def(b + 4, `${lbl} BPM Sync`, 0, 1, 1, 1, '', false, 'bool');
    def(b + 5, `${lbl} Sync Div`, 0, 14, 4, 1, '', false, 'enum');
    def(1700 + l * 8, `${lbl} Direction`, 0, 2, 0, 1, '', false, 'enum');
    def(1701 + l * 8, `${lbl} Mono`, 0, 1, 0, 1, '', false, 'bool');
    def(1702 + l * 8, `${lbl} Loopback`, 0, 1, 1, 0.005, '%', false, 'float');
    def(1703 + l * 8, `${lbl} Trip/Dot`, 0, 2, 0, 1, '', false, 'enum');
    def(1704 + l * 8, `${lbl} Host`, 0, 1, 1, 1, '', false, 'bool');
    def(1705 + l * 8, `${lbl} Swing`, 0, 1, 0, 1, '', false, 'bool');
    def(1706 + l * 8, `${lbl} Phase Snap`, 0, 1, 0, 1, '', false, 'bool');
    def(1707 + l * 8, `${lbl} S&H View`, 0, 3, 3, 1, '', false, 'enum');
    for (let k = 0; k < LFO_BUSSES; k++) def(lfoBusParam(l, k), `${lbl} Bus ${k + 1}`, -1, 1, 0, 0.01, '', false, 'float');
    def(1780 + l, `${lbl} Graph`, 0, 1, 0, 1, '', false, 'bool');
    def(1790 + l, `${lbl} Rate Trip/Dot Values`, 0, 7, 0, 1, '', false, 'int');
    def(b + 6, `${lbl} Smooth`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 7, `${lbl} Phase`, 0, 1, 0, 0.005, 'deg', false, 'float');
  }

  // FX Rack (270..287)
  def(270, 'Dist Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(271, 'Dist Type', 0, 11, 0, 1, '', false, 'enum');
  def(272, 'Dist Drive', 0, 1, 0.35, 0.005, '%', false, 'float');
  def(273, 'Dist Mix', 0, 1, 0.65, 0.005, '%', false, 'float');
  def(274, 'Dist Split Hz', 20, 500, 110, 1, 'Hz', true, 'float');
  def(275, 'Hyper Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(276, 'Hyper Mix', 0, 1, 0.28, 0.005, '%', false, 'float');
  def(277, 'Hyper Detune', 0, 1, 0.35, 0.005, '%', false, 'float');
  def(278, 'Dim Size', 0, 1, 0.3, 0.005, '%', false, 'float');
  def(279, 'Dim Mix', 0, 1, 0.22, 0.005, '%', false, 'float');
  def(280, 'OTT Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(281, 'OTT Depth', 0, 1, 0.35, 0.005, '%', false, 'float');
  def(282, 'OTT Time', 0, 1, 0.35, 0.005, '%', false, 'float');
  def(283, 'Delay Enabled', 0, 1, 0, 1, '', false, 'bool');
  def(284, 'Delay Time', 20, 900, 250, 1, 'ms', false, 'float');
  def(285, 'Delay Feedback', 0, 0.85, 0.35, 0.005, '%', false, 'float');
  def(286, 'Delay Mix', 0, 1, 0.18, 0.005, '%', false, 'float');
  def(287, 'Mono Below', 20, 300, 120, 1, 'Hz', true, 'float');

  // Mod Matrix: 64 slots, 8 ids each from 800 (slots 33-64 from 3000)
  for (let s = 0; s < MOD_SLOT_COUNT; s++) {
    const b = matrixParam(s, 0);
    def(b + 0, `Matrix ${s + 1} Source`, 0, MOD_SOURCE_NAMES.length - 1, 0, 1, '', false, 'enum');
    def(b + 5, `Matrix ${s + 1} Aux`, 0, MOD_SOURCE_NAMES.length - 1, 0, 1, '', false, 'enum');
    def(b + 7, `Matrix ${s + 1} Aux Invert`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 6, `Matrix ${s + 1} Curve`, -1, 1, 0, 0.01, '', false, 'float');
    def(b + 1, `Matrix ${s + 1} Dest`, 0, 2199, 0, 1, '', false, 'int');
    def(b + 2, `Matrix ${s + 1} Amount`, -1, 1, 0, 0.01, '%', false, 'float');
    def(b + 3, `Matrix ${s + 1} Bipolar`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 4, `Matrix ${s + 1} Bypass`, 0, 1, 0, 1, '', false, 'bool');
  }

  // FX order, splitters and extended modules
  for (let i = 0; i < 11; i++) {
    def(1400 + i, `FX Slot ${i + 1}`, 0, 12, DEFAULT_FX_ORDER[i], 1, '', false, 'enum');
    def(1420 + i, `${FX_MODULE_NAMES[i]} Split`, 0, 4, 0, 1, '', false, 'enum');
  }
  def(1431, 'FX Split Freq', 40, 2000, 200, 1, 'Hz', true, 'float');
  for (let i = 0; i < FX_EXT_DEFS.length; i++) {
    const d = FX_EXT_DEFS[i];
    if (!d) continue;
    def(1440 + i, d[0], d[1], d[2], d[3], d[2] - d[1] > 50 ? 1 : 0.005, d[4], d[5], d[0].endsWith(' On') ? 'bool' : 'float');
  }
  for (let i = 0; i < FX2_DEFS.length; i++) {
    const d = FX2_DEFS[i];
    def(2000 + d[0], d[1], d[2], d[3], d[4], d[7] === 'float' ? (d[3] - d[2] > 50 ? 1 : 0.005) : 1, d[5], d[6], d[7]);
  }

  // Arpeggiator
  def(1500, 'Arp On', 0, 1, 0, 1, '', false, 'bool');
  def(1501, 'Arp Mode', 0, 4, 0, 1, '', false, 'enum');
  def(1502, 'Arp Rate', 0, 5, 3, 1, '', false, 'enum');
  def(1503, 'Arp Octaves', 1, 4, 1, 1, '', false, 'int');
  def(1504, 'Arp Gate', 0.01, 2, 1, 0.005, '%', false, 'float');
  def(1505, 'Arp Swing', 0, 0.75, 0, 0.005, '%', false, 'float');
  def(1506, 'Arp Latch', 0, 1, 0, 1, '', false, 'bool');
  def(1900, 'Arp Shape', 0, 18, 0, 1, '', false, 'enum');
  def(1901, 'Arp Rate Hz Mode', 0, 1, 0, 1, '', false, 'bool');
  def(1902, 'Arp Rate', 0, 6, 4, 1, '', false, 'enum');
  def(1903, 'Arp Rate Hz', 0.1, 50, 8, 0.01, 'Hz', true, 'float');
  def(1904, 'Arp Triplet', 0, 1, 0, 1, '', false, 'bool');
  def(1905, 'Arp Dotted', 0, 1, 0, 1, '', false, 'bool');
  def(1906, 'Arp Shift', -24, 24, 0, 1, 'st', false, 'int');
  def(1907, 'Arp Range', 0, 8, 0, 1, '', false, 'int');
  def(1908, 'Arp Range Shape', 0, 17, 0, 1, '', false, 'enum');
  def(1909, 'Arp Thru', 0, 1, 0, 1, '', false, 'bool');
  def(1910, 'Arp Offset', -16, 16, 0, 1, '', false, 'int');
  def(1911, 'Arp Repeats', 0, 16, 0, 1, '', false, 'int');
  def(1912, 'Arp Chance', 0, 1, 1, 0.005, '%', false, 'float');
  def(1913, 'Arp Chance Pre', 0, 1, 0, 1, '', false, 'bool');
  def(1914, 'Arp Retrig Launch', 0, 1, 1, 1, '', false, 'bool');
  def(1915, 'Arp Retrig Rate On', 0, 1, 0, 1, '', false, 'bool');
  def(1916, 'Arp Retrig Rate', 0, 6, 0, 1, '', false, 'enum');
  def(1917, 'Arp Retrig Note', 0, 1, 0, 1, '', false, 'bool');
  def(1918, 'Arp Retrig First', 0, 1, 1, 1, '', false, 'bool');
  def(1919, 'Arp Velocity On', 0, 1, 0, 1, '', false, 'bool');
  def(1920, 'Arp Velocity Retrig', 0, 1, 0, 1, '', false, 'bool');
  def(1921, 'Arp Velocity Decay', 0, 1, 0, 0.005, '%', false, 'float');
  def(1922, 'Arp Velocity Target', 0, 1, 0.5, 0.005, '%', false, 'float');
  def(1923, 'Arp Launch Quant', 0, 7, 1, 1, '', false, 'enum');
  def(1924, 'Arp Slot', 0, 11, 0, 1, '', false, 'int');
  def(1929, 'Clip On', 0, 1, 1, 1, '', false, 'bool');
  def(1930, 'Clip Length', 1, 64, 16, 1, '', false, 'int');
  def(1931, 'Clip KB Span', 0, 1, 0, 1, '', false, 'enum');
  def(1932, 'Clip Transpose', -24, 24, 0, 1, 'st', false, 'int');
  def(1933, 'Clip Mode', 0, 8, 0, 1, '', false, 'enum');
  def(1934, 'Clip Time', 0, 6, 2, 1, '', false, 'enum');
  def(1935, 'Clip Rate', 0, 4, 2, 1, '', false, 'enum');
  def(1936, 'Clip Launch Quant', 0, 7, 1, 1, '', false, 'enum');
  def(1937, 'Clip Retrig', 0, 1, 0, 1, '', false, 'bool');
  def(1938, 'Clip Velo Trig', 0, 1, 0, 1, '', false, 'bool');
  def(1939, 'Clip Note Gate', 0, 1, 1, 1, '', false, 'bool');
  for (let n = 0; n < 60; n++) def(1940 + n, `Clip Note ${n + 1}`, 0, 16777216, 0, 1, '', false, 'int');
  def(3500, 'Arp Lane On', 0, 1, 0, 1, '', false, 'bool');
  ['OSC A', 'OSC B', 'OSC C'].forEach((p, i) => def(3700 + i, `${p} Coarse`, -64, 64, 0, 0.01, 'st', false, 'float'));
  def(3710, 'LFO Rate Scale', 0.125, 8, 1, 0.01, 'x', true, 'float');
  def(3501, 'Arp Lane Length', 1, 32, 16, 1, '', false, 'int');
  for (let n = 0; n < 32; n++) def(3504 + n, `Arp Lane Step ${n + 1}`, 0, 262143, 0, 1, '', false, 'int');

  // Clip sequencer
  for (let st = 0; st < 32; st++) {
    def(1600 + st * 2, `Clip ${st + 1} Note`, -1, 127, -1, 1, '', false, 'int');
    def(1601 + st * 2, `Clip ${st + 1} Velocity`, 0, 1, 0.9, 0.01, '%', false, 'float');
  }
  def(1664, 'Clip Length', 1, 32, 16, 1, '', false, 'int');

  // EQ Global (400..422)
  def(400, 'EQ Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(401, 'EQ Dry/Wet', 0, 1, 1, 0.005, '%', false, 'float');
  def(402, 'EQ Shift', -24, 24, 0, 0.1, 'st', false, 'float');
  def(403, 'EQ Input Gain', -24, 24, 0, 0.1, 'dB', false, 'float');
  def(404, 'EQ Output Gain', -24, 24, 0, 0.1, 'dB', false, 'float');
  def(405, 'EQ Saturation', 0, 1, 0, 0.005, '%', false, 'float');
  def(406, 'EQ Analog', 0, 1, 0, 0.005, '%', false, 'float');
  def(407, 'EQ Smoothness', 0, 20, 5, 0.1, '%', false, 'float');
  def(408, 'EQ Nonlinear Gain', 0, 1, 0, 0.005, '%', false, 'float');
  def(409, 'EQ M/S Mode', 0, 1, 0, 1, '', false, 'bool');
  def(410, 'EQ AGC', 0, 1, 0, 1, '', false, 'bool');
  def(411, 'EQ Safety Limiter', 0, 1, 1, 1, '', false, 'bool');
  def(412, 'EQ HP Enabled', 0, 1, 1, 1, '', false, 'bool');
  def(413, 'EQ HP Freq', 16, 2000, 28, 1, 'Hz', true, 'float');
  def(414, 'EQ HP Slope', 6, 120, 12, 6, 'dB/oct', false, 'int');
  def(415, 'EQ LP Enabled', 0, 1, 0, 1, '', false, 'bool');
  def(416, 'EQ LP Freq', 200, 20000, 16000, 1, 'Hz', true, 'float');
  def(417, 'EQ LP Slope', 6, 120, 12, 6, 'dB/oct', false, 'int');
  def(418, 'Auto-Listen Active', 0, 1, 0, 1, '', false, 'bool');
  def(419, 'Auto-Listen Freq', 20, 20000, 1000, 1, 'Hz', true, 'float');
  def(420, 'Auto-Listen Q', 0.5, 16, 3, 0.1, 'Q', true, 'float');
  def(421, 'Auto-EQ Max Bands', 1, 7, 6, 1, '', false, 'int');
  def(422, 'Analyzer Paused', 0, 1, 0, 1, '', false, 'bool');

  // EQ Bands 0..6 (500..709) & Harmonics DynByFund (710..716)
  const bandDefaultFreqs = [55, 120, 260, 650, 1600, 4200, 9500];
  for (let band = 0; band < 7; band++) {
    const b = 500 + band * 30;
    const p = `Band ${band + 1}`;
    def(b + 0, `${p} Enabled`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 1, `${p} Filter Type`, 0, 13, 0, 1, '', false, 'enum');
    def(b + 2, `${p} Frequency`, 20, 20000, bandDefaultFreqs[band], 1, 'Hz', true, 'float');
    def(b + 3, `${p} Gain`, -24, 24, 0, 0.05, 'dB', false, 'float');
    def(b + 4, `${p} Q`, 0.1, 16, 1.0, 0.02, 'Q', true, 'float');
    def(b + 5, `${p} Slope`, 1, 5, 1, 1, '', false, 'int');
    def(b + 6, `${p} Channel`, 0, 2, 0, 1, '', false, 'enum');
    def(b + 7, `${p} Dyn Enabled`, 0, 1, 1, 1, '', false, 'bool');
    def(b + 8, `${p} Dynamics`, -24, 24, 0, 0.05, 'dB', false, 'float');
    def(b + 9, `${p} Threshold`, -60, 0, -24, 0.1, 'dB', false, 'float');
    def(b + 10, `${p} Level Gain`, -24, 24, 0, 0.1, 'dB', false, 'float');
    def(b + 11, `${p} Attack`, 0, 500, 0, 0.5, 'ms', false, 'float');
    def(b + 12, `${p} Release`, 0, 2000, 0, 1, 'ms', false, 'float');
    def(b + 13, `${p} Transient Mix`, 0, 1, 0, 0.005, '%', false, 'float');
    def(b + 14, `${p} RMS`, 0, 100, 0, 0.5, 'ms', false, 'float');
    def(b + 15, `${p} Peak Hold`, 0, 200, 0, 1, 'ms', false, 'float');
    def(b + 16, `${p} Det Delay`, 0, 50, 0, 0.5, 'ms', false, 'float');
    def(b + 17, `${p} Channel Link`, 0, 1, 1, 0.01, '%', false, 'float');
    def(b + 18, `${p} Det Mode`, 0, 2, 0, 1, '', false, 'enum');
    def(b + 20, `${p} Input Tap`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 21, `${p} Transfer Shape`, 0, 2, 1, 1, '', false, 'enum');
    def(b + 22, `${p} BP Enabled`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 23, `${p} BP Freq`, 20, 20000, 1000, 1, 'Hz', true, 'float');
    def(b + 24, `${p} BP Q`, 0.2, 16, 1.5, 0.05, 'Q', true, 'float');
    def(b + 25, `${p} Harm Depth`, -1, 1, 0, 0.01, '%', false, 'float');
    def(b + 26, `${p} Harm Linear`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 27, `${p} Harm Semitones`, 1, 24, 12, 0.1, 'st', false, 'float');
    def(b + 28, `${p} Harm Max Count`, 0, 6, 4, 1, '', false, 'int');
    def(b + 29, `${p} Harm Grid Mask`, 0, 63, 63, 1, '', false, 'int');
    def(710 + band, `${p} Harm Dyn By Fund`, 0, 1, 1, 1, '', false, 'bool');
  }

  // EQ Modulators 0..3 (720..751)
  for (let m = 0; m < 4; m++) {
    const b = 720 + m * 8;
    const p = `EQ Mod ${m + 1}`;
    def(b + 0, `${p} Enabled`, 0, 1, 0, 1, '', false, 'bool');
    def(b + 1, `${p} Mode`, 0, 4, 3, 1, '', false, 'enum');
    def(b + 2, `${p} Target Band`, 0, 6, 0, 1, '', false, 'int');
    def(b + 3, `${p} Target Param`, 0, 3, 0, 1, '', false, 'enum');
    def(b + 4, `${p} Rate`, 0.05, 25, 1.5, 0.05, 'Hz', true, 'float');
    def(b + 5, `${p} Depth`, -1, 1, 1, 0.01, '%', false, 'float');
    def(b + 6, `${p} Pitch Offset`, -24, 36, 0, 0.5, 'st', false, 'float');
  }

  // FX sidechain (2600..2823): 16 fields per rack module, then dynamic EQ band sources / listen
  for (let m = 0; m < 13; m++) {
    const b = 2600 + m * 16;
    const p = `${FX_MODULE_NAMES[m]} SC`;
    SC_FIELD_DEFS.forEach(([f, n, min, max, d, step, unit, log, type]) => def(b + f, `${p} ${n}`, min, max, d, step, unit, log, type));
  }
  for (let band = 0; band < 7; band++) {
    def(2810 + band, `Band ${band + 1} SC Source`, 0, 255, 0, 1, '', false, 'enum');
    def(2817 + band, `Band ${band + 1} SC Listen`, 0, 1, 0, 1, '', false, 'bool');
  }

  return Object.freeze(meta);
})();

export const MOD_DEST_IDS = Object.freeze(
  Object.keys(PARAM_META).map(Number).filter(isModDest).sort((x, y) => x - y)
);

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

// MOD_DEST_IDS grouped for menus: [[label, ids], ...], synth sections first, then the FX rack by module
export const MOD_DEST_GROUPS = Object.freeze((() => {
  const synth = ['Global & Macros', 'Oscillators', 'Sub & Noise', 'Filters', 'LFOs', 'Dynamic EQ', 'Envelopes'];
  const label = (g) => (g < 100 ? synth[g] : g - 100 < FX_MODULE_NAMES.length ? `FX · ${FX_MODULE_NAMES[g - 100]}` : 'FX · Output & Buses');
  const groups = new Map();
  MOD_DEST_IDS.forEach((id) => {
    const g = modDestGroupIndex(id);
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(id);
  });
  return [...groups.keys()].sort((x, y) => x - y).map((g) => Object.freeze([label(g), Object.freeze(groups.get(g))]));
})());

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

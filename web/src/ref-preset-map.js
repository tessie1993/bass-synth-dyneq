// Reference preset parameter tree -> our patch. Declarative tables first, the walker after them.
// The file stores only values that differ from the reference synth's defaults, so every mapped key
// carries that default and is written even when absent. Stored keys nothing consumes are reported
// as unsupported, so the report always covers the whole file.

import { isModDest, FILTER_TYPE_NAMES, PARAM_META } from './params.js';

// ---------- value transforms: (value, ctx) -> number | { v, approx } | null (unsupported) ----------
const RX = {
  id: (v) => v,
  pct: (v) => v / 100,
  bool: (v) => (v >= 0.5 ? 1 : 0),
  ms: (v) => v * 1000,
  int: (v) => Math.round(v),
  gain2: (v) => v * v, // normalised fader with gain = v^2 (0.75 = -5 dB)
  absPct: (v) => (v < 0 ? { v: -v / 100, approx: 'negative value mirrored (our control is one-sided)' } : v / 100),
  deg: (v) => (((v % 360) + 360) % 360) / 360,
};

// Normalised cutoff of the reference filters: 0.5 = 425 Hz, MIDI note 0 .. 22.05 kHz.
export function refCutoffHz(x) {
  return 8.1758 * Math.pow(22050 / 8.1758, Math.min(1, Math.max(0, x)));
}
const OUR_CUTOFF_OCT = Math.log2(20000 / 20);
const REF_CUTOFF_OCT = Math.log2(22050 / 8.1758);

function clampTo(v, lo, hi, what) {
  if (v < lo - 1e-9 || v > hi + 1e-9) return { v: Math.min(hi, Math.max(lo, v)), approx: `${what} clamped to ${lo}..${hi}` };
  return v;
}

// ---------- enum tables (easy to extend: string -> [our value, exact?]) ----------
// Filter types: [our FILTER_TYPE_NAMES index, exact?, fallback index]. The fallback (always < 28) is used
// while the engine build has fewer filter types than the preferred index needs.
export const REF_FILTER_TYPES = {
  MgL6: [20, true], MgL12: [0, true], MgL18: [21, true], MgL24: [1, true],
  L6: [22, true], L12: [2, true], L18: [23, true], L24: [3, true],
  H6: [24, true], H12: [4, true], H18: [25, true], H24: [12, true],
  B12: [5, true], BP12: [5, true], B24: [13, true], BP24: [13, true],
  N12: [6, true], N24: [26, true], P12: [7, true], P24: [27, true],
  LadderAcid: [83, true, 14], LadderMg: [76, true, 1], LadderEMS: [77, true, 1], DirtyMg: [78, true, 1], ZDF_A: [79, false, 3],
  Scream: [85, true, 19], Scream3BP: [72, false, 19],
  Combs: [59, true, 8], CombH6P: [46, false, 8], CombHL6P: [49, true, 8], FlangeHL6P: [50, true, 9],
  Phase48HL6P: [51, false, 10], LB12: [29, false, 15], LBH12: [15, true],
  Formant: [84, false, 11], RingMod: [86, false, 16], SampHold: [17, false], Exp: [81, false, 2], Wsp: [73, true, 11], ADD_BASS: [64, true, 1],
  CombL6P: [43, true, 8], FlangeL6P: [44, true, 9], PhaseL6P: [45, true, 10], CombH6P2: [46, true, 8], FlangeH6P: [47, true, 9],
  PhaseH6P: [48, true, 10], Phase48L6P: [45, false, 10], Phase48H6P: [48, false, 10],
  LH12: [28, true, 15], LP12: [30, true, 15], LN12: [31, true, 15], HB12: [32, true, 15], HP12: [33, true, 15], HN12: [34, true, 15],
  BP12x2: [35, true, 15], BN12: [36, true, 15], PP12: [37, true, 15], PN12: [38, true, 15], NN12: [39, true, 15], LPH12: [40, true, 15],
  LNH12: [41, true, 15], BPN12: [42, true, 15], LowEQ6: [52, true, 0], LowEQ12: [53, true, 0], BandEQ12: [54, true, 5],
  HighEQ6: [55, true, 4], HighEQ12: [56, true, 4], RingModx2: [57, true, 16], SampHoldNeg: [58, true, 17], Allpasses: [60, true, 10],
  Reverb: [61, true, 18], FrenchLP: [62, true, 2], GermanLP: [63, true, 3], FormantII: [65, true, 11], FormantIII: [66, true, 11],
  Bandreject: [67, true, 6], DJMixer: [74, true, 0], Diffusor: [75, true, 10], Comb2: [80, true, 8], ExpBPF: [82, true, 5],
};
// Our type names reduced to letters and digits, for keys that only differ in spelling.
const FILTER_NAME_KEYS = FILTER_TYPE_NAMES.map((n) => n.toLowerCase().replace(/[^a-z0-9]/g, ''));
export function refFilterType(s, typeCount = FILTER_TYPE_NAMES.length) {
  const hit = REF_FILTER_TYPES[s];
  if (hit && hit[0] >= typeCount) return { v: hit[2], approx: `filter type "${s}" mapped to the nearest type` };
  if (hit) return hit[1] ? hit[0] : { v: hit[0], approx: `filter type "${s}" mapped to the nearest type` };
  const str = String(s);
  const key = str.toLowerCase().replace(/[^a-z0-9]/g, '');
  const byName = key ? FILTER_NAME_KEYS.indexOf(key) : -1;
  if (byName >= 0 && byName < typeCount) return { v: byName, approx: `filter type "${str}" matched by name` };
  const slope = /24|4P/.test(str) ? 24 : /18/.test(str) ? 18 : /6/.test(str) ? 6 : 12;
  const byKind = /^H|High/i.test(str) ? { 6: 24, 12: 4, 18: 25, 24: 12 } : /^B|Band/i.test(str) ? { 6: 5, 12: 5, 18: 13, 24: 13 } : { 6: 20, 12: 0, 18: 21, 24: 1 };
  return { v: byKind[slope], approx: `unknown filter type "${str}" mapped to the nearest slope` };
}

// Warp menu strings -> WARP_MODE_NAMES index.
export const REF_WARP_MODES = {
  kNone: [0, true], kOff: [0, true], kSync: [1, true], kBendPos: [2, true], kBendNeg: [3, true], kBendPosNeg: [4, true],
  kPWM: [5, true], kASYMPos: [6, true], kASYMNeg: [7, true], kASYMPosNeg: [16, true], kFlip: [8, true], kMirror: [9, true],
  kQuantize: [10, true], kRemap3: [33, false],
  kFM_OSC: [11, false], kFM_OSC2: [11, false], kFM_NOISE: [11, false], kFM_SUB: [11, false], kFM_FILT1: [11, false],
  kFM_FILT2: [11, false], kFMP_OSC: [11, false], kFMX_OSC: [11, false],
  kPD_OSC: [12, false], kPD_NOISE: [12, false], kPD_SUB: [12, false], kPD_FILT1: [12, false], kPD_FILT2: [12, false], kSelfPD: [12, false],
  kAM_OSC: [13, false], kAM_OSC2: [13, false], kAM_NOISE: [13, false], kAM_SUB: [13, false],
  kRM_OSC: [14, false], kRM_OSC2: [14, false], kRM_NOISE: [14, false], kRM_SUB: [14, false],
  kFilterLPF: [18, true], kFilterHPF: [19, true],
  kDistTube: [20, true], kDistSoftClip: [21, true], kDistHardClip: [22, true], kDistDiode1: [23, true], kDistDiode2: [24, true],
  kDistLinFold: [25, true], kDistSinFold: [15, true], kDistZeroSquare: [26, true], kDistAsym: [27, true], kDistRectify: [28, true],
  kDistSineShaper: [29, true], kDistStompBox: [30, true], kDistTapeSat: [31, true], kDistSoftSat: [32, true],
  kEvenOdd: [17, true],
};
export const REF_UNISON_STACKS = { kNone: 0, kOctave1: 1, kOctave2: 2, kOctave3: 3, kOctaveFifth1: 4, kOctaveFifth2: 5, kOctaveFifth3: 6, kCenter12: 7, kCenter24: 8 };
export const REF_DETUNE_MODES = { kDetuneLinear: 0, kDetuneSuper: 1, kDetuneExp: 2, kDetuneInv: 3, kDetuneRandom: 4 };
export const REF_SUB_SHAPES = { kSine: 0, kTriangle: 1, kSaw: 2, kSquare: 3, kPulse: 4, kRoundRect: 5 };
export const REF_OSC_TYPES = { kOsc_WT: 0, kOsc_Wavetable: 0, kOsc_Sample: 1, kOsc_Granular: 2, kOsc_Spectral: 3, kOsc_MultiSample: 4 };
export const REF_LOOP_MODES = { kOneShot: [1, true], kForward: [2, true], kReverse: [3, true], kPingPong: [4, true], kTailed: [2, false] };
export const REF_GRAIN_WINDOWS = { kWindowHann: 0, kWindowWelch: 1, kWindowGaussian: 2, kWindowBlackmanHarris: 3, kWindowSinc: 4, kWindowTukey: 5, kWindowTriangle: 6, kWindowTrapezoid: 7 };
export const REF_LFO_TYPES = { Normal: [0, true], Lorenz: [1, true], Rossler: [2, true], RandomSH: [3, true], Path: [4, false] };
export const REF_LFO_MODES = { Free: 0, Retrig: 1, Trig: 1, Envelope: 2 };
export const REF_DIST_MODES = {
  kTube: [0, true], kSoftClip: [1, true], kHardClip: [2, true], kDiode1: [3, true], kDiode2: [3, false], kLinFold: [6, true],
  kSinFold: [4, false], kZeroSquare: [7, true], kDownsample: [8, true], kAsym: [9, true], kRectify: [10, true],
  kSineShaper: [11, true], kTapeSat: [0, false], kSoftSat: [1, false], kOverdrive: [0, false], kStompBox: [2, false],
};

// The FX filter may offer fewer types than the voice filters.
function refFxFilterType(v) {
  const max = PARAM_META[2126] ? PARAM_META[2126].max : 19;
  const r = refFilterType(v, max + 1);
  const n = typeof r === 'number' ? r : r.v;
  if (n <= max) return r;
  return { v: [0, 1, 2, 3, 4, 12, 6, 7][n - 20] ?? 0, approx: 'FX filter has fewer slopes' };
}

const enumOf = (table, what) => (v) => {
  const hit = table[v];
  if (hit === undefined) return null;
  if (Array.isArray(hit)) return hit[1] ? hit[0] : { v: hit[0], approx: `${what} "${v}" mapped to the nearest one` };
  return hit;
};
const warpEnum = enumOf(REF_WARP_MODES, 'warp mode');

// ---------- our id helpers ----------
const OSC = (o, k) => 100 + 20 * o + k;
const SMP = (o, k) => 2200 + 12 * o + k;
const PNL = (o, k) => 2500 + 20 * o + k;
const ENV = (e, k) => (e < 3 ? 200 + 10 * e : 290) + k;
const LFO = (l, k) => (l < 4 ? 230 + 10 * l : 1100 + 10 * (l - 4)) + k;
const LFOX = (l, k) => 1700 + 8 * l + k;
// 32 slots at 800+, a further 32 at 3000+ once the engine has them.
const MATRIX_SLOTS = PARAM_META[3000] ? 64 : 32;
const MTX = (s, k) => (s < 32 ? 800 + 8 * s : 3000 + 8 * (s - 32)) + k;
const MTX_AUX_CURVE = (s) => (s < 32 ? 2360 + s : 3288 + (s - 32));
const MIX_CH = [1, 2, 3, 4, 0, 5, 6]; // reference routing slot (A,B,C,Noise,Sub,F1,F2) -> our mixer channel

// ---------- per-module key tables: [refKey, ourId(index), transform, refDefault] ----------
// refDefault undefined = only written when the key is stored.
const OSC_KEYS = [
  ['kParamEnable', (o) => OSC(o, 0), RX.bool, (o) => (o === 0 ? 1 : 0)],
  ['kParamVolume', (o) => OSC(o, 18), (v) => clampTo(v * v, 0, 1.25, 'level'), 0.75],
  ['kParamPan', (o) => OSC(o, 17), RX.pct, 0],
  ['kParamOctave', (o) => OSC(o, 3), (v) => clampTo(Math.round(v), -4, 4, 'octave'), 0],
  ['kParamUnison', (o) => OSC(o, 7), (v) => clampTo(Math.round(v), 1, 16, 'unison'), 1],
  ['kParamDetune', (o) => OSC(o, 8), (v) => clampTo(v, 0, 1, 'detune'), 0.25],
  ['kParamDetuneWid', (o) => OSC(o, 9), RX.pct, 75],
  ['kParamUnisonStereo', (o) => OSC(o, 10), (v) => clampTo(v / 100, 0, 1, 'width'), 100],
  ['kParamDetuneMode', (o) => PNL(o, 1), enumOf(REF_DETUNE_MODES), 'kDetuneLinear'],
  ['kParamUnisonStack', (o) => 1810 + o, enumOf(REF_UNISON_STACKS), 'kNone'],
  ['kParamUnisonSpan', (o) => PNL(o, 7), RX.absPct, 0],
  ['kParamUnisonWarp', (o) => PNL(o, 4), RX.absPct, 0],
  ['kParamUnisonWarp2', (o) => PNL(o, 5), RX.absPct, 0],
  ['kParamRandomStart', (o) => PNL(o, 6), RX.pct, 0],
  ['kParamScanRate', (o) => PNL(o, 0), (v) => clampTo(v / 100, -2, 2, 'scan rate'), 100],
  ['kParamStart', (o) => SMP(o, 0), RX.pct, 0],
  ['kParamEnd', (o) => SMP(o, 1), RX.pct, 100],
  ['kParamLoopStart', (o) => SMP(o, 3), RX.pct, 0],
  ['kParamLoopEnd', (o) => SMP(o, 4), RX.pct, 100],
  ['kParamLoopMode', (o) => SMP(o, 2), enumOf(REF_LOOP_MODES, 'loop mode'), 'kOneShot'],
  ['kParamPitchTrack', (o) => SMP(o, 6), RX.bool, 1],
];
const WT_KEYS = [
  ['kParamWarp', (o) => OSC(o, 14), (v) => clampTo(v, 0, 1, 'warp'), 0],
  ['kParamWarp2', (o) => OSC(o, 16), (v) => clampTo(v, 0, 1, 'warp 2'), 0],
  ['kParamWarpMenu', (o) => OSC(o, 13), warpEnum, 'kNone'],
  ['kParamWarpMenu2', (o) => OSC(o, 15), warpEnum, 'kNone'],
  ['kParamInitialPhase', (o) => OSC(o, 11), RX.deg, 0],
  ['kParamRandomPhase', (o) => OSC(o, 12), RX.pct, 100],
  ['kParamUnisonWTPos', (o) => PNL(o, 3), RX.absPct, 0],
];
const GRAIN_KEYS = [
  ['kParamDensity', (o) => PNL(o, 8), (v) => clampTo(v, 0.5, 500, 'density'), undefined],
  ['kParamGrainLength', (o) => PNL(o, 9), (v) => clampTo(v * 1000, 2, 2000, 'grain length'), undefined],
  ['kParamRandomOffset', (o) => PNL(o, 10), RX.pct, 0],
  ['kParamRandomDir', (o) => PNL(o, 11), RX.pct, 0],
  ['kParamRandomGrainLength', (o) => PNL(o, 13), RX.pct, 0],
  ['kParamRandomPan', (o) => PNL(o, 14), RX.pct, 0],
  ['kParamRandomGain', (o) => PNL(o, 15), RX.pct, 0],
  ['kParamWindowShape', (o) => PNL(o, 16), enumOf(REF_GRAIN_WINDOWS), 'kWindowHann'],
];
const SPECTRAL_KEYS = [['kParamSpecFltWetDry', (o) => PNL(o, 19), RX.pct, 100]];
const SUB_KEYS = [
  ['kParamEnable', () => 160, RX.bool, 0],
  ['kParamVolume', () => 163, (v) => clampTo(v * v, 0, 1.25, 'level'), 0.75],
  ['kParamPan', () => 164, RX.pct, 0],
  ['kParamOctave', () => 162, (v) => clampTo(Math.round(v), -3, 2, 'sub octave'), 0],
];
const NOISE_KEYS = [
  ['kParamEnable', () => 170, RX.bool, 0],
  ['kParamVolume', () => 172, (v) => clampTo(v * v, 0, 1, 'level'), 0.25],
];
const FILTER_KEYS = [
  ['kParamEnable', (f) => 180 + 10 * f, RX.bool, 0],
  ['kParamType', (f) => 181 + 10 * f, (v) => refFilterType(v), 'MgL12'],
  ['kParamFreq', (f) => 182 + 10 * f, (v) => clampTo(refCutoffHz(v), 20, 20000, 'cutoff'), 0.5],
  ['kParamReso', (f) => 183 + 10 * f, (v) => clampTo(v / 100, 0, 0.98, 'resonance'), 10],
  ['kParamDrive', (f) => 184 + 10 * f, RX.pct, 0],
  ['kParamVar', (f) => 185 + 10 * f, RX.pct, 0],
  ['kParamWet', (f) => 186 + 10 * f, RX.pct, 100],
  ['kParamKeyTrack', (f) => 187 + 10 * f, RX.bool, 0],
  ['kParamLevelOut', (f) => 2330 + f, (v) => ({ v: v > 0 ? Math.max(-36, 40 * Math.log10(2 * v)) : -36, approx: 'filter level law assumed' }), 0.5],
];
// Envelopes are the reference model: seconds -> ms on the same 0..32 s range, curves 0..100 as stored.
const ENV_KEYS = [
  ['kParamAttack', (e) => ENV(e, 0), (v) => clampTo(v * 1000, 0, 32000, 'attack ms'), 0.0005],
  ['kParamHold', (e) => ENV(e, 1), (v) => clampTo(v * 1000, 0, 32000, 'hold ms'), 0],
  ['kParamDecay', (e) => ENV(e, 2), (v) => clampTo(v * 1000, 0, 32000, 'decay ms'), 1],
  ['kParamSustain', (e) => ENV(e, 3), (v) => clampTo(v, 0, 1, 'sustain'), 1],
  ['kParamRelease', (e) => ENV(e, 4), (v) => clampTo(v * 1000, 0, 32000, 'release ms'), 0.015],
  ['kParamCurve1', (e) => 2410 + 3 * e, (v) => clampTo(v, 0, 100, 'attack curve'), 50],
  ['kParamCurve2', (e) => 2411 + 3 * e, (v) => clampTo(v, 0, 100, 'decay curve'), 66.6],
  ['kParamCurve3', (e) => 2412 + 3 * e, (v) => clampTo(v, 0, 100, 'release curve'), 66.6],
  ['kParamStart', (e) => 4600 + 10 * e, (v) => clampTo(v, 0, 1, 'start level'), 0],
  ['kParamEnd', (e) => 4601 + 10 * e, (v) => clampTo(v, 0, 1, 'end level'), 0],
];
const LFO_KEYS = [
  ['kParamType', (l) => LFO(l, 0), enumOf(REF_LFO_TYPES, 'LFO type'), 'Normal'],
  ['kParamMode', (l) => LFO(l, 2), enumOf(REF_LFO_MODES), 'Retrig'],
  ['kParamSmooth', (l) => LFO(l, 6), RX.pct, 0],
  ['kParamPhase', (l) => LFO(l, 7), RX.deg, 0],
  ['kParamDelay', (l) => LFO(l, 8), (v) => clampTo(v * 1000, 0, 2000, 'LFO delay ms'), 0],
  ['kParamRise', (l) => LFO(l, 9), (v) => clampTo(v * 1000, 0, 4000, 'LFO rise ms'), 0],
  ['kParamDirection', (l) => LFOX(l, 0), (v) => clampTo(Math.round(v), 0, 2, 'direction'), 0],
  ['kParamMono', (l) => LFOX(l, 1), RX.bool, 0],
];
const GLOBAL_KEYS = [
  ['kParamMonoToggle', () => 2, RX.bool, 0],
  ['kParamLegato', () => 18, RX.bool, 0],
  ['kParamPortaAlways', () => 19, RX.bool, 0],
  ['kParamPortaScaled', () => 1804, RX.bool, 0],
  ['kParamPortamentoTime', () => 3, (v) => clampTo(v * 1000, 0, 1500, 'glide ms'), 0],
  ['kParamPolyCount', () => 2401, (v) => clampTo(Math.round(v), 1, 16, 'polyphony'), 8],
  ['kParamLimitSameNotePolyphony', () => 2402, RX.bool, 0],
  ['kParamModWheel', () => 1800, RX.pct, 0],
  // 0.5 = -9 dB (gain = v^1.5); placed so the reference default lands on our default level.
  ['kParamMasterVolume', () => 0, (v) => ({ v: Math.min(1.5, 0.78 * Math.pow(Math.max(0, v) / 0.5, 1.5)), approx: 'main level scaled to our default' }), 0.5],
];
// Keys that are UI state, compatibility flags or caches and carry no sound.
const IGNORED_KEYS = new Set([
  'kParamNoteCurveApplyTuning', 'kParamS1Compatibility', 'lfophasor', 'kUIParamMixOrGain', 'kUIParamMixOrGainDimE',
  'kUIParamMixOrGainHyper', 'presetEdited', 'selectedPreset', 'numChannels', 'numFrames', 'sampleRate', 'flex',
  'interpolateAfterLoad', 'detuneFactor', 'boundary0', 'boundary1', 'loopback0', 'loopback1', 'sourceRate',
]);

// ---------- LFO sync: stored rate = 100 * n^4, knob steps n = j/14, j = 7 is 1/4 ----------
const SYNC_BEATS = [16, 8, 4, 2, 1, 0.5, 1 / 3, 0.25, 1 / 6, 0.125, 32, 0.0625]; // our LFO_SYNC_DIV_NAMES
export function refSyncDivision(rate) {
  const j = 14 * Math.pow(Math.max(0, rate) / 100, 0.25);
  const beats = Math.pow(2, 7 - j);
  let best = 4;
  let bestErr = Infinity;
  SYNC_BEATS.forEach((b, i) => {
    if (i === 6 || i === 8) return;
    const e = Math.abs(Math.log2(b) - Math.log2(beats));
    if (e < bestErr) { bestErr = e; best = i; }
  });
  return { div: best, beats, exact: bestErr < 0.02 && Math.abs(j - Math.round(j)) < 0.02 };
}

// ---------- matrix ----------
// Source ids confirmed from saved files: 1 MW, 3 ENV2, 6-9 LFO1-4, 16 velocity, 17 note, 25-32 macros.
// The rest follow by position (2,4,5 ENV; 10-15 LFO) or by how presets use them (assumed).
export const REF_MOD_SOURCES = {
  1: [25, true], 2: [1, true], 3: [2, true], 4: [3, true], 5: [14, true],
  6: [4, true], 7: [5, true], 8: [6, true], 9: [7, true], 10: [15, true], 11: [16, true], 12: [17, true], 13: [18, true], 14: [19, true], 15: [20, true],
  16: [12, true], 17: [13, true], 18: [26, false], 21: [28, false], 22: [29, false],
  25: [8, true], 26: [9, true], 27: [10, true], 28: [11, true], 29: [21, true], 30: [22, true], 31: [23, true], 32: [24, true],
};
const lin = (id, scale = 1, note) => ({ id, scale, note });
// destModuleTypeString -> paramName -> (moduleIndex, ctx) -> { id, scale, note } | null
export const REF_MOD_DESTS = {
  Oscillator: {
    kParamVolume: (m) => (m < 3 ? lin(OSC(m, 18), 1, 'level law differs') : m === 3 ? lin(172, 1, 'level law differs') : lin(163, 1, 'level law differs')),
    kParamPan: (m) => (m < 3 ? lin(OSC(m, 17)) : m === 4 ? lin(164) : null),
    kParamFine: (m) => (m < 3 ? lin(OSC(m, 5)) : null),
    kParamCoarsePit: (m) => (m < 3 && PARAM_META[3700 + m] ? lin(3700 + m) : null),
    kParamDetune: (m) => (m < 3 ? lin(OSC(m, 8)) : null),
    kParamDetuneWid: (m) => (m < 3 ? lin(OSC(m, 9)) : null),
    kParamUnisonStereo: (m) => (m < 3 ? lin(OSC(m, 10)) : null),
  },
  WTOsc: {
    kParamTablePos: (m) => lin(OSC(m, 6)),
    kParamWarp: (m) => lin(OSC(m, 14)),
    kParamWarp2: (m) => lin(OSC(m, 16)),
  },
  GranularOsc: { kParamWarp: (m) => lin(OSC(m, 14)), kParamWarp2: (m) => lin(OSC(m, 16)) },
  SampleOsc: { kParamWarp: (m) => lin(OSC(m, 14)), kParamWarp2: (m) => lin(OSC(m, 16)) },
  SpectralOsc: { kParamWarp: (m) => lin(OSC(m, 14)), kParamWarp2: (m) => lin(OSC(m, 16)) },
  MultiSampleOsc: { kParamWarp: (m) => lin(OSC(m, 14)), kParamWarp2: (m) => lin(OSC(m, 16)) },
  VoiceFilter: {
    kParamFreq: (m) => lin(182 + 10 * m, REF_CUTOFF_OCT / OUR_CUTOFF_OCT),
    kParamReso: (m) => lin(183 + 10 * m),
    kParamDrive: (m) => lin(184 + 10 * m),
    kParamVar: (m) => lin(185 + 10 * m),
    kParamWet: (m) => lin(186 + 10 * m),
  },
  LFO: { kParamRate: (m) => lin(LFO(m, 3), 1, 'rate range differs') },
  Macro: { kParamValue: (m) => lin(10 + m) },
};
// FX matrix targets by module type -> paramName -> our id (resolved through the rack placement).
export const REF_FX_MOD_DESTS = {
  FXDistortion: { kParamDrive: 272, kParamWet: 273, kParamFreq: 2072, kParamLPHP: 2071 },
  FXHyperD: { kParamWet: 276, kParamDetune: 277, kParamDimESize: 278, kParamDimEWet: 279, kParamRate: 2076 },
  FXDelay: { kParamWet: 286, kParamFeedback: 285, kParamFreq: 2094, kParamTimeL: 284, kParamTimeR: 2090 },
  FXChorus: { kParamRate: 1441, kParamDepth: 1442, kParamWet: 1443, kParamDelay: 2098, kParamDelay2: 2099, kParamFeedback: 2100, kParamFilt: 2101 },
  FXFlanger: { kParamRate: 1446, kParamDepth: 1447, kParamFeedback: 1448, kParamWet: 1449 },
  FXPhaser: { kParamRate: 1451, kParamDepth: 1452, kParamFeedback: 1453, kParamWet: 1454, kParamFreq: 2107 },
  FXReverb: { kParamSize: 1456, kParamWidth: 1458, kParamWet: 1459, kParamPreDelay: 2112 },
  FXComp: { kParamThresh: 1461, kParamMakeup: 1465, kParamWet: 2062 },
  FXEQ: { kParamGain1: 1471, kParamFreq1: 1472, kParamGain2: 1476, kParamFreq2: 1477 },
  FXBode: { kParamShift: 1481, kParamFeedback: 1482, kParamWet: 1483 },
  FXFilter: { kParamFreq: 2127, kParamReso: 2128, kParamDrive: 2129, kParamVar: 2130, kParamWet: 2132 },
  FXUtils: { kParamLPF: 2138, kParamHPF: 2139, kParamWidth: 2142, kParamWet: 2144 },
};

// ---------- FX rack: reference module -> our module index, enable id and params ----------
const fxLevel = (m) => ['kParamLevelOut', 2016 + m, (v) => ({ v: v > 0 ? Math.max(-24, Math.min(12, 40 * Math.log10(2 * v))) : -24, approx: 'module level law assumed' }), 0.5];
const fxCut = (v) => clampTo(refCutoffHz(v), 20, 20000, 'cutoff');
export const REF_FX_MODULES = {
  FXDistortion: {
    m: 0, on: 270,
    keys: [
      ['kParamMode', 271, enumOf(REF_DIST_MODES, 'distortion mode'), 'kTube'],
      ['kParamDrive', 272, RX.pct, 25],
      ['kParamWet', 273, RX.pct, 100],
      ['kParamPrePost', 2070, (v) => clampTo(Math.round(v), 0, 2, 'filter mode'), 0],
      ['kParamLPHP', 2071, RX.pct, 0],
      ['kParamFreq', 2072, fxCut, 0.5],
      ['kParamBW', 2073, (v) => ({ v: Math.min(12, Math.max(0.5, 1 / Math.max(0.05, v))), approx: 'filter bandwidth converted to Q' }), undefined],
      fxLevel(0),
    ],
    fixed: [[274, 20]],
  },
  FXHyperD: {
    m: 1, on: 275,
    keys: [
      ['kParamWet', 276, RX.pct, 50],
      ['kParamDetune', 277, RX.pct, 25],
      ['kParamDimESize', 278, RX.pct, 50],
      ['kParamDimEWet', 279, RX.pct, 0],
      ['kParamRate', 2076, RX.pct, 50],
      ['kParamUnison', 2077, (v) => clampTo(Math.round(v), 0, 7, 'unison'), 4],
      fxLevel(1),
    ],
  },
  FXDelay: {
    m: 3, on: 283,
    keys: [
      ['kParamWet', 286, RX.pct, 25],
      ['kParamFeedback', 285, (v) => clampTo(v / 100, 0, 0.85, 'feedback'), 40],
      ['kParamMode', 2086, (v) => clampTo(Math.round(v), 0, 2, 'mode'), 0],
      ['kParamLink', 2087, RX.bool, 0],
      ['kParamOffsetL', 2088, (v) => clampTo(v, 0.5, 2, 'offset'), 1],
      ['kParamOffsetR', 2089, (v) => clampTo(v, 0.5, 2, 'offset'), 1],
      ['kParamFreq', 2094, (v) => clampTo(v, 40, 12000, 'filter Hz'), 1000],
      ['kParamBW', 2095, (v) => ({ v: Math.min(1, Math.max(0, v / 8)), approx: 'filter width converted' }), 2],
      fxLevel(3),
    ],
  },
  FXChorus: {
    m: 4, on: 1440,
    keys: [
      ['kParamRate', 1441, (v) => clampTo(v, 0.05, 8, 'rate Hz'), undefined],
      ['kParamDepth', 1442, (v) => ({ v: Math.min(1, v / 25), approx: 'depth scale assumed' }), undefined],
      ['kParamWet', 1443, RX.pct, 50],
      ['kParamDelay', 2098, (v) => clampTo(v, 0.5, 30, 'delay ms'), undefined],
      ['kParamDelay2', 2099, (v) => clampTo(v, 0.5, 30, 'delay ms'), undefined],
      ['kParamFeedback', 2100, (v) => clampTo(v / 100, 0, 0.95, 'feedback'), 0],
      ['kParamFilt', 2101, (v) => clampTo(v, 200, 20000, 'filter Hz'), 20000],
      fxLevel(4),
    ],
  },
  FXFlanger: {
    m: 5, on: 1445,
    keys: [
      ['kParamRate', 1446, (v) => clampTo(v, 0.02, 5, 'rate Hz'), undefined],
      ['kParamDepth', 1447, RX.pct, undefined],
      ['kParamFeedback', 1448, (v) => clampTo(v / 100, -0.95, 0.95, 'feedback'), undefined],
      ['kParamWet', 1449, RX.pct, 50],
      ['kParamWidth', 2104, (v) => clampTo(v / 360, 0, 1, 'phase'), undefined],
      fxLevel(5),
    ],
  },
  FXPhaser: {
    m: 6, on: 1450,
    keys: [
      ['kParamRate', 1451, (v) => clampTo(v, 0.02, 8, 'rate Hz'), undefined],
      ['kParamDepth', 1452, RX.pct, undefined],
      ['kParamFeedback', 1453, (v) => clampTo(v / 100, 0, 0.95, 'feedback'), undefined],
      ['kParamWet', 1454, RX.pct, 50],
      ['kParamNumPoles', 2106, (v) => clampTo(Math.round(v), 2, 12, 'poles'), undefined],
      ['kParamFreq', 2107, (v) => clampTo(v, 20, 2000, 'freq Hz'), undefined],
      ['kParamWidth', 2108, (v) => clampTo(v / 360, 0, 1, 'phase'), undefined],
      fxLevel(6),
    ],
  },
  FXReverb: {
    m: 7, on: 1455,
    keys: [
      ['kParamType', null, (v) => (v === 'kPlate' ? 0 : { v: 0, approx: `reverb type "${v}" played by our single reverb` }), 'kPlate'],
      ['kParamSize', 1456, RX.pct, 50],
      ['kParamWidth', 1458, RX.pct, 100],
      ['kParamWet', 1459, RX.pct, 25],
      ['kParamFreq', 2110, (v) => ({ v: Math.min(1, v / 100), approx: 'low cut scale assumed' }), 0],
      ['kParamFreqB', 2111, (v) => ({ v: Math.min(1, 1 - v / 100), approx: 'high cut scale assumed' }), 100],
      ['kParamPreDelay', 2112, (v) => clampTo(v * 1000, 0, 250, 'pre-delay ms'), 0],
      fxLevel(7),
    ],
  },
  FXEQ: {
    m: 9, on: 1470,
    keys: [
      ['kParamFreq1', 1472, (v) => clampTo(v, 30, 600, 'low Hz'), undefined],
      ['kParamGain1', 1471, (v) => clampTo(v, -18, 18, 'gain dB'), 0],
      ['kParamReso1', 2117, (v) => ({ v: Math.min(8, Math.max(0.3, 0.3 + (v / 100) * 7.7)), approx: 'Q from resonance assumed' }), undefined],
      ['kParamType1', 2116, (v) => clampTo(Math.round(v), 0, 2, 'type'), 0],
      ['kParamFreq2', 1477, (v) => clampTo(v, 1000, 16000, 'high Hz'), undefined],
      ['kParamGain2', 1476, (v) => clampTo(v, -18, 18, 'gain dB'), 0],
      ['kParamReso2', 2119, (v) => ({ v: Math.min(8, Math.max(0.3, 0.3 + (v / 100) * 7.7)), approx: 'Q from resonance assumed' }), undefined],
      ['kParamType2', 2118, (v) => clampTo(Math.round(v), 0, 2, 'type'), 0],
      fxLevel(9),
    ],
  },
  FXBode: {
    m: 10, on: 1480,
    keys: [
      ['kParamShift', 1481, (v, c) => ({ v: Math.max(-1000, Math.min(1000, (v / 100) * (c.mod.kParamRange ?? 1000))), approx: 'shift Hz from shift x range' }), 0],
      ['kParamRange', null, () => 0, undefined],
      ['kParamFeedback', 1482, (v) => clampTo(v / 100, 0, 0.9, 'feedback'), 0],
      ['kParamWet', 1483, RX.pct, 50],
      fxLevel(10),
    ],
  },
  FXFilter: {
    m: 11, on: 2053,
    keys: [
      ['kParamType', 2126, refFxFilterType, 'MgL12'],
      ['kParamFreq', 2127, fxCut, 0.5],
      ['kParamReso', 2128, RX.pct, 10],
      ['kParamDrive', 2129, RX.pct, 0],
      ['kParamVar', 2130, RX.pct, 0],
      ['kParamWet', 2132, RX.pct, 100],
      fxLevel(11),
    ],
  },
  FXUtils: {
    m: 12, on: 2054,
    keys: [
      ['kParamPolarityL', 2136, RX.bool, 0],
      ['kParamPolarityR', 2137, RX.bool, 0],
      ['kParamLPF', 2138, (v) => clampTo(v, 200, 20000, 'LPF Hz'), 20000],
      ['kParamHPF', 2139, (v) => clampTo(v, 20, 2000, 'HPF Hz'), 20],
      ['kParamLFMono', 2140, RX.bool, 0],
      ['kParamLFXover', 2141, (v) => clampTo(v, 20, 500, 'mono Hz'), 120],
      ['kParamWidth', 2142, (v) => clampTo(v / 100, 0, 2, 'width'), 100],
      ['kParamWet', 2144, RX.pct, 100],
      fxLevel(12),
    ],
  },
};
// Compressor: single band -> our compressor (8), multiband -> our OTT (2).
const COMP_SINGLE = {
  m: 8, on: 1460,
  keys: [
    ['kParamThresh', 1461, (v) => ({ v: Math.max(-60, Math.min(0, v > 0 ? 20 * Math.log10(v) : -60)), approx: 'threshold law assumed' }), undefined],
    ['kParamRatio', 1462, (v) => clampTo(v, 1, 20, 'ratio'), 4],
    ['kParamAttack', 1463, (v) => clampTo(v, 0.1, 200, 'attack ms'), undefined],
    ['kParamRelease', 1464, (v) => clampTo(v, 5, 1000, 'release ms'), undefined],
    ['kParamMakeup', 1465, (v) => clampTo(v > 0 ? 20 * Math.log10(v) : 0, 0, 24, 'makeup dB'), 1],
    ['kParamWet', 2062, RX.pct, 100],
    fxLevel(8),
  ],
};
const COMP_MULTI = {
  m: 2, on: 280,
  keys: [
    ['kParamMultiband', null, () => 0, 0],
    ['kParamWet', 281, RX.pct, 100],
    ['kParamXoverLow', 2080, (v) => clampTo(v, 40, 1000, 'low crossover'), 88.2],
    ['kParamXoverHi', 2081, (v) => clampTo(v, 1000, 12000, 'high crossover'), 2500],
    ['kParamGain0', 2084, (v) => clampTo(v, -12, 12, 'band gain'), 0],
    ['kParamGain1', 2083, (v) => clampTo(v, -12, 12, 'band gain'), 0],
    ['kParamGain2', 2082, (v) => clampTo(v, -12, 12, 'band gain'), 0],
    fxLevel(2),
  ],
};
const ALL_FX_MODULES = 13;

// ---------- the walker ----------
const OSC_NAMES = ['OSC A', 'OSC B', 'OSC C', 'NOISE', 'SUB'];
function labelFor(path) {
  const [head, ...rest] = path.split('.');
  const n = (re) => Number((head.match(re) || [])[1]);
  let mod = head;
  if (/^Oscillator\d$/.test(head)) mod = OSC_NAMES[n(/(\d)/)] || head;
  else if (/^VoiceFilter\d$/.test(head)) mod = `FILTER ${n(/(\d)/) + 1}`;
  else if (/^Env\d$/.test(head)) mod = `ENV ${n(/(\d)/) + 1}`;
  else if (/^LFO\d+$/.test(head)) mod = `LFO ${n(/(\d+)/) + 1}`;
  else if (/^ModSlot\d+$/.test(head)) mod = `MATRIX ${n(/(\d+)/) + 1}`;
  else if (/^Macro\d$/.test(head)) mod = `MACRO ${n(/(\d)/) + 1}`;
  else if (/^RoutingSlot\d$/.test(head)) mod = `MIX ${['OSC A', 'OSC B', 'OSC C', 'NOISE', 'SUB', 'FILTER 1', 'FILTER 2'][n(/(\d)/)] || head}`;
  else if (head === 'Global0') mod = 'GLOBAL';
  else if (/^FXRack\d$/.test(head)) mod = ['FX MAIN', 'FX BUS 1', 'FX BUS 2'][n(/(\d)/)] || 'FX';
  const tail = rest.filter((p) => !/^(plainParams|WTOsc\d|NoiseOsc\d|SubOsc\d)$/.test(p)).map((p) => p.replace(/^kParam/, '').replace(/^FX/, ''));
  return [mod, ...tail].join(' · ');
}
// Report keys aggregate over indices: Oscillator1.WTOsc1.kParamWarp -> Oscillator#.WTOsc#.kParamWarp
export function refReportKey(path) {
  return path.replace(/\d+/g, '#');
}

function makeCtx() {
  const params = new Map();
  const report = { applied: 0, approximated: [], unsupported: [] };
  const ctx = {
    params,
    report,
    graphs: [],
    wavetables: [],
    samples: [],
    macroNames: [],
    set(id, v) {
      if (id == null || !Number.isFinite(v)) return;
      params.set(id, v);
    },
    applied() { report.applied++; },
    approx(path, note) {
      report.applied++;
      report.approximated.push({ key: refReportKey(path), label: labelFor(path), note });
    },
    unsupported(path, note) {
      report.unsupported.push({ key: refReportKey(path), label: labelFor(path), note });
    },
  };
  return ctx;
}

const isObj = (v) => v && typeof v === 'object' && !Array.isArray(v) && !ArrayBuffer.isView(v);
const plain = (mod) => (isObj(mod) && isObj(mod.plainParams) ? mod.plainParams : {});

// Applies one key table to a module's plainParams; returns the set of consumed keys.
function applyKeys(ctx, path, pp, table, index, extra = {}) {
  const used = new Set();
  for (const [key, idFn, fx, defFn] of table) {
    const id = typeof idFn === 'function' ? idFn(index) : idFn;
    const stored = Object.prototype.hasOwnProperty.call(pp, key);
    const def = typeof defFn === 'function' ? defFn(index) : defFn;
    if (!stored && def === undefined) continue;
    const raw = stored ? pp[key] : def;
    used.add(key);
    let r;
    try {
      r = fx(raw, { mod: pp, ...extra });
    } catch (_) {
      r = null;
    }
    const kpath = `${path}.${key}`;
    if (r == null) {
      if (stored) ctx.unsupported(kpath, `value ${fmtVal(raw)} has no equivalent`);
      continue;
    }
    const v = typeof r === 'object' ? r.v : r;
    if (id != null) ctx.set(id, v);
    if (!stored) continue;
    if (typeof r === 'object' && r.approx) ctx.approx(kpath, r.approx);
    else ctx.applied();
  }
  return used;
}

function fmtVal(v) {
  if (typeof v === 'number') return String(Math.round(v * 1000) / 1000);
  if (typeof v === 'string') return `"${v.slice(0, 40)}"`;
  return typeof v;
}

// Every stored plainParams key not consumed becomes an unsupported entry.
function leftovers(ctx, path, pp, used, note = 'no equivalent control') {
  for (const k of Object.keys(pp)) {
    if (used.has(k) || IGNORED_KEYS.has(k) || k.startsWith('kUIParam')) continue;
    ctx.unsupported(`${path}.${k}`, `${note} (${fmtVal(pp[k])})`);
  }
}

// Reference wavetable names -> our factory banks (WT_BANK_NAMES). Matched by keywords, first hit wins.
export const REF_WAVETABLE_BANKS = [
  [/default shapes|basic|sine|saw|square|tri/i, 0],
  [/sub|808|kick/i, 6],
  [/acid|303/i, 5],
  [/reese|detun|supersaw|unison/i, 3],
  [/fm|dx|bell|metal/i, 4],
  [/growl|vowel|talk|formant|monster/i, 2],
  [/digital|harsh|noise|glitch|bit/i, 7],
  [/analog|at |mg|moog|juno|jx|solina|brass|string|organ/i, 1],
];
function factoryBank(name) {
  for (const [re, bank] of REF_WAVETABLE_BANKS) if (re.test(name)) return bank;
  return 1;
}

// 16 x 1024 table (our content slot format) from frames of `frameLen` samples.
export function refResampleWavetable(src, frameLen = 2048) {
  const frames = Math.max(1, Math.floor(src.length / frameLen));
  const out = new Float32Array(16 * 1024);
  for (let f = 0; f < 16; f++) {
    const at = frames === 1 ? 0 : (f * (frames - 1)) / 15;
    const a = Math.floor(at);
    const b = Math.min(frames - 1, a + 1);
    const mix = at - a;
    for (let i = 0; i < 1024; i++) {
      const x = (i * frameLen) / 1024;
      const i0 = Math.floor(x);
      const t = x - i0;
      const i1 = (i0 + 1) % frameLen;
      const va = src[a * frameLen + i0] + (src[a * frameLen + i1] - src[a * frameLen + i0]) * t;
      const vb = src[b * frameLen + i0] + (src[b * frameLen + i1] - src[b * frameLen + i0]) * t;
      const v = va + (vb - va) * mix;
      out[f * 1024 + i] = Number.isFinite(v) ? Math.max(-1, Math.min(1, v)) : 0;
    }
  }
  return out;
}

function mixdown(data) {
  if (!Array.isArray(data) || !data.length) return null;
  const chans = data.filter((c) => c && typeof c.length === 'number' && c.length > 0);
  if (!chans.length) return null;
  const n = Math.min(...chans.map((c) => c.length));
  const out = new Float32Array(n);
  for (const c of chans) for (let i = 0; i < n; i++) out[i] += (Number(c[i]) || 0) / chans.length;
  return out;
}

function mapOscillator(ctx, data, o) {
  const path = `Oscillator${o}`;
  const mod = isObj(data[path]) ? data[path] : {};
  const pp = plain(mod);
  const used = applyKeys(ctx, path, pp, OSC_KEYS, o);
  // Pitch: integer semitones + fine cents, the continuous coarse pitch folded into both.
  const semi = Number(pp.kParamPitch) || 0;
  let coarse = Number(pp.kParamCoarsePit) || 0;
  const fine = Number(pp.kParamFine) || 0;
  if (o < 3 && PARAM_META[3700 + o]) {
    ctx.set(3700 + o, Math.max(-64, Math.min(64, coarse)));
    coarse = 0;
  }
  const total = semi + coarse + fine / 100;
  const st = Math.max(-12, Math.min(12, Math.round(total)));
  const cents = Math.max(-100, Math.min(100, (total - st) * 100));
  ctx.set(OSC(o, 4), st);
  ctx.set(OSC(o, 5), cents);
  for (const k of ['kParamPitch', 'kParamFine', 'kParamCoarsePit']) {
    if (k in pp) {
      used.add(k);
      if (Math.abs(total - st - cents / 100) > 1e-3) ctx.approx(`${path}.${k}`, 'pitch beyond ±12 semitones clamped');
      else ctx.applied();
    }
  }
  const typeStr = pp.kParamType;
  used.add('kParamType');
  let type = typeStr === undefined ? 0 : REF_OSC_TYPES[typeStr];
  if (type === undefined) {
    ctx.unsupported(`${path}.kParamType`, `oscillator type ${fmtVal(typeStr)}`);
    type = 0;
  }
  const subName = ['WTOsc', 'SampleOsc', 'GranularOsc', 'SpectralOsc', 'MultiSampleOsc'][type];
  const sub = isObj(mod[subName + o]) ? mod[subName + o] : {};
  const spath = `${path}.${subName}${o}`;
  const spp = plain(sub);
  let mode = type;
  let subUsed;
  if (type === 0) {
    subUsed = applyKeys(ctx, spath, spp, WT_KEYS, o);
    const frames = Math.max(1, Math.round((Number(sub.numFrames) || 2048) / 2048));
    const pos = 'kParamTablePos' in spp ? Number(spp.kParamTablePos) : 1;
    ctx.set(OSC(o, 6), Math.max(0, Math.min(1, (pos - 1) / Math.max(1, frames - 1))));
    if ('kParamTablePos' in spp) { subUsed.add('kParamTablePos'); ctx.applied(); }
    const name = String(sub.tableDisplayName || sub.relativePathToWT || '');
    const embedded = sub.embeddedWTData;
    if (embedded && typeof embedded.length === 'number' && embedded.length >= 256) {
      const frameLen = embedded.length % 2048 === 0 ? 2048 : embedded.length;
      ctx.wavetables.push({ osc: o, pcm: refResampleWavetable(embedded, frameLen), name: name || 'Embedded', frames: Math.floor(embedded.length / frameLen) });
      ctx.set(OSC(o, 2), 9 + o);
      ctx.set(SMP(o, 10), 0);
      if (Math.floor(embedded.length / frameLen) > 16) ctx.approx(`${spath}.embeddedWTData`, `embedded table resampled from ${Math.floor(embedded.length / frameLen)} to 16 frames`);
      else ctx.applied();
    } else if (sub.relativePathToWT || sub.tableDisplayName) {
      const bank = factoryBank(name.split('/').pop());
      ctx.set(OSC(o, 2), bank);
      ctx.approx(`${spath}.relativePathToWT`, `table "${name.split('/').pop().replace(/\.wav$/i, '')}" is not bundled; closest built-in table used`);
    } else {
      ctx.set(OSC(o, 2), 0);
    }
  } else {
    subUsed = applyKeys(ctx, spath, spp, WT_KEYS.filter((r) => /Warp/.test(r[0])), o);
    if (type === 2) for (const k of applyKeys(ctx, spath, spp, GRAIN_KEYS, o)) subUsed.add(k);
    if (type === 3) for (const k of applyKeys(ctx, spath, spp, SPECTRAL_KEYS, o)) subUsed.add(k);
    const ea = isObj(sub.embedded_audio) ? sub.embedded_audio : null;
    const pcm = ea && type !== 4 ? mixdown(ea.data) : null;
    if (pcm && pcm.length > 16) {
      ctx.samples.push({ osc: o, pcm, sampleRate: Number(ea.sampleRate) || Number(sub.sampleRate) || 44100, name: String(ea.table_name || 'Embedded') });
      ctx.set(OSC(o, 2), 4 + o);
      ctx.set(SMP(o, 11), 0);
      if ('baseNote' in sub) ctx.set(SMP(o, 7), Math.max(0, Math.min(127, Math.round(Number(sub.baseNote) || 60))));
      ctx.approx(`${spath}.embedded_audio`, 'embedded sample loaded into the user sample slot (long samples are cut)');
    } else {
      // No audio we can play: a plain saw table keeps the oscillator audible.
      mode = 0;
      ctx.set(OSC(o, 2), 0);
      ctx.set(OSC(o, 6), 0.66);
      const what = type === 4 ? 'multisample instrument' : `sample "${String(sub.samplePathRelative || sub.samplePath || '').split('/').pop()}"`;
      ctx.unsupported(`${spath}.source`, `${what} is not available; plays a built-in wavetable instead`);
    }
    for (const k of ['embedded_audio', 'embedded_sfz', 'files', 'samplePath', 'samplePathRelative', 'sfzPathRelative', 'baseNote', 'baseDetune', 'filterTableRelativePath', 'filterTableNumFrames', 'filterTableNumChannels', 'filterTableSampleRate']) subUsed.add(k);
  }
  ctx.set(OSC(o, 1), mode);
  leftovers(ctx, path, pp, used);
  leftovers(ctx, spath, spp, subUsed);
  // Engines that are stored but not selected carry no sound: only report their warps if moved.
}

function mapNoise(ctx, data) {
  const mod = isObj(data.Oscillator3) ? data.Oscillator3 : {};
  const pp = plain(mod);
  const used = applyKeys(ctx, 'Oscillator3', pp, NOISE_KEYS, 0);
  const n = isObj(mod.NoiseOsc3) ? mod.NoiseOsc3 : {};
  const npp = plain(n);
  const nUsed = new Set();
  const typeName = String(npp.kParamNoiseType || '');
  const file = String(n.relativePathToNoiseSample || n.pathToNoiseSample || '').split('/').pop();
  let type = 0;
  let exact = false;
  if (/pink/i.test(typeName || file)) { type = 1; exact = !!typeName; }
  else if (/white/i.test(typeName || file)) { type = 0; exact = !!typeName; }
  else if (/crackle|vinyl|geiger|rain|hum/i.test(typeName || file)) type = 2;
  ctx.set(171, type);
  if (typeName) { nUsed.add('kParamNoiseType'); }
  if (file || typeName) {
    if (exact) ctx.applied();
    else ctx.approx('Oscillator3.NoiseOsc3.noiseSample', `noise "${(file || typeName).replace(/\.(wav|flac)$/i, '')}" replaced by our ${['white', 'pink', 'crackle'][type]} noise`);
  }
  if ('kParamOneShot' in npp) { nUsed.add('kParamOneShot'); ctx.set(174, npp.kParamOneShot >= 0.5 ? 1 : 0); ctx.applied(); } else ctx.set(174, 0);
  for (const k of ['kParamRandomPhase', 'kParamInitialPhase']) if (k in npp) { nUsed.add(k); ctx.approx(`Oscillator3.NoiseOsc3.${k}`, 'noise start phase is not adjustable here'); }
  leftovers(ctx, 'Oscillator3', pp, used);
  leftovers(ctx, 'Oscillator3.NoiseOsc3', npp, nUsed);
}

function mapSub(ctx, data) {
  const mod = isObj(data.Oscillator4) ? data.Oscillator4 : {};
  const pp = plain(mod);
  const used = applyKeys(ctx, 'Oscillator4', pp, SUB_KEYS, 0);
  const spp = plain(mod.SubOsc4);
  const shape = spp.kParamShape;
  ctx.set(161, shape === undefined ? 0 : REF_SUB_SHAPES[shape] ?? 0);
  const sUsed = new Set(['kParamShape']);
  if (shape !== undefined) {
    if (REF_SUB_SHAPES[shape] === undefined) ctx.unsupported('Oscillator4.SubOsc4.kParamShape', `shape ${fmtVal(shape)}`);
    else ctx.applied();
  }
  leftovers(ctx, 'Oscillator4', pp, used);
  leftovers(ctx, 'Oscillator4.SubOsc4', spp, sUsed);
}

function mapRouting(ctx, data) {
  const ROUTE_DEFAULT = ['kRoutingDestFilter', 'kRoutingDestMain', 'kRoutingDestMain', 'kRoutingDestMain', 'kRoutingDestMain', 'kRoutingDestMain', 'kRoutingDestMain'];
  ctx.set(165, 0);
  for (let s = 0; s < 7; s++) {
    const path = `RoutingSlot${s}`;
    const pp = plain(data[path]);
    const used = new Set(['kParamRoutingDest', 'kParamFilterBalance', 'kParamFXBus1Level', 'kParamFXBus2Level']);
    const dest = pp.kParamRoutingDest ?? ROUTE_DEFAULT[s];
    const bal = Number(pp.kParamFilterBalance ?? -100);
    const ch = MIX_CH[s];
    if (s < 5) {
      let route;
      if (dest === 'kRoutingDestFilter') route = bal <= -99.5 ? 0 : bal >= 99.5 ? 1 : 2;
      else if (dest === 'kRoutingDestMain' || dest === 'kRoutingDestMaster') route = 3;
      else if (dest === 'kRoutingDestDirect') route = 4;
      else if (dest === 'kRoutingDestNone') route = 5;
      const id = s < 3 ? OSC(s, 19) : s === 3 ? 175 : 2305;
      if (route === undefined) {
        ctx.unsupported(`${path}.kParamRoutingDest`, `destination ${fmtVal(dest)}`);
      } else {
        ctx.set(id, route);
        if (s === 4) ctx.set(2404, route);
        ctx.set(2300 + ch, Math.max(0, Math.min(1, (bal + 100) / 200)));
        if ('kParamRoutingDest' in pp) ctx.applied();
        if ('kParamFilterBalance' in pp) ctx.applied();
      }
    } else {
      const out = dest === 'kRoutingDestDirect' ? 1 : dest === 'kRoutingDestNone' ? 2 : 0;
      ctx.set(2332 + (s - 5), out);
      if (s === 5) ctx.set(5, dest === 'kRoutingDestFilter' ? 1 : 0);
      if ('kParamRoutingDest' in pp) {
        if (s === 6 && dest === 'kRoutingDestFilter') ctx.unsupported(`${path}.kParamRoutingDest`, 'filter 2 into filter 1');
        else ctx.applied();
      }
      if ('kParamFilterBalance' in pp) ctx.unsupported(`${path}.kParamFilterBalance`, 'filter outputs have no balance here');
    }
    for (const b of [1, 2]) {
      const k = `kParamFXBus${b}Level`;
      ctx.set(2310 + 2 * ch + (b - 1), Math.max(0, Math.min(1, Number(pp[k] ?? 0) / 100)));
      if (k in pp) ctx.applied();
    }
    leftovers(ctx, path, pp, used);
  }
}

function mapFilters(ctx, data) {
  for (let f = 0; f < 2; f++) {
    const path = `VoiceFilter${f}`;
    const pp = plain(data[path]);
    const used = applyKeys(ctx, path, pp, FILTER_KEYS, f);
    leftovers(ctx, path, pp, used);
  }
}

function mapEnvs(ctx, data) {
  for (let e = 0; e < 4; e++) {
    const path = `Env${e}`;
    const pp = plain(data[path]);
    const used = applyKeys(ctx, path, pp, ENV_KEYS, e);
    leftovers(ctx, path, pp, used);
  }
}

// Reference curve (x, y-from-top, bend 0..1 with 0.5 straight; numPoints + 1 entries) -> our graph points.
export function refCurveToPoints(cd) {
  if (!isObj(cd)) return null;
  const xs = cd.xVals;
  const ys = cd.yVals;
  const cs = cd.curveVals;
  if (!xs || !ys || typeof xs.length !== 'number' || xs.length < 2 || ys.length < xs.length) return null;
  const n = Math.min(64, xs.length);
  const pts = [];
  let bent = false;
  for (let i = 0; i < n; i++) {
    const x = Math.max(0, Math.min(1, Number(xs[i]) || 0));
    const y = Math.max(0, Math.min(1, 1 - (Number(ys[i]) || 0)));
    const cv = cs && cs.length > i ? Number(cs[i]) : 0.5;
    const c = Number.isFinite(cv) ? Math.max(-1, Math.min(1, (cv - 0.5) * 2)) : 0;
    if (Math.abs(c) > 1e-3) bent = true;
    pts.push({ x: pts.length ? Math.max(x, pts[pts.length - 1].x) : x, y, c });
  }
  pts[0].x = 0;
  pts[pts.length - 1].x = 1;
  return { points: pts, bent, truncated: xs.length > 64 };
}

function mapLfos(ctx, data) {
  for (let l = 0; l < 10; l++) {
    const path = `LFO${l}`;
    const mod = isObj(data[path]) ? data[path] : {};
    const pp = plain(mod);
    const used = applyKeys(ctx, path, pp, LFO_KEYS, l);
    // Rate: synced by default; synced values sit on a 15-step knob (see refSyncDivision).
    const sync = Number(pp.kParamBeatSync ?? 1) >= 0.5;
    const rate = Number(pp.kParamRate ?? 6.25);
    const trip = Number(pp.kParamTriplets ?? 0) >= 0.5;
    const dot = Number(pp.kParamDotted ?? 0) >= 0.5;
    const x10 = Number(pp.kParamRate10x ?? 0) >= 0.5;
    for (const k of ['kParamBeatSync', 'kParamRate', 'kParamTriplets', 'kParamDotted', 'kParamRate10x']) used.add(k);
    ctx.set(LFO(l, 4), sync ? 1 : 0);
    ctx.set(LFOX(l, 3), trip ? 1 : dot ? 2 : 0);
    if (sync) {
      const d = refSyncDivision(rate);
      ctx.set(LFO(l, 5), d.div);
      if ('kParamRate' in pp) {
        if (d.exact) ctx.approx(`${path}.kParamRate`, 'synced division inferred from the knob position');
        else ctx.approx(`${path}.kParamRate`, `synced rate between divisions; nearest division used`);
      }
    } else {
      const hz = rate * (x10 ? 10 : 1);
      ctx.set(LFO(l, 3), Math.max(0.05, Math.min(1000, hz)));
      if ('kParamRate' in pp) {
        if (hz < 0.05) ctx.approx(`${path}.kParamRate`, 'rate below 0.05 Hz raised to 0.05 Hz');
        else ctx.applied();
      }
    }
    for (const k of ['kParamBeatSync', 'kParamTriplets', 'kParamDotted', 'kParamRate10x']) if (k in pp) ctx.applied();
    // Shape
    const g = refCurveToPoints(mod.curveData);
    if (g) {
      ctx.graphs.push({ lfo: l, points: g.points });
      ctx.set(1780 + l, 1);
      if (g.bent || g.truncated) ctx.approx(`${path}.curveData`, g.truncated ? 'shape cut to 64 points' : 'segment curvature approximated');
      else ctx.applied();
    } else {
      ctx.set(1780 + l, 0);
    }
    if (isObj(mod.curveData) && Number.isFinite(Number(mod.curveData.loopbackPointNum))) {
      ctx.unsupported(`${path}.loopbackPointNum`, 'envelope-mode loopback point');
    }
    if (isObj(mod.pathData) && Object.keys(mod.pathData).length) ctx.unsupported(`${path}.pathData`, 'path LFO trajectory');
    leftovers(ctx, path, pp, used);
  }
}

function mapMacros(ctx, data) {
  for (let m = 0; m < 8; m++) {
    const path = `Macro${m}`;
    const mod = isObj(data[path]) ? data[path] : {};
    const pp = plain(mod);
    const v = Number(pp.kParamValue ?? 0);
    ctx.set(10 + m, Math.max(0, Math.min(1, v / 100)));
    if ('kParamValue' in pp) ctx.applied();
    const name = typeof mod.name === 'string' ? mod.name.trim() : '';
    ctx.macroNames.push(name);
    leftovers(ctx, path, pp, new Set(['kParamValue']));
  }
}

function mapGlobal(ctx, data) {
  const pp = plain(data.Global0);
  const used = applyKeys(ctx, 'Global0', pp, GLOBAL_KEYS, 0);
  leftovers(ctx, 'Global0', pp, used);
}

// FX: returns rack placement [{rack, pos, type, m}] for matrix destinations.
function mapFx(ctx, data) {
  const placed = [];
  const order = [];
  const taken = new Set();
  for (let r = 0; r < 3; r++) {
    const rack = isObj(data[`FXRack${r}`]) ? data[`FXRack${r}`] : {};
    const list = Array.isArray(rack.FX) ? rack.FX : [];
    list.forEach((entry, pos) => {
      if (!isObj(entry)) return;
      const typeKey = Object.keys(entry).find((k) => k.startsWith('FX') && isObj(entry[k]));
      const path = `FXRack${r}.${typeKey || 'FX'}`;
      if (!typeKey) { ctx.unsupported(path, `effect type ${fmtVal(entry.type)}`); return; }
      const pp = plain(entry[typeKey]);
      let spec = REF_FX_MODULES[typeKey];
      if (typeKey === 'FXComp') spec = Number(pp.kParamMultiband) >= 0.5 ? COMP_MULTI : COMP_SINGLE;
      if (!spec) { ctx.unsupported(path, 'effect not available'); return; }
      if (taken.has(spec.m)) { ctx.unsupported(path, 'second instance of this effect (one per rack here)'); return; }
      taken.add(spec.m);
      placed.push({ rack: r, pos, type: typeKey, m: spec.m });
      order.push(spec.m);
      const used = applyKeys(ctx, path, pp, spec.keys.map(([k, id, fx, def]) => [k, id, fx, def]), 0);
      ctx.set(spec.on, 1);
      for (const [id, v] of spec.fixed || []) ctx.set(id, v);
      const enabled = pp.kParamEnable;
      used.add('kParamEnable');
      ctx.set(2000 + spec.m, enabled !== undefined && Number(enabled) < 0.5 ? 1 : 0);
      ctx.set(2032 + spec.m, r);
      ctx.applied();
      leftovers(ctx, path, pp, used);
    });
  }
  // Modules not in the file are switched off and queued after the used ones.
  const OFF = { 0: 270, 1: 275, 2: 280, 3: 283, 4: 1440, 5: 1445, 6: 1450, 7: 1455, 8: 1460, 9: 1470, 10: 1480, 11: 2053, 12: 2054 };
  for (let m = 0; m < ALL_FX_MODULES; m++) {
    if (!taken.has(m)) { ctx.set(OFF[m], 0); ctx.set(2000 + m, 0); ctx.set(2032 + m, 0); }
  }
  const full = order.concat([...Array(ALL_FX_MODULES).keys()].filter((m) => !taken.has(m)));
  full.forEach((m, i) => ctx.set(i < 11 ? 1400 + i : 2048 + (i - 11), m));
  const gp = plain(data.Global0);
  for (const b of [1, 2]) {
    const k = `kParamFXBus${b}Vol`;
    if (k in gp) {
      const v = Number(gp[k]);
      ctx.set(2340 + (b - 1), v > 0 ? Math.max(-36, Math.min(12, 40 * Math.log10(2 * v))) : -36);
      ctx.approx(`Global0.${k}`, 'bus level law assumed');
    }
  }
  return placed;
}

function mapMatrix(ctx, data, placed) {
  let slot = 0;
  for (let s = 0; s < 64; s++) {
    const path = `ModSlot${s}`;
    const row = data[path];
    if (!isObj(row) || !Array.isArray(row.source)) continue;
    const pp = plain(row);
    const [srcId, auxId] = row.source;
    if (!srcId) continue;
    const src = REF_MOD_SOURCES[srcId];
    const label = `${row.destModuleTypeString || '?'}.${row.destModuleParamName || '?'}`;
    if (!src) { ctx.unsupported(`${path}.source`, `mod source #${srcId} → ${label}`); continue; }
    let dest = null;
    const type = row.destModuleTypeString;
    const pname = row.destModuleParamName;
    const mi = Number(row.destModuleID) || 0;
    if (type && REF_MOD_DESTS[type] && REF_MOD_DESTS[type][pname]) dest = REF_MOD_DESTS[type][pname](mi);
    else if (type && REF_FX_MOD_DESTS[type] && REF_FX_MOD_DESTS[type][pname] !== undefined) {
      const hit = placed.find((p) => p.type === type && p.pos === mi);
      if (hit) dest = lin(REF_FX_MOD_DESTS[type][pname], 1, 'effect parameter range differs');
    }
    if (!dest || !isModDest(dest.id)) { ctx.unsupported(`${path}.dest`, `destination ${label}`); continue; }
    if (slot >= MATRIX_SLOTS) { ctx.unsupported(`${path}.dest`, `no free matrix slot for ${label}`); continue; }
    const amt = Number(pp.kParamAmount ?? 0) / 100;
    ctx.set(MTX(slot, 0), src[0]);
    ctx.set(MTX(slot, 1), dest.id);
    ctx.set(MTX(slot, 2), Math.max(-1, Math.min(1, amt * dest.scale)));
    ctx.set(MTX(slot, 3), Number(pp.kParamBipolar ?? 0) >= 0.5 ? 1 : 0);
    ctx.set(MTX(slot, 4), 0);
    const aux = auxId ? REF_MOD_SOURCES[auxId] : null;
    ctx.set(MTX(slot, 5), aux ? aux[0] : 0);
    ctx.set(MTX(slot, 7), Number(pp.kParamAuxInverted ?? 0) >= 0.5 ? 1 : 0);
    ctx.set(MTX(slot, 6), 0);
    ctx.set(MTX_AUX_CURVE(slot), 'kParamAuxCurve' in pp ? Math.max(-1, Math.min(1, Number(pp.kParamAuxCurve) / 100)) : 0);
    const notes = [];
    if (!src[1]) notes.push(`source #${srcId} identity assumed`);
    if (auxId && !aux) notes.push(`aux source #${auxId} dropped`);
    else if (aux && !aux[1]) notes.push(`aux source #${auxId} identity assumed`);
    if (dest.note) notes.push(dest.note);
    if (Math.abs(amt * dest.scale) > 1) notes.push('amount clamped');
    if ('kParamMainCurveData' in pp || 'kParamCurveIn' in pp) notes.push('custom source curve ignored');
    if ('kParamAuxCurve' in pp) notes.push('aux curve scale assumed');
    if (notes.length) ctx.approx(`${path}.dest`, `${label}: ${notes.join('; ')}`);
    else ctx.applied();
    slot++;
  }
  for (; slot < MATRIX_SLOTS; slot++) {
    for (let k = 0; k < 8; k++) ctx.set(MTX(slot, k), 0);
    ctx.set(MTX_AUX_CURVE(slot), 0);
  }
}

function mapPerformance(ctx, data) {
  const arp = plain(data.Arp0);
  if (Number(arp.kParamEnabled) >= 0.5) ctx.unsupported('Arp0.kParamEnabled', 'arpeggiator pattern not imported (arp left off)');
  const clip = plain(data.ClipPlayer0);
  if (Number(clip.kParamEnabled) >= 0.5) ctx.unsupported('ClipPlayer0.kParamEnabled', 'clip player not imported');
  ctx.set(1500, 0);
  ctx.set(1929, 0);
}

// Main entry: decoded tree -> { params: Map, graphs, wavetables, samples, macroNames, report, name }.
export function mapRefPreset(data, header = {}) {
  if (!isObj(data)) throw new Error('Preset has no parameters');
  const ctx = makeCtx();
  for (let o = 0; o < 3; o++) mapOscillator(ctx, data, o);
  mapNoise(ctx, data);
  mapSub(ctx, data);
  mapRouting(ctx, data);
  mapFilters(ctx, data);
  mapEnvs(ctx, data);
  mapLfos(ctx, data);
  mapMacros(ctx, data);
  mapGlobal(ctx, data);
  const placed = mapFx(ctx, data);
  mapMatrix(ctx, data, placed);
  mapPerformance(ctx, data);
  const name = String((header && header.presetName) || data.presetName || 'Imported').slice(0, 48);
  return { params: ctx.params, graphs: ctx.graphs, wavetables: ctx.wavetables, samples: ctx.samples, macroNames: ctx.macroNames, report: ctx.report, name };
}

// Our init patch text with the mapped values written over it, plus the drawn LFO shapes.
export function buildRefPatchText(initText, mapped) {
  const lines = String(initText || 'BSP3\n').split('\n');
  const head = lines[0].trim();
  const seen = new Set();
  const out = [/^BSP\d/.test(head) ? head : 'BSP3'];
  for (let i = 1; i < lines.length; i++) {
    const line = lines[i];
    const eq = line.indexOf('=');
    if (eq < 1) continue;
    const k = line.slice(0, eq).trim();
    if (k.startsWith('L')) continue;
    const id = Number(k);
    if (mapped.params.has(id)) {
      out.push(`${id}=${mapped.params.get(id)}`);
      seen.add(id);
    } else out.push(line);
  }
  for (const [id, v] of mapped.params) if (!seen.has(id)) out.push(`${id}=${v}`);
  for (const g of mapped.graphs) {
    out.push(`L${g.lfo}=8,8;` + g.points.map((p) => `${+p.x.toFixed(6)},${+p.y.toFixed(6)},${+p.c.toFixed(4)}`).join(';'));
  }
  return out.join('\n') + '\n';
}

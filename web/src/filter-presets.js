// Filter type menu grouping (the reference synth categories) and built-in filter setups.
// the reference synth has no filter-preset file type for the filter module (its "Filter Presets" menu belongs to the
// Spectral oscillator's mask editor), so these setups are app data, not a the reference synth format.

// id = engine filter type index (FILTER_TYPE_INFO in crates/dsp/src/filter.rs), name = menu name,
// v = label of the type-dependent VAR knob ('-' when the type has none). Legacy = types kept for older patches.
export const FILTER_TYPE_GROUPS = Object.freeze([
  {
    label: 'Normal',
    types: [
      { id: 20, name: 'MG Low 6', v: 'FAT' },
      { id: 0, name: 'MG Low 12', v: 'FAT' },
      { id: 21, name: 'MG Low 18', v: 'FAT' },
      { id: 1, name: 'MG Low 24', v: 'FAT' },
      { id: 22, name: 'Low 6', v: 'FAT' },
      { id: 2, name: 'Low 12', v: 'FAT' },
      { id: 23, name: 'Low 18', v: 'FAT' },
      { id: 3, name: 'Low 24', v: 'FAT' },
      { id: 24, name: 'High 6', v: 'FAT' },
      { id: 4, name: 'High 12', v: 'FAT' },
      { id: 25, name: 'High 18', v: 'FAT' },
      { id: 12, name: 'High 24', v: 'FAT' },
      { id: 5, name: 'Band 12', v: 'FAT' },
      { id: 13, name: 'Band 24', v: 'FAT' },
      { id: 7, name: 'Peak 12', v: 'FAT' },
      { id: 27, name: 'Peak 24', v: 'FAT' },
      { id: 6, name: 'Notch 12', v: 'FAT' },
      { id: 26, name: 'Notch 24', v: 'FAT' },
    ],
  },
  {
    label: 'Multi',
    types: [
      { id: 28, name: 'LH', v: 'FREQ' },
      { id: 29, name: 'LB', v: 'FREQ' },
      { id: 30, name: 'LP', v: 'FREQ' },
      { id: 31, name: 'LN', v: 'FREQ' },
      { id: 32, name: 'HB', v: 'FREQ' },
      { id: 33, name: 'HP', v: 'FREQ' },
      { id: 34, name: 'HN', v: 'FREQ' },
      { id: 35, name: 'BP', v: 'FREQ' },
      { id: 36, name: 'BN', v: 'FREQ' },
      { id: 37, name: 'PP', v: 'FREQ' },
      { id: 38, name: 'PN', v: 'FREQ' },
      { id: 39, name: 'NN', v: 'FREQ' },
      { id: 15, name: 'LBH', v: 'MORPH' },
      { id: 40, name: 'LPH', v: 'MORPH' },
      { id: 41, name: 'LNH', v: 'MORPH' },
      { id: 42, name: 'BPN', v: 'MORPH' },
    ],
  },
  {
    label: 'Flanges',
    types: [
      { id: 43, name: 'Cmb L', v: 'LP FREQ' },
      { id: 44, name: 'Flg L', v: 'LP FREQ' },
      { id: 45, name: 'Phs L', v: 'LP FREQ' },
      { id: 46, name: 'Cmb H', v: 'HP FREQ' },
      { id: 47, name: 'Flg H', v: 'HP FREQ' },
      { id: 48, name: 'Phs H', v: 'HP FREQ' },
      { id: 49, name: 'Cmb HL', v: 'HL WID' },
      { id: 50, name: 'Flg HL', v: 'HL WID' },
      { id: 51, name: 'Phs HL', v: 'HL WID' },
    ],
  },
  {
    label: 'Misc',
    types: [
      { id: 52, name: 'Low EQ 6', v: 'DB +/-' },
      { id: 53, name: 'Low EQ 12', v: 'DB +/-' },
      { id: 54, name: 'Band EQ 12', v: 'DB +/-' },
      { id: 55, name: 'High EQ 6', v: 'DB +/-' },
      { id: 56, name: 'High EQ 12', v: 'DB +/-' },
      { id: 86, name: 'Ring Mod', v: '-' },
      { id: 57, name: 'Ring Modx2', v: 'SPREAD' },
      { id: 17, name: 'SampHold', v: 'FAT' },
      { id: 58, name: 'SampHold-', v: '-' },
      { id: 59, name: 'Combs', v: 'DAMP' },
      { id: 60, name: 'Allpasses', v: 'DAMP' },
      { id: 61, name: 'Reverb', v: 'DAMP' },
      { id: 62, name: 'French LP', v: 'BOEUF' },
      { id: 63, name: 'German LP', v: '-' },
      { id: 64, name: 'Add Bass', v: 'THRU' },
      { id: 84, name: 'Formant-I', v: 'FORMNT' },
      { id: 65, name: 'Formant-II', v: 'FORMNT' },
      { id: 66, name: 'Formant-III', v: 'FORMNT' },
      { id: 67, name: 'Bandreject', v: 'WIDTH' },
      { id: 68, name: 'Dist.Comb 1 LP', v: 'COMBFRQ' },
      { id: 69, name: 'Dist.Comb 1 BP', v: 'COMBFRQ' },
      { id: 70, name: 'Dist.Comb 2 LP', v: 'COMBFRQ' },
      { id: 71, name: 'Dist.Comb 2 BP', v: 'COMBFRQ' },
      { id: 85, name: 'Scream LP', v: 'SCREAM' },
      { id: 72, name: 'Scream BP', v: 'SCREAM' },
    ],
  },
  {
    label: 'New',
    types: [
      { id: 73, name: 'Wsp', v: 'MORPH' },
      { id: 74, name: 'DJ Mixer', v: '-' },
      { id: 75, name: 'Diffusor', v: 'STAGES' },
      { id: 76, name: 'MG Ladder', v: 'SMOOTH' },
      { id: 83, name: 'Acid Ladder', v: 'SMOOTH' },
      { id: 77, name: 'EMS Ladder', v: 'SMOOTH' },
      { id: 78, name: 'MG Dirty', v: 'PAIN' },
      { id: 79, name: 'PZ SVF', v: 'SMOOTH' },
      { id: 80, name: 'Comb 2', v: 'FRQ2' },
      { id: 81, name: 'Exp MM', v: 'MIX' },
      { id: 82, name: 'Exp BPF', v: '-' },
    ],
  },
  {
    label: 'Legacy',
    types: [
      { id: 8, name: 'Cmb +', v: 'FAT' },
      { id: 9, name: 'Cmb -', v: 'FAT' },
      { id: 10, name: 'Phaser', v: 'FAT' },
      { id: 14, name: 'Acid 18', v: 'FAT' },
      { id: 18, name: 'Resonator', v: 'FAT' },
      { id: 11, name: 'Formant (legacy)', v: 'FAT' },
      { id: 16, name: 'Ring Mod (legacy)', v: 'FAT' },
      { id: 19, name: 'Scream (legacy)', v: 'FAT' },
    ],
  },
]);

// Menu order as a flat list, for the < > steppers.
export const FILTER_TYPE_ORDER = Object.freeze(
  FILTER_TYPE_GROUPS.reduce((all, g) => all.concat(g.types), [])
);

export function filterTypeInfo(id) {
  const n = Math.round(Number(id)) || 0;
  return FILTER_TYPE_ORDER.find((t) => t.id === n) || FILTER_TYPE_ORDER[0];
}

// Each setup writes exactly these seven parameters of ONE filter and nothing else:
// type, cutoff (Hz), res, drive, var, mix, keytrack (all 0..1 except cutoff).
export const FILTER_SETUP_NOTE = 'Sets only this filter: type, cutoff, res, drive, var, mix, key track';
export const FILTER_SETUPS = Object.freeze([
  { name: 'Default (MG Low 24)', type: 1, cutoff: 1400, res: 0.25, drive: 0.15, v: 0.2, mix: 1, key: 0.25 },
  { name: 'Sub Low-Pass', type: 1, cutoff: 120, res: 0.08, drive: 0.1, v: 0.35, mix: 1, key: 0 },
  { name: 'Warm Bass LP', type: 2, cutoff: 480, res: 0.22, drive: 0.25, v: 0.4, mix: 1, key: 0.35 },
  { name: 'Acid 303', type: 83, cutoff: 420, res: 0.82, drive: 0.45, v: 0.05, mix: 1, key: 0.35 },
  { name: 'Reese Band-Pass Sweep', type: 13, cutoff: 650, res: 0.45, drive: 0.3, v: 0.25, mix: 1, key: 0.5 },
  { name: 'Formant Vowel', type: 11, cutoff: 900, res: 0.6, drive: 0.2, v: 0.2, mix: 1, key: 0 },
  { name: 'Comb Flanger', type: 8, cutoff: 220, res: 0.75, drive: 0.1, v: 0.1, mix: 0.5, key: 0 },
  { name: 'Hollow Comb', type: 9, cutoff: 330, res: 0.7, drive: 0.1, v: 0.1, mix: 0.5, key: 1 },
  { name: 'Notch Phaser', type: 10, cutoff: 800, res: 0.7, drive: 0.1, v: 0.1, mix: 0.5, key: 0 },
  { name: 'Notch Scoop', type: 6, cutoff: 500, res: 0.4, drive: 0.1, v: 0.1, mix: 1, key: 0.5 },
  { name: 'Telephone Band', type: 5, cutoff: 1200, res: 0.35, drive: 0.3, v: 0.2, mix: 1, key: 0 },
  { name: 'Rumble Cut (HP 24)', type: 12, cutoff: 45, res: 0.1, drive: 0, v: 0, mix: 1, key: 0 },
  { name: 'Thin High-Pass', type: 4, cutoff: 400, res: 0.3, drive: 0.1, v: 0.1, mix: 1, key: 0.5 },
  { name: 'LP-BP-HP Morph Mid', type: 15, cutoff: 700, res: 0.5, drive: 0.2, v: 0.5, mix: 1, key: 0.5 },
  { name: 'Sub Bump (Peak)', type: 7, cutoff: 90, res: 0.5, drive: 0.1, v: 0.2, mix: 1, key: 0 },
  { name: 'Scream Lead', type: 19, cutoff: 900, res: 0.7, drive: 0.7, v: 0.3, mix: 1, key: 0.5 },
  { name: 'Ring Mod Metal', type: 16, cutoff: 180, res: 0.3, drive: 0.2, v: 0.1, mix: 0.6, key: 1 },
  { name: 'Lo-Fi Sample & Hold', type: 17, cutoff: 3000, res: 0.2, drive: 0.2, v: 0.1, mix: 1, key: 0 },
  { name: 'Resonator Pluck', type: 18, cutoff: 220, res: 0.85, drive: 0.15, v: 0.1, mix: 1, key: 1 },
]);

// [param offset from the filter base (180 / 190), setup field]
export const FILTER_SETUP_FIELDS = Object.freeze([
  [1, 'type'], [2, 'cutoff'], [3, 'res'], [4, 'drive'], [5, 'v'], [6, 'mix'], [7, 'key'],
]);

// Filter type menu grouping (the reference synth categories) and built-in filter setups.
// the reference synth has no filter-preset file type for the filter module (its "Filter Presets" menu belongs to the
// Spectral oscillator's mask editor), so these setups are app data, not a the reference synth format.

// id = engine filter type index, name = the reference synth menu name where the engine type corresponds to one,
// v = label of the type-dependent VAR knob.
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
  { label: 'Multi', types: [{ id: 15, name: 'LBH 12', v: 'MORPH' }] },
  {
    label: 'Flanges',
    types: [
      { id: 8, name: 'Cmb +', v: 'FAT' },
      { id: 9, name: 'Cmb -', v: 'FAT' },
      { id: 10, name: 'Phs', v: 'FAT' },
    ],
  },
  {
    label: 'Misc',
    types: [
      { id: 16, name: 'Ring Mod', v: 'FAT' },
      { id: 17, name: 'SampHold', v: 'FAT' },
      { id: 11, name: 'Formant-I', v: 'FAT' },
      { id: 18, name: 'Resonator', v: 'FAT' },
      { id: 19, name: 'Scream LP', v: 'FAT' },
    ],
  },
  { label: 'New', types: [{ id: 14, name: 'Acid Ladder', v: 'FAT' }] },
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
  { name: 'Acid 303', type: 14, cutoff: 420, res: 0.82, drive: 0.45, v: 0.3, mix: 1, key: 0.35 },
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

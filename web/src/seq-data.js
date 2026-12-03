// ARP / CLIP data: parameter ids, option names, factory arp banks and bass clip banks, MIDI file helpers.
// All factory patterns are original material written for this project.

export const SEQ_ID = Object.freeze({
  ARP_ON: 1500,
  ARP_GATE: 1504,
  SWING: 1505,
  ARP_LATCH: 1506,
  ARP_SHAPE: 1900,
  ARP_RATE_HZ_MODE: 1901,
  ARP_RATE: 1902,
  ARP_RATE_HZ: 1903,
  ARP_TRIP: 1904,
  ARP_DOT: 1905,
  ARP_SHIFT: 1906,
  ARP_RANGE: 1907,
  ARP_RANGE_SHAPE: 1908,
  ARP_THRU: 1909,
  ARP_OFFSET: 1910,
  ARP_REPEATS: 1911,
  ARP_CHANCE: 1912,
  ARP_CHANCE_PRE: 1913,
  ARP_RT_LAUNCH: 1914,
  ARP_RT_RATE_ON: 1915,
  ARP_RT_RATE: 1916,
  ARP_RT_NOTE: 1917,
  ARP_RT_FIRST: 1918,
  ARP_VEL_ON: 1919,
  ARP_VEL_RETRIG: 1920,
  ARP_VEL_DECAY: 1921,
  ARP_VEL_TARGET: 1922,
  ARP_LAUNCH_QUANT: 1923,
  ARP_SLOT: 1924,
  CLIP_ON: 1929,
  CLIP_LENGTH: 1930,
  CLIP_KB_SPAN: 1931,
  CLIP_TRANS: 1932,
  CLIP_MODE: 1933,
  CLIP_TIME: 1934,
  CLIP_RATE: 1935,
  CLIP_LAUNCH_QUANT: 1936,
  CLIP_RETRIG: 1937,
  CLIP_VELO_TRIG: 1938,
  CLIP_NOTE_GATE: 1939,
  CLIP_NOTE_BASE: 1940,
  CLIP_PLAY: 8,
});
export const SEQ_CLIP_NOTES = 60;
export const SEQ_SLOTS = 12;

export const SEQ_SHAPE_NAMES = Object.freeze([
  'Up', 'Down', 'Up/Down', 'Down/Up', 'Up+Down', 'Down+Up', 'Thumb Up', 'Thumb UD', 'Pinky Up', 'Pinky UD',
  'Converge', 'Diverge', 'Con+Diverge', 'Chord', 'Random', 'Rnd.NoDup', 'Rnd.Drift', 'Rnd.Once', 'As Played',
]);
export const SEQ_RANGE_SHAPE_NAMES = Object.freeze(SEQ_SHAPE_NAMES.slice(0, 18));
export const SEQ_RATE_NAMES = Object.freeze(['1/1', '1/2', '1/4', '1/8', '1/16', '1/32', '1/64']);
export const SEQ_QUANT_NAMES = Object.freeze(['Off', '1/16', '1/8', '1/4', '1/2', '1 bar', '2 bars', '4 bars']);
export const SEQ_CLIP_MODE_NAMES = Object.freeze([
  'Normal', 'Reverse', 'Pendulum', 'Random', 'Rand.No Dup', 'Rand.Start', 'Rand.End', 'One Shot', 'Static',
]);
export const SEQ_CLIP_TIME_NAMES = Object.freeze(['1/16', '1/8', '1/4', '1/2', '1 bar', '2 bars', '4 bars']);
export const SEQ_CLIP_RATE_NAMES = Object.freeze(['1/4x', '1/2x', '1x', '2x', '4x']);
export const SEQ_KB_SPAN_NAMES = Object.freeze(['Off', 'Mono']);

// Per-slot arp parameters and their init values (the reference synth "Init" arp: Up, 1/16, gate 100, chance 100).
export const SEQ_ARP_SLOT_DEFAULTS = Object.freeze({
  1900: 0, 1901: 0, 1902: 4, 1903: 8, 1904: 0, 1905: 0, 1906: 0, 1907: 0, 1908: 0, 1909: 0, 1910: 0, 1911: 0,
  1912: 1, 1913: 0, 1914: 1, 1915: 0, 1916: 0, 1917: 0, 1918: 1, 1919: 0, 1920: 0, 1921: 0, 1922: 0.5, 1504: 1,
});
export const SEQ_ARP_SLOT_IDS = Object.freeze(Object.keys(SEQ_ARP_SLOT_DEFAULTS).map(Number));
export const SEQ_CLIP_SETTING_DEFAULTS = Object.freeze({
  1930: 16, 1931: 0, 1932: 0, 1933: 0, 1934: 2, 1935: 2, 1936: 1, 1937: 0, 1938: 0, 1939: 1,
});
export const SEQ_CLIP_SETTING_IDS = Object.freeze(Object.keys(SEQ_CLIP_SETTING_DEFAULTS).map(Number));

const SEQ_SH = Object.freeze({
  up: 0, down: 1, updown: 2, downup: 3, upPlusDown: 4, downPlusUp: 5, thumbUp: 6, thumbUD: 7, pinkyUp: 8, pinkyUD: 9,
  converge: 10, diverge: 11, conDiverge: 12, chord: 13, random: 14, noDup: 15, drift: 16, once: 17, played: 18,
});
const SEQ_RT = Object.freeze({ '1/1': 0, '1/2': 1, '1/4': 2, '1/8': 3, '1/16': 4, '1/32': 5, '1/64': 6 });

// name, shape, rate, then overrides keyed by parameter id
function seqArp(name, shape, rate, extra) {
  return { name, params: { ...SEQ_ARP_SLOT_DEFAULTS, 1900: SEQ_SH[shape], 1902: SEQ_RT[rate], ...(extra || {}) } };
}

export const SEQ_ARP_BANKS = Object.freeze([
  {
    name: 'Basics',
    slots: [
      seqArp('Up', 'up', '1/16'),
      seqArp('Down', 'down', '1/16'),
      seqArp('Up/Down', 'updown', '1/16'),
      seqArp('Down/Up', 'downup', '1/16'),
      seqArp('Up+Down', 'upPlusDown', '1/8'),
      seqArp('Thumb Up', 'thumbUp', '1/16'),
      seqArp('Pinky Up', 'pinkyUp', '1/16'),
      seqArp('Converge', 'converge', '1/16'),
      seqArp('Diverge', 'diverge', '1/16'),
      seqArp('Chord', 'chord', '1/8', { 1504: 0.5 }),
      seqArp('Random', 'random', '1/16'),
      seqArp('As Played', 'played', '1/16'),
    ],
  },
  {
    name: 'Octave Runs',
    slots: [
      seqArp('Up 2 Oct', 'up', '1/16', { 1906: 12, 1907: 1 }),
      seqArp('Down 2 Oct', 'down', '1/16', { 1906: 12, 1907: 1, 1908: SEQ_SH.down }),
      seqArp('Up 3 Oct Fast', 'up', '1/32', { 1906: 12, 1907: 2 }),
      seqArp('Up/Down 2 Oct', 'up', '1/16', { 1906: 12, 1907: 2, 1908: SEQ_SH.updown }),
      seqArp('Octave Bounce', 'up', '1/16', { 1906: 12, 1907: 2, 1908: SEQ_SH.thumbUp }),
      seqArp('Octave Pinky', 'up', '1/16', { 1906: 12, 1907: 2, 1908: SEQ_SH.pinkyUp }),
      seqArp('Converge 3 Oct', 'converge', '1/16', { 1906: 12, 1907: 2, 1908: SEQ_SH.converge }),
      seqArp('Fifth Climb', 'up', '1/16', { 1906: 7, 1907: 2 }),
      seqArp('Fourth Drop', 'down', '1/16', { 1906: -5, 1907: 2 }),
      seqArp('Random Octaves', 'up', '1/16', { 1906: 12, 1907: 2, 1908: SEQ_SH.random }),
      seqArp('Drifting Octaves', 'updown', '1/16', { 1906: 12, 1907: 3, 1908: SEQ_SH.drift }),
      seqArp('Triplet Run 2 Oct', 'up', '1/8', { 1904: 1, 1906: 12, 1907: 1 }),
    ],
  },
  {
    name: 'Bass Sequences',
    slots: [
      seqArp('Acid 16ths', 'up', '1/16', { 1504: 0.5, 1906: 12, 1907: 1, 1908: SEQ_SH.thumbUp }),
      seqArp('Rolling 8ths', 'updown', '1/8', { 1504: 0.8 }),
      seqArp('Offbeat Octave', 'up', '1/8', { 1504: 0.45, 1906: 12, 1907: 1, 1910: 1 }),
      seqArp('Sub Pulse', 'up', '1/4', { 1504: 0.6 }),
      seqArp('Dotted Walker', 'updown', '1/8', { 1905: 1, 1504: 0.7 }),
      seqArp('Triplet Bounce', 'pinkyUp', '1/8', { 1904: 1, 1504: 0.6 }),
      seqArp('Pinky Pedal', 'pinkyUD', '1/16', { 1504: 0.55 }),
      seqArp('Thumb Pedal 2 Oct', 'thumbUD', '1/16', { 1504: 0.55, 1906: 12, 1907: 1 }),
      seqArp('Lazy Half-Time', 'up', '1/8', { 1504: 1.5 }),
      seqArp('Minor Third Climb', 'up', '1/16', { 1504: 0.6, 1906: 3, 1907: 3 }),
      seqArp('Whole Step Riser', 'up', '1/16', { 1504: 0.6, 1906: 2, 1907: 5, 1908: SEQ_SH.updown }),
      seqArp('Decay Run', 'down', '1/16', { 1504: 0.5, 1919: 1, 1920: 1, 1921: 0.18, 1922: 0.25, 1915: 1, 1916: 1 }),
    ],
  },
  {
    name: 'Gated Rhythms',
    slots: [
      seqArp('Staccato 16ths', 'up', '1/16', { 1504: 0.25 }),
      seqArp('Tight 32nds', 'up', '1/32', { 1504: 0.4 }),
      seqArp('Chance 75', 'up', '1/16', { 1504: 0.5, 1912: 0.75 }),
      seqArp('Chance 50 Pre', 'updown', '1/16', { 1504: 0.5, 1912: 0.5, 1913: 1 }),
      seqArp('Chord Stabs', 'chord', '1/8', { 1504: 0.3 }),
      seqArp('Chord Pump', 'chord', '1/4', { 1504: 0.5, 1919: 1, 1920: 1, 1921: 0.3, 1922: 0.3, 1915: 1, 1916: 0 }),
      seqArp('Trance Gate', 'chord', '1/16', { 1504: 0.5, 1912: 0.8 }),
      seqArp('Stutter Restart', 'up', '1/32', { 1504: 0.5, 1915: 1, 1916: 2 }),
      seqArp('Fade Out', 'up', '1/16', { 1504: 0.6, 1911: 2, 1919: 1, 1921: 0.12, 1922: 0.05, 1906: 12, 1907: 1 }),
      seqArp('Swell In', 'up', '1/16', { 1504: 0.7, 1919: 1, 1920: 1, 1921: 0.15, 1922: 1, 1915: 1, 1916: 0 }),
      seqArp('Ghost Notes', 'noDup', '1/16', { 1504: 0.2, 1912: 0.6 }),
      seqArp('Random Gate', 'once', '1/16', { 1504: 0.35, 1912: 0.85, 1906: 12, 1907: 1, 1908: SEQ_SH.once }),
    ],
  },
]);

// Clip notes are written as [start, length, midiNote, velocity] in 16th notes; velocity defaults to 0.9.
function seqClip(name, genre, bpm, len16, rows) {
  return {
    name,
    genre,
    bpm,
    len: len16,
    notes: rows.map((r) => ({
      s: Math.round(r[0] * 2),
      l: Math.max(1, Math.round(r[1] * 2)),
      p: r[2],
      v: Math.max(0, Math.min(15, Math.round((r[3] == null ? 0.9 : r[3]) * 16) - 1)),
    })),
  };
}
const seqSteps = (count, fn) => Array.from({ length: count }, (_, i) => fn(i)).filter(Boolean);

export const SEQ_CLIP_BANKS = Object.freeze([
  {
    name: 'Bass Lines 1',
    slots: [
      seqClip('Offbeat Pump', 'House', 124, 16, [[2, 1.5, 33], [6, 1.5, 33], [10, 1.5, 33], [14, 1, 36, 0.8], [15, 1, 31, 0.7]]),
      seqClip('Deep Walk', 'Deep House', 120, 32, [
        [0, 3, 29], [3, 2, 29, 0.7], [6, 2, 36, 0.8], [8, 3, 32], [11, 2, 32, 0.7], [14, 2, 34, 0.8],
        [16, 3, 29], [19, 2, 29, 0.7], [22, 2, 41, 0.8], [24, 3, 27], [27, 2, 27, 0.7], [30, 2, 31, 0.8],
      ]),
      seqClip('Rolling G', 'Tech House', 126, 16, [
        [0, 1, 31], [1, 1, 31, 0.6], [3, 1, 31, 0.8], [4, 1, 43], [6, 1, 31, 0.8], [7, 1, 31, 0.6],
        [9, 1, 34, 0.8], [10, 1, 31], [12, 1, 43], [13, 1, 31, 0.6], [15, 1, 29, 0.8],
      ]),
      seqClip('Driving 16ths', 'Techno', 132, 16, seqSteps(16, (i) => [i, 0.75, i === 15 ? 40 : 28, [1, 0.55, 0.8, 0.55][i % 4]])),
      seqClip('Offbeat Rumble', 'Techno', 130, 16, [
        [1, 1, 28, 0.5], [2, 2, 28], [5, 1, 28, 0.5], [6, 2, 28], [9, 1, 28, 0.5], [10, 2, 28], [13, 1, 28, 0.5], [14, 2, 31],
      ]),
      seqClip('Squelch Line', 'Acid', 128, 16, [
        [0, 1, 33], [1, 1, 45, 0.7], [2, 1, 33, 0.8], [3, 2, 36], [5, 1, 33, 0.7], [6, 1, 40], [7, 1, 33, 0.6],
        [8, 1, 45], [9, 2, 33, 0.8], [11, 1, 39], [12, 1, 33, 0.8], [13, 1, 45, 0.7], [14, 1, 43], [15, 1, 36, 0.8],
      ]),
      seqClip('Reese Roller', 'DnB', 174, 32, [
        [0, 6, 29], [6, 2, 29, 0.7], [8, 4, 32], [12, 4, 27], [16, 6, 29], [22, 2, 41, 0.8], [24, 3, 34], [27, 5, 31],
      ]),
      seqClip('Jump Up Stabs', 'DnB', 174, 32, [
        [0, 2, 31], [3, 1, 31, 0.7], [6, 2, 43], [10, 2, 31], [13, 1, 34, 0.8], [14, 2, 36],
        [16, 2, 31], [19, 1, 31, 0.7], [22, 2, 43], [24, 2, 29], [26, 2, 30], [28, 4, 31],
      ]),
      seqClip('Sub Drop', 'Jungle', 165, 32, [
        [0, 3, 36], [3, 5, 29], [10, 2, 29, 0.7], [12, 4, 31], [16, 3, 36], [19, 5, 29], [26, 2, 27, 0.8], [28, 4, 24],
      ]),
      seqClip('Half-Time Wobble', 'Dubstep', 140, 32, [
        [0, 8, 28], [8, 4, 28, 0.8], [12, 4, 31], [16, 6, 28], [22, 2, 40, 0.8], [24, 4, 27], [28, 4, 26],
      ]),
      seqClip('Riddim Chop', 'Dubstep', 145, 32, [
        [0, 1.5, 29], [2, 1.5, 29], [4, 1, 29, 0.7], [6, 1.5, 29], [8, 2, 41], [12, 1.5, 29], [14, 1, 29, 0.7], [15, 1, 29, 0.7],
        [16, 1.5, 29], [18, 1.5, 29], [20, 1, 29, 0.7], [22, 1.5, 29], [24, 2, 32], [28, 2, 30], [30, 2, 29],
      ]),
      seqClip('2-Step Skip', 'UK Garage', 132, 32, [
        [0, 2, 31], [3, 1, 31, 0.7], [6, 2, 38], [10, 1, 34, 0.8], [11, 2, 36], [14, 2, 31],
        [16, 2, 31], [19, 1, 31, 0.7], [22, 2, 39], [24, 1, 38, 0.8], [27, 2, 34], [30, 2, 29],
      ]),
    ],
  },
  {
    name: 'Bass Lines 2',
    slots: [
      seqClip('Warp Organ', 'Speed Garage', 134, 32, [
        [0, 3, 29], [4, 2, 41, 0.8], [6, 2, 29], [8, 1, 29, 0.7], [10, 2, 36], [12, 2, 29], [14, 2, 39, 0.8],
        [16, 3, 29], [20, 2, 41, 0.8], [22, 2, 29], [24, 2, 32], [26, 2, 34], [28, 2, 36], [30, 2, 27],
      ]),
      seqClip('808 Glide', 'Trap', 140, 32, [
        [0, 6, 25], [8, 2, 25, 0.8], [11, 3, 25], [14, 2, 37, 0.8], [16, 6, 25], [24, 2, 28], [26, 2, 25], [28, 4, 23],
      ]),
      seqClip('808 Bounce', 'Trap', 150, 32, [
        [0, 3, 29], [3, 3, 29, 0.8], [6, 2, 29, 0.7], [12, 2, 36], [14, 2, 29], [16, 4, 27], [22, 2, 27, 0.8], [24, 3, 32], [27, 5, 31],
      ]),
      seqClip('Sliding 808', 'Drill', 142, 32, [
        [0, 4, 30], [6, 2, 30, 0.8], [8, 3, 37], [11, 5, 30], [16, 4, 28], [22, 2, 28, 0.8], [24, 2, 42], [26, 2, 40], [28, 4, 25],
      ]),
      seqClip('Slap Octaves', 'Funk', 108, 16, [
        [0, 1, 28], [2, 1, 40, 0.8], [3, 1, 28, 0.6], [6, 1, 28], [7, 1, 40, 0.8], [8, 1, 31],
        [10, 1, 43, 0.8], [11, 1, 33], [12, 1, 34], [13, 1, 35], [14, 2, 40],
      ]),
      seqClip('Octave Bounce', 'Disco', 120, 16, seqSteps(8, (i) => [i * 2, 1, [33, 33, 29, 31][i >> 1] + (i % 2) * 12, i % 2 ? 0.75 : 1])),
      seqClip('8th Pulse', 'Synthwave', 100, 32, seqSteps(16, (i) => [i * 2, 1.5, [33, 33, 29, 31][i >> 2], i % 2 ? 0.7 : 0.95])),
      seqClip('Night Drive Arp', 'Synthwave', 104, 32, seqSteps(32, (i) => {
        const root = [33, 29, 36, 31][i >> 3];
        return [i, 1, root + [0, 12, 7, 12][i % 4], i % 4 === 0 ? 1 : 0.7];
      })),
      seqClip('Robot Funk', 'Electro', 118, 16, [
        [0, 2, 26], [3, 1, 26, 0.7], [4, 1, 38], [6, 2, 29], [9, 1, 26, 0.7], [10, 2, 33], [13, 1, 32], [14, 2, 31],
      ]),
      seqClip('Sub Swell', 'Future Bass', 150, 32, [[0, 12, 29], [12, 4, 31, 0.8], [16, 8, 33], [24, 8, 24]]),
      seqClip('Dembow Sub', 'Reggaeton', 96, 16, [[0, 3, 31], [3, 3, 31, 0.8], [6, 2, 34], [8, 3, 31], [11, 3, 31, 0.8], [14, 2, 29]]),
      seqClip('Gallop', 'Psytrance', 145, 16, seqSteps(16, (i) => (i % 4 === 0 ? null : [i, 0.75, i === 15 ? 31 : 28, i % 4 === 2 ? 1 : 0.75]))),
    ],
  },
  {
    name: 'Bass Lines 3',
    slots: [
      seqClip('Acid Run', 'Acid', 128, 32, [
        [0, 1.5, 36, 1], [2, 1.5, 36, 0.6], [4, 1.5, 48, 0.8], [6, 3, 36, 0.6], [8, 1.5, 39, 1], [10, 1.5, 36, 0.6],
        [12, 5, 43], [16, 1.5, 36, 0.6], [18, 1.5, 36, 1], [20, 1.5, 46, 0.7], [22, 1.5, 36, 0.6], [24, 3, 41, 1],
        [26, 1.5, 36, 0.6], [28, 1.5, 48, 0.8], [30, 1.5, 39, 0.6],
      ]),
      seqClip('Shuffle Pump', 'House', 122, 32, [
        [0, 2.5, 36, 1], [3, 1, 36, 0.6], [6, 2, 43, 0.8], [9, 1, 41, 0.6], [12, 2.5, 36],
        [16, 2.5, 34, 1], [19, 1, 34, 0.6], [22, 2, 41, 0.8], [25, 1, 39, 0.6], [28, 3, 36],
      ]),
    ],
  },
]);

export function seqPackNote(n) {
  if (!n || !(n.l > 0)) return 0;
  const s = Math.max(0, Math.min(127, n.s | 0));
  const l = Math.max(1, Math.min(64, n.l | 0));
  const p = Math.max(0, Math.min(127, n.p | 0));
  const v = Math.max(0, Math.min(15, n.v | 0));
  return 1 + s + (l - 1) * 128 + p * 8192 + v * 1048576;
}

export function seqUnpackNote(val) {
  const x = Math.round(val);
  if (!(x >= 1) || x > 16777216) return null;
  const v = x - 1;
  return { s: v & 127, l: ((v >> 7) & 63) + 1, p: (v >> 13) & 127, v: (v >> 20) & 15 };
}

// Standard MIDI file (format 0). Note times are 1/32 notes; 96 PPQ gives 12 ticks each.
export function seqEncodeMidi(notes, len16, bpm) {
  const ev = [];
  notes.forEach((n) => {
    ev.push({ t: n.s * 12, on: 1, p: n.p, v: Math.round(((n.v + 1) / 16) * 127) });
    ev.push({ t: (n.s + n.l) * 12, on: 0, p: n.p, v: 0 });
  });
  ev.sort((a, b) => a.t - b.t || a.on - b.on);
  const vlq = (n) => {
    const out = [n & 0x7f];
    while ((n >>= 7) > 0) out.unshift((n & 0x7f) | 0x80);
    return out;
  };
  const us = Math.round(60000000 / Math.max(20, bpm || 120));
  const bytes = [0, 0xff, 0x51, 3, (us >> 16) & 255, (us >> 8) & 255, us & 255];
  let last = 0;
  ev.forEach((e) => {
    bytes.push(...vlq(e.t - last), e.on ? 0x90 : 0x80, e.p & 127, e.v & 127);
    last = e.t;
  });
  bytes.push(...vlq(Math.max(0, len16 * 24 - last)), 0xff, 0x2f, 0);
  const head = [0x4d, 0x54, 0x68, 0x64, 0, 0, 0, 6, 0, 0, 0, 1, 0, 96];
  const n = bytes.length;
  const trk = [0x4d, 0x54, 0x72, 0x6b, (n >>> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255];
  return new Blob([new Uint8Array([...head, ...trk, ...bytes])], { type: 'audio/midi' });
}

// Reads the notes of every track of a format 0/1 file, quantised to 1/32 notes, at most 4 bars / 60 notes.
export function seqDecodeMidi(arrayBuffer) {
  const d = new Uint8Array(arrayBuffer);
  const u32 = (o) => ((d[o] << 24) | (d[o + 1] << 16) | (d[o + 2] << 8) | d[o + 3]) >>> 0;
  if (d.length < 14 || String.fromCharCode(d[0], d[1], d[2], d[3]) !== 'MThd') throw new Error('Not a MIDI file');
  const division = (d[12] << 8) | d[13];
  if (division & 0x8000) throw new Error('SMPTE-timed MIDI files are not supported');
  let pos = 8 + u32(4);
  const raw = [];
  let bpm = null;
  while (pos + 8 <= d.length) {
    const id = String.fromCharCode(d[pos], d[pos + 1], d[pos + 2], d[pos + 3]);
    const end = pos + 8 + u32(pos + 4);
    pos += 8;
    if (id === 'MTrk') {
      let t = 0;
      let status = 0;
      const open = {};
      while (pos < end && pos < d.length) {
        let delta = 0;
        let b;
        do {
          b = d[pos++];
          delta = (delta << 7) | (b & 0x7f);
        } while (b & 0x80 && pos < end);
        t += delta;
        b = d[pos];
        if (b === 0xff) {
          const type = d[pos + 1];
          pos += 2;
          let len = 0;
          do {
            b = d[pos++];
            len = (len << 7) | (b & 0x7f);
          } while (b & 0x80);
          if (type === 0x51 && len === 3 && bpm == null) bpm = 60000000 / ((d[pos] << 16) | (d[pos + 1] << 8) | d[pos + 2]);
          pos += len;
        } else if (b === 0xf0 || b === 0xf7) {
          pos++;
          let len = 0;
          do {
            b = d[pos++];
            len = (len << 7) | (b & 0x7f);
          } while (b & 0x80);
          pos += len;
        } else {
          if (b & 0x80) {
            status = b;
            pos++;
          }
          const kind = status & 0xf0;
          const d1 = d[pos++];
          const d2 = kind === 0xc0 || kind === 0xd0 ? 0 : d[pos++];
          if (kind === 0x90 && d2 > 0) {
            if (open[d1]) raw.push({ t: open[d1].t, e: t, p: d1, v: open[d1].v });
            open[d1] = { t, v: d2 };
          } else if (kind === 0x80 || (kind === 0x90 && d2 === 0)) {
            if (open[d1]) {
              raw.push({ t: open[d1].t, e: t, p: d1, v: open[d1].v });
              delete open[d1];
            }
          }
        }
      }
    }
    pos = end;
  }
  if (raw.length === 0) throw new Error('No notes in this MIDI file');
  raw.sort((a, b) => a.t - b.t || a.p - b.p);
  const unit = division / 8;
  const first = Math.floor(raw[0].t / (division * 4)) * division * 4;
  const notes = [];
  let dropped = 0;
  raw.forEach((r) => {
    const s = Math.round((r.t - first) / unit);
    const l = Math.max(1, Math.min(64, Math.round((r.e - r.t) / unit)));
    if (s > 127 || notes.length >= SEQ_CLIP_NOTES) {
      dropped++;
      return;
    }
    notes.push({ s, l: Math.min(l, 128 - s), p: r.p, v: Math.max(0, Math.min(15, Math.round((r.v / 127) * 16) - 1)) });
  });
  let endTick = 0;
  notes.forEach((n) => (endTick = Math.max(endTick, n.s + n.l)));
  const len = Math.max(16, Math.min(64, Math.ceil(endTick / 32) * 16));
  return { notes, len, bpm, dropped };
}

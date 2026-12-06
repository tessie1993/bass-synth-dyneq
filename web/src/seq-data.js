// ARP / CLIP parameter ids and option names. Banks, factory patterns, note packing and MIDI files live in the engine.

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
  CLIP_LOOP_START: 1925,
  CLIP_LOOP_END: 1926,
  CLIP_OFFSET: 1927,
  CLIP_FEEL: 1928,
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
export const SEQ_CLIP_FEEL_NAMES = Object.freeze(['Straight', 'Triplet', 'Dotted']);
export const SEQ_KB_SPAN_NAMES = Object.freeze(['Off', 'Mono']);

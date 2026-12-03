// Built-in LFO shape presets: each point is [x, y, curve], curve bends the segment that follows the point.

const _lfsSine = 0.43;

function _lfsRng(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// Flat steps at the given levels (one per equal-width cell).
function _lfsSteps(levels) {
  const n = levels.length;
  const pts = [];
  for (let i = 0; i < n; i++) {
    pts.push([i / n, levels[i], 0], [(i + 1) / n, levels[i], 0]);
  }
  return pts;
}

// One cell per entry: 0 = closed, otherwise the gate height; `len` is the open part of the cell, `curve` its decay.
function _lfsGates(pattern, len, curve, tail) {
  const n = pattern.length;
  const pts = [];
  for (let i = 0; i < n; i++) {
    const a = i / n;
    const b = (i + 1) / n;
    const h = pattern[i];
    if (h <= 0) {
      pts.push([a, 0, 0], [b, 0, 0]);
    } else {
      const off = a + (b - a) * len;
      pts.push([a, h, curve || 0], [off, tail == null ? h : h * tail, 0]);
      if (len < 1) pts.push([off, 0, 0], [b, 0, 0]);
    }
  }
  return pts;
}

// `cycles` smooth humps (0 -> 1 -> 0), optionally shrinking with `decay`.
function _lfsWobble(cycles, decay) {
  const pts = [];
  for (let i = 0; i < cycles; i++) {
    const a = i / cycles;
    const w = 1 / cycles;
    const h = decay ? Math.pow(decay, i) : 1;
    pts.push(
      [a, 0, -_lfsSine],
      [a + w * 0.25, h * 0.5, _lfsSine],
      [a + w * 0.5, h, -_lfsSine],
      [a + w * 0.75, h * 0.5, _lfsSine]
    );
  }
  pts.push([1, 0, 0]);
  return pts;
}

function _lfsRandomSteps(n, seed) {
  const r = _lfsRng(seed);
  return _lfsSteps(Array.from({ length: n }, () => Math.round(r() * 8) / 8));
}

function _lfsRandomLine(n, seed, curve) {
  const r = _lfsRng(seed);
  const first = Math.round(r() * 16) / 16;
  const pts = [[0, first, curve]];
  for (let i = 1; i < n; i++) {
    pts.push([i / n, Math.round(r() * 16) / 16, i % 2 ? -curve : curve]);
  }
  pts.push([1, first, 0]);
  return pts;
}

function _lfsAccel(humps) {
  const pts = [];
  let x = 0;
  const total = (1 - Math.pow(0.7, humps)) / 0.3;
  for (let i = 0; i < humps; i++) {
    const w = Math.pow(0.7, i) / total;
    pts.push([x, 0, _lfsSine], [x + w / 2, 1, -_lfsSine]);
    x += w;
  }
  pts.push([1, 0, 0]);
  return pts;
}

const _lfsUp = (n) => Array.from({ length: n }, (_, i) => i / (n - 1));

export const LFO_SHAPE_FOLDERS = Object.freeze([
  {
    folder: 'Basic',
    shapes: [
      { name: 'Default', pts: [[0, 0, 0], [0.5, 1, 0], [1, 0, 0]] },
      { name: 'Sine', pts: _lfsWobble(1) },
      { name: 'Saw Down', pts: [[0, 1, 0], [1, 0, 0]] },
      { name: 'Saw Up', pts: [[0, 0, 0], [1, 1, 0]] },
      { name: 'Square', pts: [[0, 1, 0], [0.5, 1, 0], [0.5, 0, 0], [1, 0, 0]] },
      { name: 'Pulse 25', pts: [[0, 1, 0], [0.25, 1, 0], [0.25, 0, 0], [1, 0, 0]] },
      { name: 'Half Sine', pts: [[0, 0, _lfsSine], [0.5, 1, -_lfsSine], [1, 0, 0]] },
      { name: 'Exp Down', pts: [[0, 1, 0.7], [1, 0, 0]] },
      { name: 'Exp Up', pts: [[0, 0, -0.7], [1, 1, 0]] },
      { name: 'Log Up', pts: [[0, 0, 0.7], [1, 1, 0]] },
    ],
  },
  {
    folder: 'Sidechain',
    shapes: [
      { name: 'SC Classic', pts: [[0, 0, 0], [0.06, 0, -0.6], [0.6, 1, 0], [1, 1, 0]] },
      { name: 'SC Tight', pts: [[0, 0, -0.3], [0.25, 1, 0], [1, 1, 0]] },
      { name: 'SC Long', pts: [[0, 0, -0.75], [0.9, 1, 0], [1, 1, 0]] },
      { name: 'SC Hold', pts: [[0, 0, 0], [0.1875, 0, -0.4], [0.5, 1, 0], [1, 1, 0]] },
      { name: 'SC Smooth', pts: [[0, 0, -0.6], [0.3, 0.5, 0.6], [0.6, 1, 0], [1, 1, 0]] },
      { name: 'SC Pre-Duck', pts: [[0, 0, -0.5], [0.45, 1, 0], [0.85, 1, -0.6], [1, 0, 0]] },
      { name: 'SC Offbeat', pts: [[0, 1, 0.5], [0.5, 0, -0.5], [1, 1, 0]] },
      { name: 'SC Double', pts: [[0, 0, -0.5], [0.3, 1, 0], [0.5, 1, 0], [0.5, 0, -0.5], [0.8, 1, 0], [1, 1, 0]] },
    ],
  },
  {
    folder: 'Stairs',
    shapes: [
      { name: 'Stairs Up 4', grid: [4, 3], pts: _lfsSteps(_lfsUp(4)) },
      { name: 'Stairs Up 8', grid: [8, 7], pts: _lfsSteps(_lfsUp(8)) },
      { name: 'Stairs Up 16', grid: [16, 15], pts: _lfsSteps(_lfsUp(16)) },
      { name: 'Stairs Down 4', grid: [4, 3], pts: _lfsSteps(_lfsUp(4).reverse()) },
      { name: 'Stairs Down 8', grid: [8, 7], pts: _lfsSteps(_lfsUp(8).reverse()) },
      { name: 'Pyramid 8', grid: [8, 4], pts: _lfsSteps([0, 0.25, 0.5, 0.75, 1, 0.75, 0.5, 0.25]) },
      { name: 'Arp Major', grid: [8, 12], pts: _lfsSteps([0, 4, 7, 12, 7, 4, 0, 7].map((s) => s / 12)) },
      { name: 'Arp Minor', grid: [8, 12], pts: _lfsSteps([0, 3, 7, 10, 12, 10, 7, 3].map((s) => s / 12)) },
      { name: 'Octaves', grid: [4, 2], pts: _lfsSteps([0, 1, 0.5, 1]) },
    ],
  },
  {
    folder: 'Gates',
    shapes: [
      { name: 'Gate 1/4', grid: [8, 8], pts: _lfsGates([1, 1, 1, 1], 0.5) },
      { name: 'Gate 1/8', grid: [16, 8], pts: _lfsGates([1, 1, 1, 1, 1, 1, 1, 1], 0.5) },
      { name: 'Gate 1/16', grid: [32, 8], pts: _lfsGates(new Array(16).fill(1), 0.5) },
      { name: 'Trance 1', grid: [16, 8], pts: _lfsGates([1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 0, 1, 1], 0.75) },
      { name: 'Trance 2', grid: [16, 8], pts: _lfsGates([1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 1, 0, 1], 0.75) },
      { name: 'Trance 3-3-2', grid: [8, 8], pts: _lfsGates([1, 0, 0, 1, 0, 0, 1, 0], 0.75) },
      { name: 'Gate Decay 8', grid: [8, 8], pts: _lfsGates(new Array(8).fill(1), 1, 0.5, 0) },
      { name: 'Gate Accent', grid: [8, 4], pts: _lfsGates([1, 0.5, 0.5, 0.5, 1, 0.5, 0.75, 0.5], 0.5) },
      { name: 'Chop Fade', grid: [8, 8], pts: _lfsGates(_lfsUp(8).map((v) => 0.125 + v * 0.875), 0.5) },
    ],
  },
  {
    folder: 'Wobbles',
    shapes: [
      { name: 'Wobble x2', grid: [8, 8], pts: _lfsWobble(2) },
      { name: 'Wobble x3', grid: [12, 8], pts: _lfsWobble(3) },
      { name: 'Wobble x4', grid: [16, 8], pts: _lfsWobble(4) },
      { name: 'Wobble Decay', grid: [16, 8], pts: _lfsWobble(4, 0.7) },
      { name: 'Growl', pts: [[0, 0, 0], [0.25, 1, 0.4], [1, 0, 0]] },
      { name: 'Wub Accel', pts: _lfsAccel(5) },
      { name: 'Yoi', pts: [[0, 0.2, _lfsSine], [0.2, 1, -0.3], [0.5, 0.35, 0.3], [0.75, 0.7, -0.5], [1, 0.2, 0]] },
      { name: 'Triplet Wub', grid: [12, 8], pts: [[0, 1, 0.6], [0.3333, 0, 0], [0.3333, 1, 0.6], [0.6667, 0, 0], [0.6667, 1, 0.6], [1, 0, 0]] },
    ],
  },
  {
    folder: 'Ramps & Plucks',
    shapes: [
      { name: 'Pluck Fast', pts: [[0, 1, 0.85], [0.4, 0, 0], [1, 0, 0]] },
      { name: 'Pluck Slow', pts: [[0, 1, 0.6], [1, 0, 0]] },
      { name: 'Double Pluck', pts: [[0, 1, 0.7], [0.5, 0, 0], [0.5, 1, 0.7], [1, 0, 0]] },
      { name: 'Triple Pluck', grid: [12, 8], pts: [[0, 1, 0.7], [0.3333, 0, 0], [0.3333, 0.8, 0.7], [0.6667, 0, 0], [0.6667, 0.6, 0.7], [1, 0, 0]] },
      { name: 'Attack Decay', pts: [[0, 0, 0], [0.0625, 1, 0.6], [1, 0, 0]] },
      { name: 'Swell', pts: [[0, 0, -0.7], [0.875, 1, 0], [1, 0, 0]] },
      { name: 'Reverse Pluck', pts: [[0, 0, -0.8], [1, 1, 0]] },
      { name: 'Ramp Hold', pts: [[0, 0, 0], [0.5, 1, 0], [1, 1, 0]] },
      { name: 'Hold Drop', pts: [[0, 1, 0], [0.5, 1, 0.5], [1, 0, 0]] },
      { name: 'Zigzag', pts: [[0, 0, 0], [0.25, 1, 0], [0.5, 0.25, 0], [0.75, 0.75, 0], [1, 0, 0]] },
    ],
  },
  {
    folder: 'Random',
    shapes: [
      { name: 'Random Steps 8', grid: [8, 8], pts: _lfsRandomSteps(8, 11) },
      { name: 'Random Steps 16', grid: [16, 8], pts: _lfsRandomSteps(16, 23) },
      { name: 'Random Steps 12', grid: [12, 8], pts: _lfsRandomSteps(12, 5) },
      { name: 'Random Lines 8', grid: [8, 16], pts: _lfsRandomLine(8, 31, 0) },
      { name: 'Random Glide 8', grid: [8, 16], pts: _lfsRandomLine(8, 47, 0.5) },
      { name: 'Random Glide 16', grid: [16, 16], pts: _lfsRandomLine(16, 59, 0.5) },
    ],
  },
]);

// reference-style FX page: MAIN / BUS 1 / BUS 2 racks, list view, add/remove/reorder/bypass,
// per-module displays, mix and level, rack and module presets.

import { PARAM_META, FX_MODULE_NAMES, FX_SPLIT_NAMES, DIST_TYPE_NAMES, FILTER_TYPE_NAMES } from './params.js';
import { FX_MODULE_PRESETS } from './fx-presets.js';
import { mountPresetBar } from './ui-preset-sheet.js';
import { SC_F, scParam, SC_MODE_NAMES, SC_SHAPE_NAMES, SC_DURATION_NAMES, SC_TARGET_NAMES, SC_AUDIO_SOURCES, SC_TELE_BASE, MOD_SOURCE_NAMES } from './params.js';
import { makeCollapsible } from './ui-shell.js';

const FXUI_COUNT = 13;
const FXUI_BUS_NAMES = ['MAIN', 'BUS 1', 'BUS 2'];
const FXUI_USER_KEY = 'bass-synth-fx-rack-presets';
const FXUI_USER_MOD_KEY = 'bass-synth-fx-module-presets';
const FXUI_DIVS = ['1/32', '1/16', '1/8', '1/4', '1/2', '1 bar'];
const FXUI_PRE_DIVS = ['1/64', '1/32', '1/16', '1/8', '1/4', '1/2'];
const FXUI_RATE_DIVS = ['1/16', '1/8', '1/4', '1/2', '1 bar', '2 bars', '4 bars'];
const fxuiFmtKt = (v) => Math.round(v * 100) + '%';

const fxuiOrderId = (i) => (i < 11 ? 1400 + i : 2048 + i - 11);
const fxuiSplitId = (m) => (m < 11 ? 1420 + m : 2055 + m - 11);
const fxuiBypassId = (m) => 2000 + m;
const fxuiLevelId = (m) => 2016 + m;
const fxuiBusId = (m) => 2032 + m;

const fxuiFmtMorph = (v) => (v < 0.03 ? 'LP' : v > 0.97 ? 'HP' : Math.abs(v - 0.5) < 0.03 ? 'BP' : v < 0.5 ? 'LP>BP' : 'BP>HP');
const fxuiFmtScale = (v) => (Math.abs(v - 4 / 3) < 0.012 ? 'Trip' : Math.abs(v - 1.5) < 0.012 ? 'Dot' : 'x' + v.toFixed(2));
const fxuiFmtPan = (v) => (Math.abs(v) < 0.01 ? 'C' : v < 0 ? Math.round(-v * 100) + 'L' : Math.round(v * 100) + 'R');
const fxuiFmtRatio = (v) => v.toFixed(1) + ':1';
const fxuiFmtHz = (v) => (v >= 1000 ? (v / 1000).toFixed(2) + 'k' : (v >= 100 ? Math.round(v) : v.toFixed(1)) + 'Hz');
const fxuiFmtLpf = (v) => (v >= 19900 ? 'OFF' : fxuiFmtHz(v));
const fxuiFmtHpf = (v) => (v <= 20.5 ? 'OFF' : fxuiFmtHz(v));
const fxuiFmtQ = (v) => v.toFixed(2);
const fxuiFmtMs1 = (v) => v.toFixed(1) + 'ms';

// Control rows: ['k', id, label, format] knob · ['t', id, label] toggle · ['g', id, names, label] segmented ·
// ['m', id, names, label] menu with < > · ['s', id, names, label] select · ['n', id, min, max, label] stepper ·
// ['h', text] group heading. A trailing function decides visibility from the current values.
export const FXUI_MODULES = [
  {
    name: 'DISTORTION', color: '#ff6b4a', on: 270, mix: 273, disp: 'dist',
    ctl: [
      ['m', 271, DIST_TYPE_NAMES, 'MODE'],
      ['g', 2070, ['OFF', 'PRE', 'POST'], 'FILTER'],
      ['k', 2071, 'TYPE', fxuiFmtMorph, (g) => g(2070) >= 0.5],
      ['k', 2072, 'FREQ', null, (g) => g(2070) >= 0.5],
      ['k', 2073, 'Q', fxuiFmtQ, (g) => g(2070) >= 0.5],
      ['k', 2161, 'KEY TRK', fxuiFmtKt, (g) => g(2070) >= 0.5],
      ['k', 272, 'DRIVE'],
      ['k', 274, 'SUB SAFE', (v) => (v <= 25 ? 'OFF' : fxuiFmtHz(v))],
    ],
  },
  {
    name: 'HYPER / DIMENSION', color: '#f5d400', on: 275, mix: 0,
    ctl: [
      ['h', 'HYPER'],
      ['k', 2076, 'RATE'],
      ['n', 2077, 0, 7, 'UNISON'],
      ['k', 277, 'DETUNE'],
      ['t', 2078, 'RETRIG'],
      ['k', 276, 'MIX'],
      ['h', 'DIMENSION'],
      ['k', 278, 'SIZE'],
      ['k', 279, 'MIX'],
    ],
  },
  {
    name: 'COMPRESSOR · MULTIBAND', color: '#75c240', on: 280, mix: 281, disp: 'ott',
    ctl: [
      ['k', 282, 'TIME'],
      ['k', 2080, 'X-LOW'],
      ['k', 2081, 'X-HIGH'],
      ['k', 2082, 'L'],
      ['k', 2083, 'M'],
      ['k', 2084, 'H'],
    ],
  },
  {
    name: 'DELAY', color: '#b25efc', on: 283, mix: 286, disp: 'delay',
    ctl: [
      ['g', 2086, ['NORMAL', 'PING-PONG', 'TAP>DELAY'], 'MODE'],
      ['t', 2091, 'BPM'],
      ['t', 2087, 'LINK'],
      ['k', 284, 'TIME L', null, (g) => g(2091) < 0.5],
      ['s', 2092, FXUI_DIVS, 'TIME L', (g) => g(2091) >= 0.5],
      ['k', 2088, 'L SCALE', fxuiFmtScale],
      ['k', 2090, 'TIME R', null, (g) => g(2091) < 0.5 && g(2087) < 0.5],
      ['s', 2093, FXUI_DIVS, 'TIME R', (g) => g(2091) >= 0.5 && g(2087) < 0.5],
      ['k', 2089, 'R SCALE', fxuiFmtScale],
      ['k', 285, 'FEEDBACK'],
      ['k', 2094, 'FREQ'],
      ['k', 2095, 'Q'],
    ],
  },
  {
    name: 'CHORUS', color: '#2ba6e1', on: 1440, mix: 1443,
    ctl: [
      ['t', 2152, 'BPM'],
      ['k', 1441, 'RATE', null, (g) => g(2152) < 0.5],
      ['s', 2153, FXUI_RATE_DIVS, 'RATE', (g) => g(2152) >= 0.5],
      ['k', 2158, 'SWING', fxuiFmtKt, (g) => g(2152) >= 0.5],
      ['k', 2098, 'DELAY 1', fxuiFmtMs1],
      ['k', 2099, 'DELAY 2', fxuiFmtMs1],
      ['k', 1442, 'DEPTH'],
      ['k', 2100, 'FEEDBACK'],
      ['k', 2101, 'LPF', fxuiFmtLpf],
    ],
  },
  {
    name: 'FLANGER', color: '#2ba6e1', on: 1445, mix: 1449,
    ctl: [
      ['t', 2154, 'BPM'],
      ['k', 1446, 'RATE', null, (g) => g(2154) < 0.5],
      ['s', 2155, FXUI_RATE_DIVS, 'RATE', (g) => g(2154) >= 0.5],
      ['k', 2159, 'SWING', fxuiFmtKt, (g) => g(2154) >= 0.5],
      ['k', 1447, 'DEPTH'], ['k', 1448, 'FEEDBACK'], ['k', 2104, 'PHASE'],
    ],
  },
  {
    name: 'PHASER', color: '#3fd0c9', on: 1450, mix: 1454,
    ctl: [
      ['t', 2156, 'BPM'],
      ['k', 1451, 'RATE', null, (g) => g(2156) < 0.5],
      ['s', 2157, FXUI_RATE_DIVS, 'RATE', (g) => g(2156) >= 0.5],
      ['k', 2160, 'SWING', fxuiFmtKt, (g) => g(2156) >= 0.5],
      ['n', 2106, 2, 12, 'POLES'],
      ['k', 1452, 'DEPTH'],
      ['k', 2107, 'FREQ'],
      ['k', 1453, 'FEEDBACK'],
      ['k', 2108, 'PHASE'],
    ],
  },
  {
    name: 'REVERB', color: '#b25efc', on: 1455, mix: 1459,
    ctl: [
      ['k', 2110, 'LO CUT'],
      ['k', 2111, 'HI CUT'],
      ['k', 1456, 'SIZE'],
      ['t', 2150, 'BPM'],
      ['k', 2112, 'PRE-DLY', null, (g) => g(2150) < 0.5],
      ['s', 2151, FXUI_PRE_DIVS, 'PRE-DLY', (g) => g(2150) >= 0.5],
      ['k', 1457, 'DAMP'],
      ['k', 1458, 'WIDTH'],
    ],
  },
  {
    name: 'COMPRESSOR', color: '#75c240', on: 1460, mix: 2062, disp: 'comp',
    ctl: [
      ['k', 1461, 'THRESH'],
      ['k', 1462, 'RATIO', fxuiFmtRatio],
      ['k', 1463, 'ATTACK', (v) => (v < 10 ? v.toFixed(1) : Math.round(v)) + 'ms'],
      ['k', 1464, 'RELEASE'],
      ['k', 1465, 'GAIN'],
      ['t', 2163, 'COMP MIX'],
    ],
  },
  {
    name: 'EQUALIZER', color: '#eab308', on: 1470, mix: 0, disp: 'eq',
    ctl: [
      ['g', 2116, ['SHELF', 'PEAK', 'HP'], 'LOW'],
      ['k', 1472, 'FREQ'],
      ['k', 2117, 'Q', fxuiFmtQ],
      ['k', 1471, 'GAIN', null, (g) => g(2116) < 1.5],
      ['h', 'MID'],
      ['k', 1474, 'FREQ'],
      ['k', 1475, 'Q', fxuiFmtQ],
      ['k', 1473, 'GAIN'],
      ['g', 2118, ['SHELF', 'PEAK', 'LP'], 'HIGH'],
      ['k', 1477, 'FREQ'],
      ['k', 2119, 'Q', fxuiFmtQ],
      ['k', 1476, 'GAIN', null, (g) => g(2118) < 1.5],
    ],
  },
  {
    name: 'BODE', color: '#ff6b8b', on: 1480, mix: 1483,
    ctl: [['k', 1481, 'SHIFT', (v) => (v > 0 ? '+' : '') + Math.round(v) + 'Hz'], ['k', 1482, 'FEED']],
  },
  {
    name: 'FILTER', color: '#2ba6e1', on: 2053, mix: 2132, disp: 'filter',
    ctl: [
      ['m', 2126, FILTER_TYPE_NAMES, 'TYPE'],
      ['k', 2127, 'CUTOFF'],
      ['k', 2128, 'RES'],
      ['k', 2129, 'DRIVE'],
      ['k', 2130, 'VAR'],
      ['k', 2162, 'KEY TRK', fxuiFmtKt],
    ],
  },
  {
    name: 'UTILITY', color: '#9aa9b5', on: 2054, mix: 2144,
    ctl: [
      ['t', 2136, 'INV L'],
      ['t', 2137, 'INV R'],
      ['k', 2138, 'LPF', fxuiFmtLpf],
      ['k', 2139, 'HPF', fxuiFmtHpf],
      ['t', 2140, 'MONO BASS'],
      ['k', 2141, 'FREQ', null, (g) => g(2140) >= 0.5],
      ['k', 2142, 'WIDTH'],
      ['k', 2143, 'PAN', fxuiFmtPan],
    ],
  },
];

export function fxuiModuleIds(m) {
  const d = FXUI_MODULES[m];
  const ids = [];
  for (let i = 0; i < d.ctl.length; i++) if (d.ctl[i][0] !== 'h') ids.push(d.ctl[i][1]);
  if (d.mix) ids.push(d.mix);
  ids.push(fxuiLevelId(m), fxuiSplitId(m));
  return ids;
}

// Every id a rack preset owns (not the fixed output stage: mono-below 287 and splitter crossover 1431).
function fxuiRackIds() {
  const ids = [];
  for (let m = 0; m < FXUI_COUNT; m++) {
    ids.push(FXUI_MODULES[m].on, fxuiBypassId(m), fxuiBusId(m), ...fxuiModuleIds(m));
  }
  for (let i = 0; i < FXUI_COUNT; i++) ids.push(fxuiOrderId(i));
  ids.push(2058, 2059, 2060, 2061);
  return ids;
}

function fxuiLoadStore(key) {
  try {
    const v = JSON.parse(window.localStorage.getItem(key) || '[]');
    return Array.isArray(v) ? v : [];
  } catch (_) {
    return [];
  }
}

function fxuiSaveStore(key, list) {
  try {
    window.localStorage.setItem(key, JSON.stringify(list));
    return true;
  } catch (_) {
    return false;
  }
}

// --- display math -------------------------------------------------------------------------

function fxuiShape(x, kind, drive) {
  const gain = 1 + drive * 14;
  switch (kind) {
    case 0: return (Math.tanh(x * (1 + drive * 8) + 0.15 * drive) - Math.tanh(0.15 * drive)) / (1 + drive * 1.4);
    case 1: return Math.tanh(x * gain) / (1 + drive * 1.2);
    case 2: return Math.max(-1, Math.min(1, x * gain)) * 0.85;
    case 3: {
      const g = x * (1 + drive * 10);
      return (g >= 0 ? Math.tanh(g * 1.2) : Math.tanh(g * 0.55) * 0.85) / (1 + drive * 1.1);
    }
    case 4: return Math.sin(x * (1 + drive * 6) * Math.PI * 0.5) * 0.85;
    case 5: {
      const levels = Math.max(2.5, Math.min(32, 32 - drive * 28));
      return Math.max(-1, Math.min(1, Math.round(x * levels) / levels));
    }
    case 6: {
      const t = (((x * (1 + drive * 8) * 0.25 + 0.25) % 1) + 1) % 1;
      return (1 - 4 * Math.abs(t - 0.5)) * 0.85;
    }
    case 7: return Math.abs(x * gain) > 0.35 ? Math.sign(x) * 0.6 : 0;
    case 8: {
      const steps = Math.max(2, Math.round(40 / (1 + drive * 39)));
      return Math.round(x * steps) / steps;
    }
    case 9: {
      const g = x * (1 + drive * 10);
      return (g >= 0 ? (1.5 * g) / (1 + g) : Math.tanh(g * 2) * 0.6) / (1 + drive * 0.8);
    }
    case 10: {
      const g = Math.tanh(x * (1 + drive * 6));
      return (g + (Math.abs(g) - g) * (0.5 + 0.5 * drive)) * 0.8;
    }
    default: return Math.sin(Math.PI * Math.tanh(x * (1 + drive * 8))) * 0.85;
  }
}

// RBJ biquad, kind: 0 low shelf, 1 peak, 2 high shelf, 3 high pass, 4 low pass (same as the engine)
function fxuiBiquad(kind, freq, q, gainDb) {
  const sr = 48000;
  const a = Math.pow(10, gainDb / 40);
  const w = 2 * Math.PI * Math.max(0.0005, Math.min(0.45, freq / sr));
  const sn = Math.sin(w);
  const cs = Math.cos(w);
  const alpha = sn / (2 * Math.max(0.1, q));
  let c;
  if (kind === 1) c = [1 + alpha * a, -2 * cs, 1 - alpha * a, 1 + alpha / a, -2 * cs, 1 - alpha / a];
  else if (kind === 3) c = [(1 + cs) / 2, -(1 + cs), (1 + cs) / 2, 1 + alpha, -2 * cs, 1 - alpha];
  else if (kind === 4) c = [(1 - cs) / 2, 1 - cs, (1 - cs) / 2, 1 + alpha, -2 * cs, 1 - alpha];
  else {
    const k = 2 * Math.sqrt(a) * alpha;
    c = kind === 0
      ? [a * (a + 1 - (a - 1) * cs + k), 2 * a * (a - 1 - (a + 1) * cs), a * (a + 1 - (a - 1) * cs - k), a + 1 + (a - 1) * cs + k, -2 * (a - 1 + (a + 1) * cs), a + 1 + (a - 1) * cs - k]
      : [a * (a + 1 + (a - 1) * cs + k), -2 * a * (a - 1 + (a + 1) * cs), a * (a + 1 + (a - 1) * cs - k), a + 1 - (a - 1) * cs + k, 2 * (a - 1 - (a + 1) * cs), a + 1 - (a - 1) * cs - k];
  }
  return c;
}

function fxuiBiquadDb(c, freq) {
  const w = (2 * Math.PI * freq) / 48000;
  const c1 = Math.cos(w);
  const s1 = Math.sin(w);
  const c2 = Math.cos(2 * w);
  const s2 = Math.sin(2 * w);
  const nr = c[0] + c[1] * c1 + c[2] * c2;
  const ni = -(c[1] * s1 + c[2] * s2);
  const dr = c[3] + c[4] * c1 + c[5] * c2;
  const di = -(c[4] * s1 + c[5] * s2);
  return 10 * Math.log10(Math.max(1e-12, (nr * nr + ni * ni) / (dr * dr + di * di)));
}

// 2-pole state-variable magnitudes (lp, bp normalised, hp) at f for cutoff fc and damping k = 1/Q
function fxuiSvfMag(f, fc, k) {
  const w = f / fc;
  const den = Math.sqrt((1 - w * w) * (1 - w * w) + k * w * k * w) || 1e-9;
  return [1 / den, (k * w) / den, (w * w) / den];
}

const fxuiXToHz = (t) => 20 * Math.pow(1000, t);
const fxuiDb = (lin) => 20 * Math.log10(Math.max(1e-6, lin));

function fxuiDrawCurve(g, w, h, color, dbAt, range) {
  g.strokeStyle = 'rgba(255,255,255,0.08)';
  g.lineWidth = 1;
  g.beginPath();
  g.moveTo(0, h / 2);
  g.lineTo(w, h / 2);
  for (const f of [100, 1000, 10000]) {
    const x = (Math.log(f / 20) / Math.log(1000)) * w;
    g.moveTo(x, 0);
    g.lineTo(x, h);
  }
  g.stroke();
  g.beginPath();
  for (let i = 0; i <= w; i += 2) {
    const db = Math.max(-range, Math.min(range, dbAt(fxuiXToHz(i / w))));
    const y = h / 2 - (db / range) * (h / 2 - 3);
    if (i === 0) g.moveTo(i, y);
    else g.lineTo(i, y);
  }
  g.strokeStyle = color;
  g.lineWidth = 2;
  g.stroke();
  g.lineTo(w, h);
  g.lineTo(0, h);
  g.closePath();
  g.globalAlpha = 0.14;
  g.fillStyle = color;
  g.fill();
  g.globalAlpha = 1;
}

const FXUI_DRAW = {
  dist(g, w, h, get, color) {
    const kind = Math.round(get(271));
    const drive = get(272);
    const half = get(2070) >= 0.5 ? w / 2 : w;
    g.strokeStyle = 'rgba(255,255,255,0.08)';
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(0, h / 2);
    g.lineTo(half, h / 2);
    g.moveTo(half / 2, 0);
    g.lineTo(half / 2, h);
    g.stroke();
    g.beginPath();
    for (let i = 0; i <= half; i += 1) {
      const x = (i / half) * 2 - 1;
      const y = h / 2 - Math.max(-1, Math.min(1, fxuiShape(x, kind, drive))) * (h / 2 - 3);
      if (i === 0) g.moveTo(i, y);
      else g.lineTo(i, y);
    }
    g.strokeStyle = color;
    g.lineWidth = 2;
    g.stroke();
    if (half < w) {
      const t = get(2071);
      const fc = get(2072);
      const k = 1 / Math.max(0.5, get(2073));
      g.save();
      g.translate(half + 4, 0);
      fxuiDrawCurve(g, w - half - 4, h, '#ffb09c', (f) => {
        const m = fxuiSvfMag(f, fc, k);
        return fxuiDb(t < 0.5 ? m[0] + (m[1] - m[0]) * t * 2 : m[1] + (m[2] - m[1]) * (t * 2 - 1));
      }, 30);
      g.restore();
    }
  },
  eq(g, w, h, get, color) {
    const lo = fxuiBiquad([0, 1, 3][Math.round(get(2116))] || 0, get(1472), get(2117), get(1471));
    const mid = fxuiBiquad(1, get(1474), get(1475), get(1473));
    const hi = fxuiBiquad([2, 1, 4][Math.round(get(2118))] || 2, get(1477), get(2119), get(1476));
    fxuiDrawCurve(g, w, h, color, (f) => fxuiBiquadDb(lo, f) + fxuiBiquadDb(mid, f) + fxuiBiquadDb(hi, f), 20);
  },
  delay(g, w, h, get, color) {
    const fc = get(2094);
    const width = 0.25 + get(2095) * 7;
    const fh = fc * Math.pow(2, -width);
    const fl = fc * Math.pow(2, width);
    fxuiDrawCurve(g, w, h, color, (f) => fxuiDb((f / fh) / Math.sqrt(1 + (f / fh) * (f / fh)) / Math.sqrt(1 + (f / fl) * (f / fl))), 24);
  },
  filter(g, w, h, get, color) {
    const name = FILTER_TYPE_NAMES[Math.round(get(2126))] || '';
    const fc = get(2127);
    const k = 2 - get(2128) * 1.9;
    const steep = /24|18/.test(name) ? 2 : 1;
    const pick = /HP/.test(name) ? 2 : /BP/.test(name) ? 1 : /Notch/.test(name) ? 3 : /Peak/.test(name) ? 4 : 0;
    fxuiDrawCurve(g, w, h, color, (f) => {
      const m = fxuiSvfMag(f, fc, k);
      const v = pick === 3 ? Math.abs(m[0] - m[2]) : pick === 4 ? 1 + m[1] / k : m[pick];
      return fxuiDb(v) * steep;
    }, 30);
  },
  comp(g, w, h, get, color, tel) {
    const thr = get(1461);
    const ratio = Math.max(1, get(1462));
    const gain = get(1465);
    const mw = 12;
    const cw = w - mw - 4;
    const px = (db) => ((db + 60) / 60) * cw;
    const py = (db) => h - ((Math.max(-60, Math.min(6, db)) + 60) / 66) * h;
    g.strokeStyle = 'rgba(255,255,255,0.08)';
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(px(-60), py(-60));
    g.lineTo(px(0), py(0));
    g.moveTo(px(thr), 0);
    g.lineTo(px(thr), h);
    g.stroke();
    g.beginPath();
    g.moveTo(px(-60), py(-60 + gain));
    g.lineTo(px(thr), py(thr + gain));
    g.lineTo(px(0), py(thr - thr / ratio + gain));
    g.strokeStyle = color;
    g.lineWidth = 2;
    g.stroke();
    const gr = tel && tel.length > 826 ? Math.max(0, Math.min(24, tel[826])) : 0;
    g.fillStyle = '#12171b';
    g.fillRect(w - mw, 0, mw, h);
    g.fillStyle = '#ff6b4a';
    g.fillRect(w - mw, 0, mw, (gr / 24) * h);
  },
  ott(g, w, h, get, color, tel) {
    const xl = (Math.log(get(2080) / 20) / Math.log(1000)) * w;
    const xh = (Math.log(get(2081) / 20) / Math.log(1000)) * w;
    const edges = [0, xl, xh, w];
    const act = tel && tel.length > 827 ? Math.max(-12, Math.min(12, tel[827])) : 0;
    for (let b = 0; b < 3; b++) {
      const db = get(2082 + b);
      const y = h / 2 - (db / 12) * (h / 2 - 4);
      g.fillStyle = color;
      g.globalAlpha = 0.18;
      g.fillRect(edges[b] + 1, Math.min(y, h / 2), edges[b + 1] - edges[b] - 2, Math.abs(y - h / 2) || 1);
      g.globalAlpha = 1;
      g.fillRect(edges[b] + 1, y - 1, edges[b + 1] - edges[b] - 2, 2);
    }
    g.strokeStyle = 'rgba(255,255,255,0.1)';
    g.beginPath();
    g.moveTo(0, h / 2);
    g.lineTo(w, h / 2);
    g.stroke();
    g.fillStyle = act >= 0 ? '#c8dd40' : '#ff6b4a';
    const ay = h / 2 - (act / 12) * (h / 2 - 2);
    g.fillRect(w - 5, Math.min(ay, h / 2), 4, Math.abs(ay - h / 2) || 1);
  },
};

// ctx: { engine, registerSync, mountParamKnob, makeSelect, makeToggle, makeStepper, openEq }
export function mountFxRack(parent, ctx) {
  const { engine, registerSync, mountParamKnob, makeSelect, makeToggle, makeStepper } = ctx;
  const markModDest = ctx.markModDest || ((e) => e);
  const get = (id) => engine.getParam(id);
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const btn = (cls, text, label) => {
    const b = el('button', cls, text);
    b.type = 'button';
    if (label) {
      b.setAttribute('aria-label', label);
      b.title = label;
    }
    return b;
  };

  const card = el('section', 's2-panel s2-fxr');
  card.dataset.section = 'fx';
  const body = el('div', 's2-fxr-body');
  card.appendChild(body);

  // --- side: bus tabs, preset bar, list view ---
  const side = el('div', 's2-fxr-side');
  const tabs = el('div', 's2-fxr-tabs');
  tabs.setAttribute('role', 'tablist');
  const tabBtns = [];
  let curBus = 0;
  for (let b = 0; b < 3; b++) {
    const t = btn('s2-fxr-tab', '', `${FXUI_BUS_NAMES[b]} rack`);
    t.setAttribute('role', 'tab');
    t.appendChild(el('span', 's2-fxr-tab-name', FXUI_BUS_NAMES[b]));
    t.appendChild(el('span', 's2-fxr-tab-n'));
    t.addEventListener('click', () => {
      curBus = b;
      syncRack(true);
    });
    tabs.appendChild(t);
    tabBtns.push(t);
  }
  side.appendChild(tabs);

  const bar = el('div', 's2-fxr-bar');
  const addBtn = btn('s2-toggle s2-fxr-add', '+ FX', 'Add FX module');
  const presetSel = el('select', 's2-select s2-fxr-preset');
  presetSel.setAttribute('aria-label', 'FX rack preset');
  const saveBtn = btn('s2-toggle s2-fxr-save', 'SAVE', 'Save FX rack preset');
  const rackMenuBtn = btn('s2-toggle s2-fxr-more', '⋯', 'FX rack menu');
  bar.appendChild(addBtn);
  bar.appendChild(presetSel);
  bar.appendChild(saveBtn);
  bar.appendChild(rackMenuBtn);
  const bypAll = btn('s2-toggle s2-fxr-bypall', 'BYP ALL', 'Bypass every module of this rack');
  bypAll.addEventListener('click', () => engine.setParam(2164 + curBus, get(2164 + curBus) >= 0.5 ? 0 : 1, true));
  bar.appendChild(bypAll);
  side.appendChild(bar);
  const factoryBar = mountPresetBar(side, {
    label: 'FACTORY RACKS',
    title: 'FX RACK PRESETS',
    list: () => engine.listFactoryPresets(0),
    apply: (i) => {
      applying = true;
      engine.applyFactoryPreset(0, i);
      applying = false;
      curBus = 0;
      presetSel.value = 'custom';
      syncRack(true);
    },
  });
  factoryBar.el.classList.add('s2-fxr-factory');

  const list = el('div', 's2-fxr-list');
  list.setAttribute('role', 'list');
  const dropLine = el('div', 's2-fxr-drop');
  dropLine.hidden = true;
  list.appendChild(dropLine);
  const listEmpty = el('div', 's2-fxr-list-empty', 'No modules');
  list.appendChild(listEmpty);
  side.appendChild(list);

  const busCtl = el('div', 's2-fxr-busctl');
  const busCtlKnobs = [el('div', 's2-fxr-busknobs'), el('div', 's2-fxr-busknobs')];
  for (let b = 0; b < 2; b++) {
    mountParamKnob(busCtlKnobs[b], 2058 + b * 2, { label: 'SEND', size: 46, color: '#2ba6e1' });
    mountParamKnob(busCtlKnobs[b], 2059 + b * 2, { label: 'LEVEL', size: 46, color: '#9aa9b5' });
    busCtl.appendChild(busCtlKnobs[b]);
  }
  busCtl.appendChild(el('div', 's2-fxr-hint', 'SEND feeds this bus from the synth mix. The bus runs beside MAIN and is summed at the output.'));
  side.appendChild(busCtl);
  body.appendChild(side);

  // --- rack ---
  const rack = el('div', 's2-fxr-rack');
  const rackEmpty = el('div', 's2-fxr-empty');
  rackEmpty.appendChild(el('div', '', 'Empty rack'));
  const rackEmptyAdd = btn('s2-toggle s2-fxr-add', '+ ADD FX MODULE', 'Add FX module');
  rackEmpty.appendChild(rackEmptyAdd);
  rack.appendChild(rackEmpty);
  body.appendChild(rack);

  // --- foot: fixed output stage + scope ---
  const foot = el('div', 's2-fxr-foot');
  foot.appendChild(el('div', 's2-fxr-foot-title', 'OUTPUT'));
  const footKnobs = el('div', 's2-fxr-busknobs');
  mountParamKnob(footKnobs, 287, { label: 'MONO <', size: 46, color: '#2ba6e1', format: (v) => (v <= 25 ? 'OFF' : fxuiFmtHz(v)) });
  mountParamKnob(footKnobs, 1431, { label: 'BAND X', size: 46, color: '#2ba6e1' });
  foot.appendChild(footKnobs);
  const eqBtn = btn('s2-toggle is-cyan s2-fxr-eq', 'DYNAMIC EQ →', 'Open Dynamic EQ editor');
  eqBtn.addEventListener('click', () => ctx.openEq && ctx.openEq());
  foot.appendChild(eqBtn);
  const scopeCanvas = el('canvas', 's2-scope-canvas');
  scopeCanvas.width = 220;
  scopeCanvas.height = 42;
  foot.appendChild(scopeCanvas);
  body.appendChild(foot);
  parent.appendChild(card);

  // --- state helpers ---
  const inRack = (m) => get(FXUI_MODULES[m].on) >= 0.5;
  const busOf = (m) => Math.max(0, Math.min(2, Math.round(get(fxuiBusId(m)))));
  function readOrder() {
    const seen = new Set();
    const order = [];
    for (let i = 0; i < FXUI_COUNT; i++) {
      const m = Math.round(get(fxuiOrderId(i)));
      if (m >= 0 && m < FXUI_COUNT && !seen.has(m)) {
        seen.add(m);
        order.push(m);
      }
    }
    for (let m = 0; m < FXUI_COUNT; m++) if (!seen.has(m)) order.push(m);
    return order;
  }
  function writeOrder(order) {
    for (let i = 0; i < FXUI_COUNT; i++) engine.setParam(fxuiOrderId(i), order[i], false);
  }
  const visibleModules = () => readOrder().filter((m) => inRack(m) && busOf(m) === curBus);

  let applying = false;
  function markCustom() {
    if (!applying && presetSel.value !== 'custom') presetSel.value = 'custom';
  }

  // --- popup menu ---
  let menu = null;
  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }
  document.addEventListener('pointerdown', (e) => {
    if (menu && !menu.contains(e.target)) closeMenu();
  }, true);
  function openMenu(anchor, title, build) {
    closeMenu();
    const m = el('div', 's2-knob-menu s2-fxr-menu');
    m.appendChild(el('div', 's2-knob-menu-title', title));
    const item = (label, fn, opts) => {
      const b = btn('s2-toggle s2-menu-item' + (opts && opts.active ? ' is-active' : ''), label);
      if (opts && opts.color) b.style.borderLeft = `3px solid ${opts.color}`;
      b.disabled = !!(opts && opts.disabled);
      b.addEventListener('click', () => {
        closeMenu();
        fn();
      });
      m.appendChild(b);
      return b;
    };
    const head = (text) => m.appendChild(el('div', 's2-fxr-menu-head', text));
    build(item, head, m);
    document.body.appendChild(m);
    const r = anchor.getBoundingClientRect();
    const mw = m.offsetWidth;
    const mh = m.offsetHeight;
    m.style.left = Math.max(6, Math.min(window.innerWidth - mw - 6, r.left)) + 'px';
    m.style.top = Math.max(6, r.bottom + mh + 8 > window.innerHeight ? Math.min(window.innerHeight - mh - 6, r.top - mh - 6) : r.bottom + 6) + 'px';
    menu = m;
  }

  // --- rack operations ---
  function addModule(m) {
    engine.pushUndo();
    const order = readOrder().filter((x) => x !== m);
    order.push(m);
    writeOrder(order);
    engine.setParam(fxuiBusId(m), curBus, false);
    engine.setParam(fxuiBypassId(m), 0, false);
    engine.setParam(FXUI_MODULES[m].on, 1, false);
    syncRack(false);
    const box = boxes[m];
    if (box && box.scrollIntoView) box.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  }
  function removeModule(m) {
    engine.setParam(FXUI_MODULES[m].on, 0, true);
  }
  function initModule(m) {
    engine.pushUndo();
    const ids = fxuiModuleIds(m);
    for (let i = 0; i < ids.length; i++) if (PARAM_META[ids[i]]) engine.setParam(ids[i], PARAM_META[ids[i]].default, false);
  }
  function moveModule(m, dir) {
    const vis = visibleModules();
    const i = vis.indexOf(m);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= vis.length) return;
    vis[i] = vis[j];
    vis[j] = m;
    commitVisibleOrder(vis);
  }
  // Rewrite the global order so the modules of this rack appear in `vis` order, others keep their slots.
  function commitVisibleOrder(vis) {
    const set = new Set(vis);
    const order = readOrder();
    let k = 0;
    for (let i = 0; i < order.length; i++) if (set.has(order[i])) order[i] = vis[k++];
    engine.pushUndo();
    writeOrder(order);
    syncRack(false);
  }
  function openAddMenu(anchor) {
    openMenu(anchor, `Add to ${FXUI_BUS_NAMES[curBus]}`, (item) => {
      for (let m = 0; m < FXUI_COUNT; m++) {
        const here = inRack(m);
        item(FXUI_MODULES[m].name + (here ? `  (${FXUI_BUS_NAMES[busOf(m)]})` : ''), () => addModule(m), { color: FXUI_MODULES[m].color, disabled: here });
      }
    });
  }
  addBtn.addEventListener('click', () => openAddMenu(addBtn));
  rackEmptyAdd.addEventListener('click', () => openAddMenu(rackEmptyAdd));

  // --- presets ---
  const rackIds = fxuiRackIds();
  function snapshotRack() {
    const v = {};
    for (let i = 0; i < rackIds.length; i++) v[rackIds[i]] = get(rackIds[i]);
    return v;
  }
  function resetRack() {
    for (let i = 0; i < rackIds.length; i++) {
      const meta = PARAM_META[rackIds[i]];
      if (meta) engine.setParam(rackIds[i], meta.default, false);
    }
    for (let m = 0; m < FXUI_COUNT; m++) engine.setParam(FXUI_MODULES[m].on, 0, false);
  }
  function applyFactory(p) {
    applying = true;
    engine.pushUndo();
    resetRack();
    const order = [];
    const chains = [p.main || [], p.bus1 || [], p.bus2 || []];
    for (let b = 0; b < 3; b++) {
      for (let i = 0; i < chains[b].length; i++) {
        const m = chains[b][i][0];
        const vals = chains[b][i][1] || {};
        order.push(m);
        engine.setParam(fxuiBusId(m), b, false);
        Object.keys(vals).forEach((id) => engine.setParam(Number(id), vals[id], false));
        engine.setParam(FXUI_MODULES[m].on, 1, false);
      }
    }
    for (let m = 0; m < FXUI_COUNT; m++) if (!order.includes(m)) order.push(m);
    writeOrder(order);
    if (p.set) Object.keys(p.set).forEach((id) => engine.setParam(Number(id), p.set[id], false));
    applying = false;
    curBus = 0;
    syncRack(true);
  }
  function applyValues(values) {
    applying = true;
    engine.pushUndo();
    resetRack();
    Object.keys(values).forEach((id) => {
      if (rackIds.includes(Number(id))) engine.setParam(Number(id), values[id], false);
    });
    applying = false;
    syncRack(true);
  }
  function fillPresetSelect(selected) {
    presetSel.innerHTML = '';
    const opt = (value, text, parentEl) => {
      const o = el('option', '', text);
      o.value = value;
      (parentEl || presetSel).appendChild(o);
    };
    opt('custom', 'Custom');
    opt('init', 'Init');
    const user = fxuiLoadStore(FXUI_USER_KEY);
    if (user.length) {
      const ug = el('optgroup');
      ug.label = 'User';
      for (let i = 0; i < user.length; i++) opt('u' + i, user[i].name, ug);
      presetSel.appendChild(ug);
    }
    presetSel.value = selected || 'custom';
  }
  presetSel.addEventListener('change', () => {
    const v = presetSel.value;
    factoryBar.clear();
    if (v === 'init') applyFactory({ main: [] });
    else if (v[0] === 'u') {
      const u = fxuiLoadStore(FXUI_USER_KEY)[Number(v.slice(1))];
      if (u) applyValues(u.values);
    }
    presetSel.value = v;
  });
  function saveRackPreset() {
    const name = (window.prompt('FX rack preset name', 'My FX Rack') || '').trim();
    if (!name) return;
    const user = fxuiLoadStore(FXUI_USER_KEY).filter((u) => u.name !== name);
    user.push({ name, values: snapshotRack() });
    user.sort((a, b) => a.name.localeCompare(b.name));
    if (!fxuiSaveStore(FXUI_USER_KEY, user)) return;
    fillPresetSelect('u' + user.findIndex((u) => u.name === name));
  }
  saveBtn.addEventListener('click', saveRackPreset);
  let busClipboard = null;
  rackMenuBtn.addEventListener('click', () => {
    openMenu(rackMenuBtn, `${FXUI_BUS_NAMES[curBus]} rack`, (item, head) => {
      const vis = visibleModules();
      item('Save FX Rack Preset', saveRackPreset);
      item('Bypass All On / Off', () => {
        engine.pushUndo();
        const anyOn = vis.some((m) => get(fxuiBypassId(m)) < 0.5);
        vis.forEach((m) => engine.setParam(fxuiBypassId(m), anyOn ? 1 : 0, false));
      }, { disabled: !vis.length });
      item('Cut FX Bus', () => {
        busClipboard = vis.slice();
      }, { disabled: !vis.length });
      item(`Paste FX Bus${busClipboard ? ` (${busClipboard.length})` : ''}`, () => {
        engine.pushUndo();
        busClipboard.forEach((m) => engine.setParam(fxuiBusId(m), curBus, false));
        busClipboard = null;
        syncRack(false);
      }, { disabled: !busClipboard });
      item('Clear FX Bus', () => {
        engine.pushUndo();
        vis.forEach((m) => engine.setParam(FXUI_MODULES[m].on, 0, false));
      }, { disabled: !vis.length });
      const user = fxuiLoadStore(FXUI_USER_KEY);
      if (user.length) head('Delete user preset');
      user.forEach((u, i) => item('× ' + u.name, () => {
        const next = fxuiLoadStore(FXUI_USER_KEY);
        next.splice(i, 1);
        fxuiSaveStore(FXUI_USER_KEY, next);
        fillPresetSelect('custom');
      }));
    });
  });
  fillPresetSelect('custom');

  function openModuleMenu(m, anchor) {
    const d = FXUI_MODULES[m];
    openMenu(anchor, d.name, (item, head, root) => {
      const apply = (vals) => {
        engine.pushUndo();
        Object.keys(vals).forEach((id) => engine.setParam(Number(id), vals[id], false));
      };
      const factory = FX_MODULE_PRESETS[m] || [];
      if (factory.length) head('Factory');
      factory.forEach((p) => item(p.name, () => apply(p.v)));
      const user = fxuiLoadStore(FXUI_USER_MOD_KEY).filter((u) => u.module === m);
      if (user.length) head('User');
      user.forEach((u) => item(u.name, () => apply(u.values)));
      head('Module');
      item('Save FX Preset', () => {
        const name = (window.prompt(`${d.name} preset name`, 'My ' + FX_MODULE_NAMES[m]) || '').trim();
        if (!name) return;
        const all = fxuiLoadStore(FXUI_USER_MOD_KEY).filter((u) => !(u.module === m && u.name === name));
        const values = {};
        fxuiModuleIds(m).forEach((id) => {
          values[id] = get(id);
        });
        all.push({ module: m, name, values });
        fxuiSaveStore(FXUI_USER_MOD_KEY, all);
      });
      item('Init Module', () => initModule(m));
      head('Move to rack');
      const row = el('div', 's2-fxr-seg');
      for (let b = 0; b < 3; b++) {
        const t = btn('s2-toggle' + (busOf(m) === b ? ' is-active' : ''), FXUI_BUS_NAMES[b]);
        t.addEventListener('click', () => {
          closeMenu();
          engine.setParam(fxuiBusId(m), b, true);
        });
        row.appendChild(t);
      }
      root.appendChild(row);
      head('Process band (crossover: BAND X)');
      const band = makeSelect(fxuiSplitId(m), FX_SPLIT_NAMES, 's2-fxr-band');
      band.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} splitter`);
      root.appendChild(band);
      item('Remove FX Module', () => removeModule(m));
    });
  }

  // --- module strips ---
  const boxes = [];
  const rows = [];
  const redraws = [];
  const scDraws = [];
  let dirty = new Set();
  let rafId = 0;
  function scheduleDraw(m) {
    dirty.add(m);
    if (rafId) return;
    rafId = requestAnimationFrame(() => {
      rafId = 0;
      const d = dirty;
      dirty = new Set();
      d.forEach((k) => redraws[k] && redraws[k](null));
    });
  }

  function bypassButton(m, cls) {
    const b = btn('s2-fxr-byp ' + cls, '', `Bypass ${FX_MODULE_NAMES[m]}`);
    b.addEventListener('click', (e) => {
      e.stopPropagation();
      engine.setParam(fxuiBypassId(m), get(fxuiBypassId(m)) >= 0.5 ? 0 : 1, true);
    });
    return markModDest(b, fxuiBypassId(m));
  }

  function buildControl(m, c, grid) {
    const d = FXUI_MODULES[m];
    const kind = c[0];
    let node = null;
    if (kind === 'h') {
      node = el('div', 's2-fxr-group', c[1]);
    } else if (kind === 'k') {
      const k = mountParamKnob(grid, c[1], { label: c[2], size: 46, color: d.color, format: c[3] || undefined });
      node = k.el;
    } else if (kind === 't') {
      node = el('div', 's2-fxr-cell');
      const t = makeToggle(c[1], c[2], '');
      t.classList.add('s2-fxr-tog');
      node.appendChild(t);
    } else if (kind === 'n') {
      node = el('div', 's2-fxr-cell');
      node.appendChild(el('div', 'knob-label', c[4]));
      const st = makeStepper(c[1], c[2], c[3]);
      st.classList.add('s2-fxr-step');
      node.appendChild(st);
    } else if (kind === 's') {
      node = el('div', 's2-fxr-cell');
      node.appendChild(el('div', 'knob-label', c[3]));
      const s = makeSelect(c[1], c[2], 's2-fxr-sel');
      s.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} ${c[3]}`);
      node.appendChild(s);
    } else if (kind === 'g') {
      node = el('div', 's2-fxr-wide');
      node.appendChild(el('div', 'knob-label', c[3]));
      const seg = el('div', 's2-fxr-seg');
      const bs = c[2].map((name, i) => {
        const b = btn('s2-toggle', name, `${FX_MODULE_NAMES[m]} ${c[3]} ${name}`);
        b.addEventListener('click', () => engine.setParam(c[1], i, true));
        seg.appendChild(b);
        return b;
      });
      const sync = () => {
        const v = Math.round(get(c[1]));
        bs.forEach((b, i) => {
          b.classList.toggle('is-active', i === v);
          b.setAttribute('aria-pressed', i === v ? 'true' : 'false');
        });
      };
      registerSync(c[1], sync);
      sync();
      node.appendChild(markModDest(seg, c[1]));
    } else if (kind === 'm') {
      node = el('div', 's2-fxr-wide s2-fxr-mode');
      node.appendChild(el('div', 'knob-label', c[3]));
      const line = el('div', 's2-fxr-modeline');
      const step = (dir) => {
        const n = c[2].length;
        engine.setParam(c[1], (Math.round(get(c[1])) + dir + n) % n, true);
      };
      const prev = btn('s2-step-btn', '◀', `Previous ${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      prev.addEventListener('click', () => step(-1));
      const next = btn('s2-step-btn', '▶', `Next ${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      next.addEventListener('click', () => step(1));
      const s = makeSelect(c[1], c[2], 's2-fxr-sel');
      s.setAttribute('aria-label', `${FX_MODULE_NAMES[m]} ${c[3].toLowerCase()}`);
      line.appendChild(prev);
      line.appendChild(s);
      line.appendChild(next);
      node.appendChild(line);
    }
    if (node && node.parentNode !== grid) grid.appendChild(node);
    return node;
  }

  for (let m = 0; m < FXUI_COUNT; m++) {
    const d = FXUI_MODULES[m];
    const box = el('div', 's2-fx-mod');
    box.dataset.fx = String(m);
    box.style.setProperty('--fx-color', d.color);
    box.hidden = true;

    const head = el('div', 's2-fx-mod-head');
    head.appendChild(bypassButton(m, 'is-head'));
    head.appendChild(el('span', 's2-fxr-name', d.name));
    const tools = el('div', 's2-fx-tools');
    const up = btn('s2-step-btn', '▲', `Move ${FX_MODULE_NAMES[m]} earlier`);
    up.addEventListener('click', () => moveModule(m, -1));
    const down = btn('s2-step-btn', '▼', `Move ${FX_MODULE_NAMES[m]} later`);
    down.addEventListener('click', () => moveModule(m, 1));
    const more = btn('s2-step-btn s2-fxr-modmenu', '⋯', `${FX_MODULE_NAMES[m]} menu`);
    more.addEventListener('click', () => openModuleMenu(m, more));
    tools.appendChild(up);
    tools.appendChild(down);
    tools.appendChild(more);
    head.appendChild(tools);
    box.appendChild(head);

    const mbody = el('div', 's2-fxr-modbody');
    let canvas = null;
    if (d.disp) {
      canvas = el('canvas', 's2-fxr-disp');
      canvas.setAttribute('aria-hidden', 'true');
      mbody.appendChild(canvas);
    }
    const grid = el('div', 's2-fxr-ctl');
    const visFns = [];
    for (let i = 0; i < d.ctl.length; i++) {
      const c = d.ctl[i];
      const hasVis = c[0] !== 'h' && typeof c[c.length - 1] === 'function' && (c[0] !== 'k' || c.length === 5);
      const node = buildControl(m, hasVis ? c.slice(0, -1) : c, grid);
      if (hasVis) visFns.push([node, c[c.length - 1]]);
    }
    mbody.appendChild(grid);
    const out = el('div', 's2-fxr-out');
    if (d.mix) mountParamKnob(out, d.mix, { label: 'MIX', size: 46, color: '#dfe9f0' });
    mountParamKnob(out, fxuiLevelId(m), { label: 'LEVEL', size: 46, color: '#9aa9b5' });
    mbody.appendChild(out);
    box.appendChild(mbody);
    scDraws[m] = fxuiMountSc(ctx, m, d.color, box, head, mbody, el, btn);
    rack.appendChild(box);
    boxes.push(box);

    const syncVis = () => {
      for (let i = 0; i < visFns.length; i++) visFns[i][0].hidden = !visFns[i][1](get);
    };
    redraws[m] = (tel) => {
      if (!canvas || box.hidden || !canvas.clientWidth) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      const g = canvas.getContext('2d');
      if (!g) return;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.fillStyle = '#12171b';
      g.fillRect(0, 0, w, h);
      FXUI_DRAW[d.disp](g, w, h, get, d.color, tel || engine.getTelemetry());
    };
    const ids = fxuiModuleIds(m);
    for (let i = 0; i < ids.length; i++) {
      registerSync(ids[i], () => {
        syncVis();
        scheduleDraw(m);
        markCustom();
      });
    }
    syncVis();

    // list row
    const row = el('div', 's2-fxr-li');
    row.setAttribute('role', 'listitem');
    row.style.setProperty('--fx-color', d.color);
    row.hidden = true;
    const grip = el('span', 's2-fxr-grip', '≡');
    grip.title = 'Drag to reorder';
    row.appendChild(grip);
    const nameBtn = btn('s2-fxr-li-name', d.name, `Show ${d.name}`);
    nameBtn.addEventListener('click', () => {
      box.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
      boxes.forEach((b) => b.classList.toggle('is-focus', b === box));
    });
    row.appendChild(nameBtn);
    row.appendChild(bypassButton(m, 'is-list'));
    const rm = btn('s2-fxr-rm', '×', `Remove ${FX_MODULE_NAMES[m]}`);
    rm.addEventListener('click', () => removeModule(m));
    row.appendChild(rm);
    bindListDrag(grip, row, m);
    list.appendChild(row);
    rows.push(row);

    const syncBypass = () => {
      const off = get(fxuiBypassId(m)) >= 0.5;
      box.classList.toggle('is-bypassed', off);
      row.classList.toggle('is-bypassed', off);
      box.querySelectorAll('.s2-fxr-byp').forEach((b) => b.setAttribute('aria-pressed', off ? 'true' : 'false'));
      row.querySelectorAll('.s2-fxr-byp').forEach((b) => b.setAttribute('aria-pressed', off ? 'true' : 'false'));
    };
    registerSync(fxuiBypassId(m), () => {
      syncBypass();
      markCustom();
    });
    syncBypass();
    registerSync(d.on, () => {
      syncRack(false);
      markCustom();
    });
    registerSync(fxuiBusId(m), () => {
      syncRack(false);
      markCustom();
    });
  }
  for (let i = 0; i < FXUI_COUNT; i++) registerSync(fxuiOrderId(i), () => syncRack(false));
  for (let b = 0; b < 3; b++) registerSync(2164 + b, () => syncRackNow());

  function bindListDrag(grip, row, m) {
    let drag = null;
    const slotAt = (e) => {
      const vis = visibleModules();
      const horiz = getComputedStyle(list).flexDirection === 'row';
      const p = horiz ? e.clientX : e.clientY;
      let idx = 0;
      let edge = 0;
      for (let i = 0; i < vis.length; i++) {
        const r = rows[vis[i]];
        const b = r.getBoundingClientRect();
        const mid = horiz ? (b.left + b.right) / 2 : (b.top + b.bottom) / 2;
        const sameLine = horiz ? e.clientY >= b.top - 4 && e.clientY <= b.bottom + 4 : true;
        if (p > mid && (sameLine || e.clientY > b.bottom)) {
          idx = i + 1;
          edge = horiz ? r.offsetLeft + r.offsetWidth : r.offsetTop + r.offsetHeight;
        } else if (i === 0) {
          edge = horiz ? r.offsetLeft : r.offsetTop;
        }
      }
      const ref = rows[vis[Math.min(idx, vis.length - 1)]];
      return { idx, edge, horiz, top: ref ? ref.offsetTop : 0, height: ref ? ref.offsetHeight : 0 };
    };
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      drag = { idx: -1 };
      try {
        grip.setPointerCapture(e.pointerId);
      } catch (_) {}
      row.classList.add('is-dragging');
    });
    grip.addEventListener('pointermove', (e) => {
      if (!drag) return;
      const s = slotAt(e);
      drag.idx = s.idx;
      dropLine.hidden = false;
      dropLine.classList.toggle('is-h', s.horiz);
      if (s.horiz) {
        dropLine.style.left = `${s.edge - 1}px`;
        dropLine.style.top = `${s.top}px`;
        dropLine.style.height = `${s.height}px`;
      } else {
        dropLine.style.left = '';
        dropLine.style.height = '';
        dropLine.style.top = `${s.edge - 1}px`;
      }
    });
    const end = (commit) => {
      if (!drag) return;
      const idx = drag.idx;
      drag = null;
      row.classList.remove('is-dragging');
      dropLine.hidden = true;
      if (!commit || idx < 0) return;
      const vis = visibleModules();
      const from = vis.indexOf(m);
      const to = idx > from ? idx - 1 : idx;
      if (from < 0 || to === from) return;
      vis.splice(from, 1);
      vis.splice(to, 0, m);
      commitVisibleOrder(vis);
    };
    grip.addEventListener('pointerup', () => end(true));
    grip.addEventListener('pointercancel', () => end(false));
  }

  // --- structure sync: only touches the DOM when the visible set or its order really changed ---
  let lastSig = '';
  let syncQueued = false;
  function syncRackNow() {
    syncQueued = false;
    const order = readOrder();
    const vis = order.filter((m) => inRack(m) && busOf(m) === curBus);
    const counts = [0, 0, 0];
    for (let m = 0; m < FXUI_COUNT; m++) if (inRack(m)) counts[busOf(m)]++;
    for (let b = 0; b < 3; b++) {
      tabBtns[b].classList.toggle('is-active', b === curBus);
      tabBtns[b].setAttribute('aria-selected', b === curBus ? 'true' : 'false');
      tabBtns[b].lastChild.textContent = counts[b] ? String(counts[b]) : '';
    }
    busCtl.hidden = curBus === 0;
    const bypOn = get(2164 + curBus) >= 0.5;
    bypAll.classList.toggle('is-active', bypOn);
    bypAll.setAttribute('aria-pressed', bypOn ? 'true' : 'false');
    rack.classList.toggle('is-bus-bypassed', bypOn);
    busCtlKnobs[0].hidden = curBus !== 1;
    busCtlKnobs[1].hidden = curBus !== 2;
    const sig = curBus + '|' + vis.join(',');
    if (sig === lastSig) return;
    lastSig = sig;
    for (let m = 0; m < FXUI_COUNT; m++) {
      const show = vis.includes(m);
      boxes[m].hidden = !show;
      rows[m].hidden = !show;
    }
    for (let i = 0; i < vis.length; i++) {
      rack.appendChild(boxes[vis[i]]);
      list.appendChild(rows[vis[i]]);
    }
    rackEmpty.hidden = vis.length > 0;
    listEmpty.hidden = vis.length > 0;
    vis.forEach((m) => scheduleDraw(m));
  }
  function syncRack(now) {
    if (now) {
      syncRackNow();
      return;
    }
    if (syncQueued) return;
    syncQueued = true;
    Promise.resolve().then(syncRackNow);
  }
  syncRackNow();

  window.addEventListener('resize', () => {
    for (let m = 0; m < FXUI_COUNT; m++) if (!boxes[m].hidden) scheduleDraw(m);
  });

  let frame = 0;
  return {
    el: card,
    scopeCanvas,
    sync: () => {
      syncRack(true);
      for (let m = 0; m < FXUI_COUNT; m++) if (!boxes[m].hidden) scheduleDraw(m);
    },
    // Live meters (compressor gain reduction, multiband activity) at ~20 fps while the page is visible
    renderFrame: (telemetry) => {
      frame++;
      if (frame % 3 || card.offsetParent === null) return;
      for (let m = 0; m < FXUI_COUNT; m++) {
        if (boxes[m].hidden || !redraws[m]) continue;
        const cv = boxes[m].querySelector('.s2-fxr-disp');
        const stale = cv && cv.clientWidth && Math.abs(cv.width / Math.min(2, window.devicePixelRatio || 1) - cv.clientWidth) > 1;
        if (m === 8 || m === 2 || stale) redraws[m](telemetry);
        if (scDraws[m]) scDraws[m](telemetry);
      }
    },
  };
}

const FXSC_FMT = {
  pct: (v) => (v > 0 ? '+' : '') + Math.round(v * 100) + '%',
  ms: (v) => (v >= 100 ? Math.round(v) : v.toFixed(1)) + 'ms',
  db: (v) => (v > 0 ? '+' : '') + v.toFixed(1) + 'dB',
  pc: (v) => Math.round(v * 100) + '%',
};
// [field, label, modes it shows in (1 follow, 2 loop, 3 trigger), format]
const FXSC_KNOBS = [
  [SC_F.AMOUNT, 'AMOUNT', [1, 2, 3], FXSC_FMT.pct],
  [SC_F.THRESH, 'THRESH', [3], FXSC_FMT.db],
  [SC_F.ATTACK, 'ATTACK', [1], FXSC_FMT.ms],
  [SC_F.RELEASE, 'RELEASE', [1], FXSC_FMT.ms],
  [SC_F.HP, 'KEY HP', [1, 3], (v) => (v <= 20.5 ? 'OFF' : fxuiFmtHz(v))],
  [SC_F.LP, 'KEY LP', [1, 3], fxuiFmtLpf],
  [SC_F.GAIN, 'KEY GAIN', [1, 3], FXSC_FMT.db],
  [SC_F.DEPTH, 'DEPTH', [2, 3], FXSC_FMT.pc],
  [SC_F.RECOVERY, 'RECOVER', [2, 3], FXSC_FMT.pc],
  [SC_F.SMOOTH, 'SMOOTH', [2, 3], fxuiFmtMs1],
];

export function fxuiScSourceName(v) {
  const a = SC_AUDIO_SOURCES.find((x) => x[0] === v);
  return a ? a[1] : v >= 32 && v < 96 && MOD_SOURCE_NAMES[v - 32] ? MOD_SOURCE_NAMES[v - 32] : `#${v}`;
}

// AUDIO / MOD grouped source select writing `paramId`.
export function fxuiScSourceSelect(engine, registerSync, paramId, label, audio) {
  const sel = document.createElement('select');
  sel.className = 's2-select s2-fxsc-src';
  sel.setAttribute('aria-label', label);
  const group = (title, items) => {
    const g = document.createElement('optgroup');
    g.label = title;
    items.forEach(([v, n]) => {
      const o = document.createElement('option');
      o.value = String(v);
      o.textContent = n;
      g.appendChild(o);
    });
    sel.appendChild(g);
  };
  group('AUDIO', audio);
  group('MOD', MOD_SOURCE_NAMES.map((n, i) => [32 + i, n]).filter((x, i) => i > 0 && i < 64));
  sel.addEventListener('change', () => engine.setParam(paramId, Number(sel.value), true));
  const sync = () => {
    const sv = String(Math.round(engine.getParam(paramId)));
    if (![...sel.options].some((o) => o.value === sv)) {
      const o = document.createElement('option');
      o.value = sv;
      o.textContent = fxuiScSourceName(Number(sv));
      sel.appendChild(o);
    }
    sel.value = sv;
  };
  registerSync(paramId, sync);
  sync();
  return sel;
}

// Sidechain row of one rack module: SC button with lamp in the module header, collapsible controls
// and a preview drawn from the engine (curve export + telemetry).
function fxuiMountSc(ctx, m, color, box, head, mbody, el, btn) {
  const { engine, registerSync, mountParamKnob, makeSelect, makeToggle } = ctx;
  const id = (f) => scParam(m, f);
  const val = (f) => engine.getParam(id(f));
  const mode = () => Math.round(val(SC_F.MODE));
  const name = FX_MODULE_NAMES[m];

  const scBtn = btn('s2-fxsc-btn', 'SC', `${name} sidechain`);
  scBtn.appendChild(el('span', 's2-fxsc-led'));
  head.insertBefore(scBtn, head.querySelector('.s2-fx-tools'));

  const row = el('div', 's2-fxsc');
  const rhead = el('div', 's2-fxsc-head');
  rhead.appendChild(el('span', 's2-fxsc-title', 'SIDECHAIN'));
  const body = el('div', 's2-fxsc-body');
  row.appendChild(rhead);
  row.appendChild(body);
  box.insertBefore(row, mbody);

  const api = makeCollapsible(row, rhead, body, {
    id: `fxsc-${m}`,
    defaultOpen: false,
    summary: () => {
      const md = mode();
      if (!md) return 'OFF';
      const what = md === 2 ? SC_DURATION_NAMES[Math.round(val(SC_F.DURATION))] : fxuiScSourceName(Math.round(val(SC_F.SRC)));
      return `${SC_MODE_NAMES[md].toUpperCase()} · ${what}`;
    },
  });

  const top = el('div', 's2-fxsc-top');
  const modeSeg = el('div', 's2-fxr-seg s2-fxsc-mode');
  const modeBtns = SC_MODE_NAMES.map((n, i) => {
    const b = btn('s2-toggle', n.toUpperCase(), `${name} sidechain ${n}`);
    b.addEventListener('click', () => engine.setParam(id(SC_F.MODE), i, true));
    modeSeg.appendChild(b);
    return b;
  });
  top.appendChild(modeSeg);
  const srcCell = el('label', 's2-fxsc-cell s2-fxsc-srccell');
  srcCell.appendChild(el('span', 'knob-label', 'SOURCE'));
  srcCell.appendChild(fxuiScSourceSelect(engine, registerSync, id(SC_F.SRC), `${name} sidechain source`, SC_AUDIO_SOURCES));
  top.appendChild(srcCell);
  body.appendChild(top);

  const mid = el('div', 's2-fxsc-top');
  const tgtSeg = el('div', 's2-fxr-seg s2-fxsc-target');
  const tgtBtns = [...SC_TARGET_NAMES[m], 'Output'].map((n, i) => {
    const b = btn('s2-toggle', n.toUpperCase(), `${name} sidechain target ${n}`);
    b.addEventListener('click', () => engine.setParam(id(SC_F.TARGET), i, true));
    tgtSeg.appendChild(b);
    return b;
  });
  const tgtCell = el('div', 's2-fxsc-cell s2-fxsc-tgtcell');
  tgtCell.appendChild(el('span', 'knob-label', 'TARGET'));
  tgtCell.appendChild(tgtSeg);
  mid.appendChild(tgtCell);
  const listen = makeToggle(id(SC_F.LISTEN), 'LISTEN', '');
  listen.classList.add('s2-fxsc-listen');
  listen.setAttribute('aria-label', `${name} sidechain listen`);
  mid.appendChild(listen);
  body.appendChild(mid);

  const view = el('div', 's2-fxsc-view');
  const cv = el('canvas', 's2-fxsc-canvas');
  cv.setAttribute('aria-hidden', 'true');
  const readout = el('div', 's2-fxsc-gr', '0.0 dB');
  readout.setAttribute('aria-label', `${name} sidechain gain reduction`);
  view.appendChild(cv);
  view.appendChild(readout);
  body.appendChild(view);

  const grid = el('div', 's2-fxr-ctl s2-fxsc-ctl');
  const vis = [];
  const selCell = (f, names, label) => {
    const c = el('div', 's2-fxr-cell');
    c.appendChild(el('div', 'knob-label', label));
    const s = makeSelect(id(f), names, 's2-fxr-sel');
    s.setAttribute('aria-label', `${name} sidechain ${label.toLowerCase()}`);
    c.appendChild(s);
    grid.appendChild(c);
    vis.push([c, [2, 3]]);
  };
  selCell(SC_F.DURATION, SC_DURATION_NAMES, 'LENGTH');
  selCell(SC_F.SHAPE, SC_SHAPE_NAMES, 'SHAPE');
  FXSC_KNOBS.forEach(([f, label, modes, fmt]) => {
    const k = mountParamKnob(grid, id(f), { label, size: 46, color, format: fmt });
    vis.push([k.el, modes]);
  });
  body.appendChild(grid);

  const hist = new Float32Array(96);
  let curve = null;
  const sync = () => {
    const md = mode();
    const open = api.isOpen();
    row.hidden = !open && md === 0;
    scBtn.classList.toggle('is-on', md !== 0);
    scBtn.classList.toggle('is-open', open);
    scBtn.setAttribute('aria-pressed', open ? 'true' : 'false');
    modeBtns.forEach((b, i) => {
      b.classList.toggle('is-active', i === md);
      b.setAttribute('aria-pressed', i === md ? 'true' : 'false');
    });
    const t = Math.round(val(SC_F.TARGET));
    tgtBtns.forEach((b, i) => {
      b.classList.toggle('is-active', i === t);
      b.setAttribute('aria-pressed', i === t ? 'true' : 'false');
    });
    srcCell.hidden = md === 0 || md === 2;
    tgtCell.hidden = md === 0;
    listen.hidden = md === 0 || md === 2;
    view.hidden = md === 0;
    grid.hidden = md === 0;
    vis.forEach(([n, modes]) => {
      n.hidden = !modes.includes(md);
    });
    curve = md >= 2 && typeof engine.getScCurve === 'function' ? engine.getScCurve(m) : null;
    api.refreshSummary();
  };
  for (let f = 0; f < 16; f++) registerSync(id(f), sync);
  row.addEventListener('card-toggle', sync);
  scBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    api.toggle();
    sync();
    if (api.isOpen()) row.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
  });
  sync();

  return (tel) => {
    const md = mode();
    if (!md || !tel || tel.length < SC_TELE_BASE + 39) {
      scBtn.classList.remove('is-hot');
      return;
    }
    const gr = tel[SC_TELE_BASE + 3 * m];
    const pos = tel[SC_TELE_BASE + 3 * m + 2];
    scBtn.classList.toggle('is-hot', gr < -0.5);
    if (row.hidden || view.hidden || !api.isOpen() || !cv.clientWidth) return;
    readout.textContent = `${gr <= -0.05 ? gr.toFixed(1) : '0.0'} dB`;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = cv.clientWidth;
    const h = cv.clientHeight;
    if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
      cv.width = Math.round(w * dpr);
      cv.height = Math.round(h * dpr);
    }
    const g = cv.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = '#12171b';
    g.fillRect(0, 0, w, h);
    const floor = -24;
    const yOf = (db) => 2 + (Math.max(floor, Math.min(0, db)) / floor) * (h - 4);
    g.strokeStyle = 'rgba(255,255,255,0.08)';
    g.lineWidth = 1;
    g.beginPath();
    for (const db of [-6, -12, -18]) {
      g.moveTo(0, yOf(db) + 0.5);
      g.lineTo(w, yOf(db) + 0.5);
    }
    g.stroke();
    g.strokeStyle = color;
    g.lineWidth = 1.5;
    g.beginPath();
    const series = md >= 2 && curve ? curve : hist;
    if (series === hist) {
      hist.copyWithin(0, 1);
      hist[hist.length - 1] = gr;
    }
    for (let i = 0; i < series.length; i++) {
      const x = (i / (series.length - 1)) * w;
      if (i) g.lineTo(x, yOf(series[i]));
      else g.moveTo(x, yOf(series[i]));
    }
    g.stroke();
    if (series === curve) {
      const p = pos >= 2 ? pos - 2 : pos;
      if (p >= 0) {
        g.fillStyle = pos >= 2 ? '#ffd24a' : '#dfe9f0';
        g.fillRect(Math.min(w - 2, p * w), 0, 2, h);
      }
    } else {
      const key = tel[SC_TELE_BASE + 3 * m + 1];
      const kh = Math.max(0, Math.min(1, (key + 60) / 60)) * (h - 4);
      g.fillStyle = 'rgba(223,233,240,0.6)';
      g.fillRect(w - 4, h - 2 - kh, 3, kh);
    }
  };
}

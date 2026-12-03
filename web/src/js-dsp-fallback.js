// Compact CSP-Fallback DSP Engine (ONLY activated if the host iframe/browser CSP
// blocks WebAssembly compilation with "Wasm code generation disallowed by embedder").
// Mirrors the exact parameter IDs (0..751), 812-float telemetry layout, 7-band MASF EQ
// analytical curves, dynamic gain reduction, 8 presets, and Serum 2 bass synthesis so the
// web app stays 100% playable even inside strict-CSP preview iframes.

import { PARAM_META } from './params.js';

const FB_SPEC_BINS = 128;
const FB_TEL_LEN = 812;
const FB_TWO_PI = Math.PI * 2;
const FB_PATTERNS = [
  [29, -1, 29, 41, 29, 29, 32, -1, 29, -1, 34, 36, 29, 41, 34, 32],
  [26, 0, 0, 0, 0, 0, 29, 0, 31, 0, 0, 29, 24, 26, 29, 0],
  [28, 0, 0, 0, 31, 0, 28, 0, 35, 0, 33, 0, 28, 40, 31, 27],
  [31, 43, 31, 34, 38, 31, 43, 36, 31, 31, 41, 38, 34, 43, 36, 31],
];

function fbMidiToHz(n) {
  return 440 * Math.pow(2, (n - 69) / 12);
}
function fbNormToFreq(t) {
  return 20 * Math.pow(1000, Math.max(0, Math.min(1, t)));
}
function fbDesignBiquad(type, freq, q, gainDb, sr) {
  const f = Math.max(18, Math.min(sr * 0.45, freq));
  const Q = Math.max(0.15, Math.min(18, q || 0.707));
  const w0 = (FB_TWO_PI * f) / sr;
  const cw = Math.cos(w0);
  const sw = Math.sin(w0);
  const A = Math.pow(10, Math.max(-30, Math.min(30, gainDb)) / 40);
  const alpha = sw / (2 * Q);
  let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
  if (type === 7 || type === 9) {
    b0 = (1 + cw) * 0.5; b1 = -(1 + cw); b2 = (1 + cw) * 0.5;
    a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha;
  } else if (type === 8 || type === 10) {
    b0 = (1 - cw) * 0.5; b1 = 1 - cw; b2 = (1 - cw) * 0.5;
    a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha;
  } else if (type === 11) {
    b0 = alpha; b1 = 0; b2 = -alpha; a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha;
  } else if (type === 12) {
    b0 = 1; b1 = -2 * cw; b2 = 1; a0 = 1 + alpha; a1 = -2 * cw; a2 = 1 - alpha;
  } else if (type === 1 || type === 3) {
    if (Math.abs(gainDb) < 1e-4) return { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 };
    const s = 2 * Math.sqrt(A) * alpha;
    b0 = A * ((A + 1) - (A - 1) * cw + s);
    b1 = 2 * A * ((A - 1) - (A + 1) * cw);
    b2 = A * ((A + 1) - (A - 1) * cw - s);
    a0 = (A + 1) + (A - 1) * cw + s;
    a1 = -2 * ((A - 1) + (A + 1) * cw);
    a2 = (A + 1) + (A - 1) * cw - s;
  } else if (type === 2 || type === 4) {
    if (Math.abs(gainDb) < 1e-4) return { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 };
    const s = 2 * Math.sqrt(A) * alpha;
    b0 = A * ((A + 1) + (A - 1) * cw + s);
    b1 = -2 * A * ((A - 1) + (A + 1) * cw);
    b2 = A * ((A + 1) + (A - 1) * cw - s);
    a0 = (A + 1) - (A - 1) * cw + s;
    a1 = 2 * ((A - 1) - (A + 1) * cw);
    a2 = (A + 1) - (A - 1) * cw - s;
  } else {
    if (Math.abs(gainDb) < 1e-4) return { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 };
    b0 = 1 + alpha * A; b1 = -2 * cw; b2 = 1 - alpha * A;
    a0 = 1 + alpha / A; a1 = -2 * cw; a2 = 1 - alpha / A;
  }
  const inv = 1 / (a0 || 1);
  return { b0: b0 * inv, b1: b1 * inv, b2: b2 * inv, a1: a1 * inv, a2: a2 * inv };
}
function fbMagDb(c, freq, sr) {
  const w = Math.max(1e-5, Math.min(Math.PI - 1e-5, (FB_TWO_PI * freq) / sr));
  const cw = Math.cos(w), sw = Math.sin(w);
  const c2 = 2 * cw * cw - 1, s2 = 2 * sw * cw;
  const nr = c.b0 + c.b1 * cw + c.b2 * c2;
  const ni = -(c.b1 * sw + c.b2 * s2);
  const dr = 1 + c.a1 * cw + c.a2 * c2;
  const di = -(c.a1 * sw + c.a2 * s2);
  const m2 = (nr * nr + ni * ni) / Math.max(1e-18, dr * dr + di * di);
  return 10 * Math.log10(Math.max(1e-12, m2));
}

export class JsFallbackDsp {
  constructor(sampleRate) {
    this.sr = sampleRate || 44100;
    this.params = {};
    for (const k of Object.keys(PARAM_META)) {
      this.params[Number(k)] = PARAM_META[k].default;
    }
    this.telemetry = new Float32Array(FB_TEL_LEN);
    this.bandCurves = Array.from({ length: 7 }, () => new Float32Array(FB_SPEC_BINS));
    this.liveDb = new Float32Array(FB_SPEC_BINS).fill(-96);
    this.sourceDb = new Float32Array(FB_SPEC_BINS).fill(-42);
    this.targetDb = new Float32Array(FB_SPEC_BINS).fill(-48);
    this.scope = new Float32Array(128);
    this.scopeIdx = 0;

    this.active = false;
    this.held = false;
    this.note = 33;
    this.midi = 33;
    this.targetMidi = 33;
    this.vel = 0.9;
    this.env1 = 0;
    this.env2 = 0;
    this.phaseA = 0;
    this.phaseB = 0;
    this.phaseSub = 0;
    this.lfoPhase = [0, 0, 0, 0];
    this.ladL = [0, 0, 0, 0];
    this.ladR = [0, 0, 0, 0];
    this.eqStateL = Array.from({ length: 7 }, () => ({ z1: 0, z2: 0, env: 0, dyn: 0 }));
    this.eqStateR = Array.from({ length: 7 }, () => ({ z1: 0, z2: 0 }));
    this.eqCoeffs = Array.from({ length: 7 }, () => ({ b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 }));
    this.hpState = { z1: 0, z2: 0 };
    this.lpState = { z1: 0, z2: 0 };
    this.patStep = 0;
    this.patAcc = 0;
    this.kickAcc = 0;
    this.kickAge = 10;
    this.kickPhase = 0;
    this.kickMeter = 0;
    this.meterIn = 0;
    this.meterOut = 0;
    this.analyzingSource = false;
    this.analyzingTarget = false;
    this.sourceHasData = true;
    this.targetHasData = false;
    this.loadPreset(0);
  }

  getParam(id) {
    return this.params[id] !== undefined ? this.params[id] : 0;
  }

  setParam(id, val) {
    if (!Number.isFinite(val)) return;
    this.params[id] = val;
    if (id === 8 && val < 0.5) this.allNotesOff();
    if (id >= 400) this.refreshTelemetry();
  }

  noteOn(note, vel) {
    this.note = note & 127;
    this.targetMidi = this.note;
    if (!this.active) this.midi = this.targetMidi;
    this.vel = Math.max(0.05, Math.min(1, vel || 0.9));
    this.active = true;
    this.held = true;
    this.phaseSub = 0;
    this.env2 = 1.0;
  }

  noteOff(note) {
    if (this.held && this.note === (note & 127)) this.held = false;
  }

  allNotesOff() {
    this.held = false;
  }

  loadPreset(index) {
    for (const k of Object.keys(PARAM_META)) this.params[Number(k)] = PARAM_META[k].default;
    const idx = ((index | 0) % 8 + 8) % 8;
    const bankByPreset = [3, 6, 1, 2, 5, 4, 6, 7];
    const cutByPreset = [680, 380, 1800, 480, 340, 2000, 1500, 2400];
    this.params[102] = bankByPreset[idx];
    this.params[182] = cutByPreset[idx];
    this.params[183] = idx === 4 ? 0.72 : idx === 3 ? 0.58 : 0.3;
    this.params[6] = idx === 1 ? 1 : 0;
    this.params[7] = idx === 1 ? 1 : 0;
    this.params[409] = idx === 6 ? 1 : 0;
    this.params[720] = idx === 2 ? 1 : 0;
    this.params[721] = 3;
    // Enable default 3 dynamic bands
    this.params[500] = 1; this.params[501] = 1; this.params[502] = idx === 1 ? 115 : 65; this.params[503] = 2.0; this.params[508] = idx === 1 ? -16 : -3.5; this.params[519] = idx === 1 ? 1 : 0;
    this.params[560] = 1; this.params[561] = 0; this.params[562] = 240; this.params[563] = -1.5; this.params[568] = -5.5;
    this.params[620] = 1; this.params[621] = 0; this.params[622] = 1750; this.params[623] = 1.8; this.params[628] = 4.5;
    this.refreshTelemetry();
  }

  eqAction(action) {
    if (action === 0) {
      this.params[500] = 1; this.params[502] = 65; this.params[503] = 3.0;
      this.params[560] = 1; this.params[562] = 260; this.params[563] = -3.5;
      this.params[620] = 1; this.params[622] = 1800; this.params[623] = 2.5;
    } else if (action === 1) {
      this.params[500] = 1; this.params[502] = 85; this.params[503] = -1.0; this.params[508] = -8.0;
      this.params[560] = 1; this.params[562] = 320; this.params[563] = -1.5; this.params[568] = -6.0;
    } else if (action === 2) {
      this.params[590] = 1; this.params[592] = 920; this.params[594] = 7.0; this.params[593] = 0; this.params[598] = -9.0;
      this.params[650] = 1; this.params[652] = 2800; this.params[654] = 8.0; this.params[653] = 0; this.params[658] = -10.0;
    } else if (action === 3) {
      this.analyzingSource = !this.analyzingSource;
    } else if (action === 4) {
      this.analyzingTarget = !this.analyzingTarget;
      if (this.analyzingTarget) this.targetHasData = true;
    } else if (action === 5) {
      const tmp = this.sourceDb.slice();
      this.sourceDb.set(this.targetDb);
      this.targetDb.set(tmp);
    } else if (action === 6) {
      this.analyzingSource = false; this.analyzingTarget = false; this.targetHasData = false;
    } else if (action === 7) {
      for (let b = 0; b < 7; b++) {
        const g = this.params[500 + b * 30 + 3], d = this.params[500 + b * 30 + 8];
        this.params[500 + b * 30 + 3] = d; this.params[500 + b * 30 + 8] = g;
      }
    } else if (action === 8) {
      for (let b = 0; b < 7; b++) this.params[500 + b * 30 + 3] = -(this.params[500 + b * 30 + 3] || 0);
    } else if (action === 9) {
      for (let b = 0; b < 7; b++) {
        this.params[500 + b * 30] = b === 0 ? 1 : 0;
        this.params[500 + b * 30 + 3] = 0;
        this.params[500 + b * 30 + 8] = 0;
      }
    }
    this.refreshTelemetry();
  }

  getWtPreview(bank, frame) {
    const out = new Float32Array(64);
    const m = (frame || 0) / 15;
    for (let i = 0; i < 64; i++) {
      const p = i / 64;
      let v = Math.sin(FB_TWO_PI * p);
      if (bank === 1) v = Math.tanh((2 * p - 1) * (1.2 + m * 2));
      else if (bank === 2) v = Math.tanh(0.6 * v + 0.5 * Math.sin(FB_TWO_PI * (3 + m * 6) * p));
      else if (bank === 3) v = Math.tanh(0.5 * (2 * p - 1) + 0.5 * Math.sin(FB_TWO_PI * 2 * p + m * 3));
      else if (bank === 4) v = Math.sin(FB_TWO_PI * p + Math.sin(FB_TWO_PI * 2 * p) * (0.5 + m * 3.5));
      else if (bank === 5) v = (2 * p - 1) * (1 - 0.5 * m) + (p < 0.35 ? 0.5 : -0.5) * m;
      else if (bank === 6) v = Math.tanh(v + m * 0.6 * Math.sin(FB_TWO_PI * 2 * p) + m * 0.4 * Math.sin(FB_TWO_PI * 3 * p));
      else if (bank === 7) v = Math.sin((1 + m * 4) * Math.sin(FB_TWO_PI * p));
      else v = v * (1 - m) + (2 * p - 1) * m;
      out[i] = v;
    }
    return out;
  }

  processBlock(outL, outR) {
    const n = outL.length;
    const sr = this.sr;
    const bpm = this.params[1] || 128;
    const sp16 = (60 / bpm) * 0.25 * sr;
    const spBeat = (60 / bpm) * sr;
    const master = this.params[0] ?? 0.78;
    const patOn = (this.params[8] || 0) >= 0.5;
    const patIdx = ((this.params[9] || 0) | 0) % FB_PATTERNS.length;
    const kickSc = (this.params[6] || 0) >= 0.5;
    const kickAud = (this.params[7] || 0) >= 0.5;
    const eqOn = (this.params[400] ?? 1) >= 0.5;
    const dw = this.params[401] ?? 1;
    const shiftMul = Math.pow(2, (this.params[402] || 0) / 12);

    // Update EQ coefficients once per block
    const hpC = (this.params[412] || 0) >= 0.5 ? fbDesignBiquad(7, this.params[413] || 28, 0.707, 0, sr) : null;
    const lpC = (this.params[415] || 0) >= 0.5 ? fbDesignBiquad(8, this.params[416] || 16000, 0.707, 0, sr) : null;
    for (let b = 0; b < 7; b++) {
      const base = 500 + b * 30;
      if ((this.params[base] || 0) >= 0.5) {
        const f = (this.params[base + 2] || 500) * shiftMul;
        const g = ((this.params[base + 3] || 0) + this.eqStateL[b].dyn) * dw;
        this.eqCoeffs[b] = fbDesignBiquad(this.params[base + 1] || 0, f, this.params[base + 4] || 1, g, sr);
      }
    }

    const cutBase = this.params[182] || 1200;
    const res = Math.min(0.95, this.params[183] || 0.25);
    const drive = 1 + (this.params[184] || 0.2) * 3.5 + ((this.params[270] || 0) >= 0.5 ? (this.params[272] || 0.3) * 3 : 0);
    const lfoRate = (bpm / 60) * 1.0;

    for (let i = 0; i < n; i++) {
      if (patOn) {
        if (this.patAcc <= 0) {
          const note = FB_PATTERNS[patIdx][this.patStep];
          if (note < 0) this.held = false;
          else if (note > 0) this.noteOn(note, 0.92);
          this.patStep = (this.patStep + 1) & 15;
          this.patAcc += sp16;
        }
        this.patAcc -= 1;
      }

      let kickSig = 0;
      if (kickSc) {
        if (this.kickAcc <= 0) { this.kickAge = 0; this.kickPhase = 0; this.kickAcc += spBeat; }
        this.kickAcc -= 1;
        if (this.kickAge < 0.3) {
          const kf = 48 + 170 * Math.exp(-this.kickAge * 40);
          this.kickPhase = (this.kickPhase + kf / sr) % 1;
          kickSig = Math.sin(FB_TWO_PI * this.kickPhase) * Math.exp(-this.kickAge * 10);
          this.kickAge += 1 / sr;
        }
      }
      this.kickMeter = Math.max(this.kickMeter * 0.998, Math.abs(kickSig));

      this.midi += 0.008 * (this.targetMidi - this.midi);
      this.env1 += (this.held ? 0.006 : 0.0012) * ((this.held ? 1 : 0) - this.env1);
      this.env2 *= 0.9996;
      this.lfoPhase[0] = (this.lfoPhase[0] + lfoRate / sr) % 1;
      const lfo1 = 0.5 - 0.5 * Math.cos(FB_TWO_PI * this.lfoPhase[0]);

      let sL = 0, sR = 0;
      if (this.env1 > 1e-4) {
        const f0 = fbMidiToHz(this.midi + (this.params[4] || 0));
        const oscAFreq = f0 * Math.pow(2, this.params[103] || 0);
        const oscBFreq = f0 * Math.pow(2, (this.params[123] || 0) + 0.007);
        const subFreq = f0 * Math.pow(2, this.params[162] ?? -1);
        this.phaseA = (this.phaseA + oscAFreq / sr) % 1;
        this.phaseB = (this.phaseB + oscBFreq / sr) % 1;
        this.phaseSub = (this.phaseSub + subFreq / sr) % 1;

        const sawA = 2 * this.phaseA - 1;
        const sawB = 2 * this.phaseB - 1;
        const fm = Math.sin(FB_TWO_PI * this.phaseA + sawB * (0.6 + lfo1 * 2.2));
        const wt = this.params[106] || 0.4;
        const oscSig = (sawA * (1 - wt) + fm * wt) * (this.params[118] ?? 0.8);
        const subSig = (this.params[160] ?? 1) >= 0.5 ? Math.sin(FB_TWO_PI * this.phaseSub) * (this.params[163] ?? 0.7) : 0;

        // 4-pole ladder filter
        const cut = Math.max(40, Math.min(sr * 0.42, cutBase * Math.pow(2, this.env2 * 2.2 + lfo1 * 1.1)));
        const g = Math.min(0.85, (Math.PI * cut) / sr);
        let xL = Math.tanh((oscSig + sawB * 0.25) * drive - res * 3.2 * this.ladL[3]);
        let xR = Math.tanh((oscSig - sawB * 0.25) * drive - res * 3.2 * this.ladR[3]);
        for (let st = 0; st < 4; st++) {
          this.ladL[st] += g * ((st === 0 ? xL : this.ladL[st - 1]) - this.ladL[st]);
          this.ladR[st] += g * ((st === 0 ? xR : this.ladR[st - 1]) - this.ladR[st]);
        }
        const amp = this.env1 * this.env1 * this.vel * 0.55;
        sL = (this.ladL[3] + subSig) * amp;
        sR = (this.ladR[3] + subSig) * amp;
      }

      this.meterIn = Math.max(this.meterIn * 0.999, Math.abs(sL), Math.abs(sR));
      if (eqOn && dw > 1e-4) {
        if (hpC) {
          const y = hpC.b0 * sL + this.hpState.z1;
          this.hpState.z1 = hpC.b1 * sL - hpC.a1 * y + this.hpState.z2;
          this.hpState.z2 = hpC.b2 * sL - hpC.a2 * y;
          sL = y; sR = y;
        }
        if (lpC) {
          const y = lpC.b0 * sL + this.lpState.z1;
          this.lpState.z1 = lpC.b1 * sL - lpC.a1 * y + this.lpState.z2;
          this.lpState.z2 = lpC.b2 * sL - lpC.a2 * y;
          sL = y; sR = y;
        }
        for (let b = 0; b < 7; b++) {
          const base = 500 + b * 30;
          if ((this.params[base] || 0) < 0.5) continue;
          const stL = this.eqStateL[b], stR = this.eqStateR[b], c = this.eqCoeffs[b];
          const detSrc = (this.params[base + 19] || 0) >= 0.5 ? Math.abs(kickSig) : Math.max(Math.abs(sL), Math.abs(sR));
          stL.env += (detSrc > stL.env ? 0.01 : 0.0008) * (detSrc - stL.env);
          const db = 20 * Math.log10(Math.max(1e-5, stL.env));
          const thr = this.params[base + 9] ?? -24;
          const dg = this.params[base + 8] || 0;
          const over = Math.max(0, db - thr);
          stL.dyn = dg * Math.min(1, over / Math.max(12, -thr));
          const yL = c.b0 * sL + stL.z1;
          stL.z1 = c.b1 * sL - c.a1 * yL + stL.z2;
          stL.z2 = c.b2 * sL - c.a2 * yL;
          const yR = c.b0 * sR + stR.z1;
          stR.z1 = c.b1 * sR - c.a1 * yR + stR.z2;
          stR.z2 = c.b2 * sR - c.a2 * yR;
          sL = yL; sR = yR;
        }
      }
      const km = kickSc && kickAud ? kickSig * 0.52 : 0;
      const finL = Math.tanh(sL * master + km);
      const finR = Math.tanh(sR * master + km);
      outL[i] = finL;
      outR[i] = finR;
      this.meterOut = Math.max(this.meterOut * 0.999, Math.abs(finL), Math.abs(finR));
      this.scope[this.scopeIdx] = 0.5 * (finL + finR);
      this.scopeIdx = (this.scopeIdx + 1) & 127;
    }

    // Update lightweight synthetic live spectrum around played harmonics
    const f0 = fbMidiToHz(this.midi);
    const ampDb = 20 * Math.log10(Math.max(1e-5, this.meterOut));
    for (let i = 0; i < FB_SPEC_BINS; i++) {
      const f = fbNormToFreq(i / (FB_SPEC_BINS - 1));
      let energy = -92;
      if (this.meterOut > 0.002) {
        const oct = Math.log2(Math.max(0.25, f / f0));
        const roll = f > f0 ? -6.5 * oct : -18 * Math.abs(oct);
        const harm = 4.5 * Math.cos(FB_TWO_PI * (f / f0));
        energy = Math.max(-92, Math.min(0, ampDb - 6 + roll + (f < f0 * 8 ? harm : 0)));
      }
      this.liveDb[i] += 0.25 * (energy - this.liveDb[i]);
      if (this.analyzingTarget && this.meterOut > 0.01) {
        this.targetDb[i] += 0.08 * (this.liveDb[i] - this.targetDb[i]);
        this.targetHasData = true;
      }
    }
    this.refreshTelemetry();
  }

  refreshTelemetry() {
    const sr = this.sr;
    const dw = this.params[401] ?? 1;
    const shiftMul = Math.pow(2, (this.params[402] || 0) / 12);
    const hpC = (this.params[412] || 0) >= 0.5 ? fbDesignBiquad(7, this.params[413] || 28, 0.707, 0, sr) : null;
    const lpC = (this.params[415] || 0) >= 0.5 ? fbDesignBiquad(8, this.params[416] || 16000, 0.707, 0, sr) : null;
    const statCs = [];
    const liveCs = [];
    for (let b = 0; b < 7; b++) {
      const base = 500 + b * 30;
      if ((this.params[base] || 0) >= 0.5) {
        const f = (this.params[base + 2] || 500) * shiftMul;
        const g = (this.params[base + 3] || 0) * dw;
        const dg = this.eqStateL[b].dyn * dw;
        statCs.push(fbDesignBiquad(this.params[base + 1] || 0, f, this.params[base + 4] || 1, g, sr));
        liveCs.push(fbDesignBiquad(this.params[base + 1] || 0, f, this.params[base + 4] || 1, g + dg, sr));
        this.telemetry[768 + b] = dg;
        this.telemetry[775 + b] = f;
        this.telemetry[782 + b] = 20 * Math.log10(Math.max(1e-5, this.eqStateL[b].env));
      } else {
        statCs.push(null); liveCs.push(null);
        this.telemetry[768 + b] = 0;
        this.telemetry[775 + b] = this.params[base + 2] || 500;
        this.telemetry[782 + b] = -96;
      }
    }
    for (let i = 0; i < FB_SPEC_BINS; i++) {
      const f = fbNormToFreq(i / (FB_SPEC_BINS - 1));
      let sDb = 0, dDb = 0;
      if (hpC) { const v = fbMagDb(hpC, f, sr); sDb += v; dDb += v; }
      if (lpC) { const v = fbMagDb(lpC, f, sr); sDb += v; dDb += v; }
      for (let b = 0; b < 7; b++) {
        if (statCs[b]) {
          const sv = fbMagDb(statCs[b], f, sr);
          const dv = fbMagDb(liveCs[b], f, sr);
          sDb += sv; dDb += dv;
          this.bandCurves[b][i] = dv;
        } else {
          this.bandCurves[b][i] = 0;
        }
      }
      this.telemetry[i] = this.liveDb[i];
      this.telemetry[128 + i] = Math.max(-36, Math.min(36, sDb));
      this.telemetry[256 + i] = Math.max(-36, Math.min(36, dDb));
      this.telemetry[384 + i] = this.sourceDb[i];
      this.telemetry[512 + i] = this.targetDb[i];
      this.telemetry[640 + i] = this.scope[i];
    }
    this.telemetry[789] = this.lfoPhase[0];
    this.telemetry[793] = 0.5 - 0.5 * Math.cos(FB_TWO_PI * this.lfoPhase[0]);
    this.telemetry[797] = this.env1;
    this.telemetry[798] = this.env2;
    this.telemetry[800] = this.meterIn;
    this.telemetry[801] = this.meterIn;
    this.telemetry[802] = this.meterOut;
    this.telemetry[803] = this.meterOut;
    this.telemetry[804] = this.telemetry[768] + this.telemetry[770];
    this.telemetry[805] = fbMidiToHz(this.midi);
    this.telemetry[806] = this.kickMeter;
    this.telemetry[807] = this.patStep;
    this.telemetry[808] = this.analyzingSource ? 1 : 0;
    this.telemetry[809] = this.analyzingTarget ? 1 : 0;
    this.telemetry[810] = this.sourceHasData ? 1 : 0;
    this.telemetry[811] = this.targetHasData ? 1 : 0;
  }
}

export function createJsFallbackWasmShim() {
  // Single contiguous Float32 buffer mimicking WASM linear memory layout (in float offsets):
  // [0..2048): outL, [2048..4096): outR, [4096..4908): telemetry,
  // [4908..5804): 7x128 bandCurves, [5804..5868): wtPreview
  const heap = new Float32Array(6000);
  const memory = { buffer: heap.buffer };
  let dsp = null;
  const syncOut = () => {
    if (!dsp) return;
    heap.set(dsp.telemetry, 4096);
    for (let b = 0; b < 7; b++) {
      heap.set(dsp.bandCurves[b], 4908 + b * 128);
    }
  };
  const exports = {
    memory,
    engine_create(sr) {
      dsp = new JsFallbackDsp(sr);
      syncOut();
      return 1;
    },
    engine_destroy() {
      dsp = null;
    },
    engine_process(_ptr, frames) {
      if (!dsp) return;
      const n = Math.min(2048, frames | 0);
      dsp.processBlock(heap.subarray(0, n), heap.subarray(2048, 2048 + n));
      syncOut();
    },
    engine_out_l_ptr() { return 0; },
    engine_out_r_ptr() { return 2048 * 4; },
    engine_telemetry_ptr() { return 4096 * 4; },
    engine_telemetry_len() { return 812; },
    engine_refresh_telemetry() { if (dsp) { dsp.refreshTelemetry(); syncOut(); } },
    engine_band_curve_ptr(_ptr, b) {
      syncOut();
      return (4908 + (Math.max(0, Math.min(6, b | 0)) * 128)) * 4;
    },
    engine_wt_preview_ptr(_ptr, bank, frame) {
      if (dsp) heap.set(dsp.getWtPreview(bank | 0, frame | 0), 5804);
      return 5804 * 4;
    },
    engine_ext_pcm_ptr() { return 0; },
    engine_ext_pcm_max() { return 0; },
    engine_analyze_ext_pcm() {},
    engine_note_on(_ptr, note, vel) { if (dsp) dsp.noteOn(note, vel); },
    engine_note_off(_ptr, note) { if (dsp) dsp.noteOff(note); },
    engine_all_notes_off() { if (dsp) dsp.allNotesOff(); },
    engine_set_param(_ptr, id, val) { if (dsp) { dsp.setParam(id, val); syncOut(); } },
    engine_get_param(_ptr, id) { return dsp ? dsp.getParam(id) : 0; },
    engine_load_preset(_ptr, idx) { if (dsp) { dsp.loadPreset(idx); syncOut(); } },
    engine_eq_action(_ptr, act) { if (dsp) { dsp.eqAction(act); syncOut(); } },
  };
  return { exports, memory };
}


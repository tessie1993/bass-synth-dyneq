// Multi-Touch + Mouse + QWERTY + Web MIDI Piano Keyboard, Voicing Controls,
// 4-Pattern 16-Step Bass Sequencer & Kick Sidechain Control Dock

import { PARAM_ID, BASS_PATTERN_NAMES, createKnob } from './params.js';
import { KEYBOARD_SCALES } from './audio-engine.js';

export function mountKeyboardBar(container, engine) {
  if (!container) throw new Error('mountKeyboardBar requires a container element');

  const root = document.createElement('div');
  root.className = 'kb-dock';
  container.innerHTML = '';
  container.appendChild(root);

  let baseOctave = 1; // MIDI 24 = C1 (bass range)
  let holdMode = false;
  const activeNotes = new Set();
  const heldLatchNotes = new Set();
  const pointerNoteMap = new Map(); // pointerId -> midiNote
  const keyElemByMidi = new Map(); // midiNote -> DOM element
  const qwertyDown = new Map(); // code -> midiNote

  // ==========================================================
  // TOP CONTROL STRIP: VOICING + SEQUENCER + KICK + OCTAVE/HOLD
  // ==========================================================
  const topStrip = document.createElement('div');
  topStrip.className = 'kb-controls-strip';
  root.appendChild(topStrip);

  // Voicing Group (MONO/POLY, GLIDE, PITCH BEND)
  const voiceGrp = document.createElement('div');
  voiceGrp.className = 'kb-group kb-voicing';

  const monoBtn = document.createElement('button');
  monoBtn.type = 'button';
  monoBtn.className = 's2-toggle is-cyan kb-mono-btn';
  monoBtn.addEventListener('click', () => {
    const cur = engine.getParam(PARAM_ID.MONO) >= 0.5 ? 1 : 0;
    engine.setParam(PARAM_ID.MONO, cur ? 0 : 1, true);
  });

  const voiceFlag = (id, label, cls, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-toggle is-cyan ' + cls;
    b.textContent = label;
    b.title = title;
    b.addEventListener('click', () => engine.setParam(id, engine.getParam(id) >= 0.5 ? 0 : 1, true));
    return b;
  };
  const legatoBtn = voiceFlag(PARAM_ID.LEGATO, 'LEGATO', 'kb-legato-btn', 'Mono: overlapping notes do not retrigger envelopes and LFOs');
  const alwaysBtn = voiceFlag(PARAM_ID.PORTA_ALWAYS, 'ALWAYS', 'kb-always-btn', 'Glide on every note; off = only when notes overlap');

  const glideKnob = createKnob(voiceGrp, {
    label: 'GLIDE',
    min: 0,
    max: 1500,
    value: engine.getParam(PARAM_ID.GLIDE_MS),
    defaultVal: 35,
    unit: 'ms',
    size: 36,
    color: '#2ba6e1',
    onStart: () => engine.pushUndo(),
    onChange: (v) => engine.setParam(PARAM_ID.GLIDE_MS, v, false),
  });

  const pbWrap = document.createElement('div');
  pbWrap.className = 'kb-pb-wrap';
  const pbLbl = document.createElement('span');
  pbLbl.className = 's2-micro-lbl';
  pbLbl.textContent = 'BEND';
  const pbSlider = document.createElement('input');
  pbSlider.type = 'range';
  pbSlider.min = '-12';
  pbSlider.max = '12';
  pbSlider.step = '0.1';
  pbSlider.value = String(engine.getParam(PARAM_ID.PITCH_BEND_ST));
  pbSlider.className = 'kb-pb-slider';
  pbSlider.style.touchAction = 'none';
  const pbVal = document.createElement('span');
  pbVal.className = 'kb-pb-val';
  pbVal.textContent = '0 st';

  pbSlider.addEventListener('input', () => {
    const v = Number(pbSlider.value);
    engine.setParam(PARAM_ID.PITCH_BEND_ST, v, false);
    pbVal.textContent = (v > 0 ? '+' : '') + v.toFixed(1) + 'st';
  });
  pbSlider.addEventListener('pointerup', () => {
    pbSlider.value = '0';
    engine.setParam(PARAM_ID.PITCH_BEND_ST, 0, false);
    pbVal.textContent = '0 st';
  });
  pbSlider.addEventListener('dblclick', () => {
    pbSlider.value = '0';
    engine.setParam(PARAM_ID.PITCH_BEND_ST, 0, false);
    pbVal.textContent = '0 st';
  });
  pbWrap.appendChild(pbLbl);
  pbWrap.appendChild(pbSlider);
  pbWrap.appendChild(pbVal);

  voiceGrp.insertBefore(monoBtn, voiceGrp.firstChild);
  voiceGrp.insertBefore(legatoBtn, monoBtn.nextSibling);
  voiceGrp.appendChild(alwaysBtn);
  voiceGrp.appendChild(pbWrap);
  topStrip.appendChild(voiceGrp);

  // Bass Sequencer Group (PLAY, PATTERN 1-4, BPM, 16-Step LEDs)
  const seqGrp = document.createElement('div');
  seqGrp.className = 'kb-group kb-seq';

  const playBtn = document.createElement('button');
  playBtn.type = 'button';
  playBtn.className = 's2-toggle is-purple kb-play-btn';
  playBtn.textContent = 'PLAY';
  playBtn.addEventListener('click', () => {
    engine.ensureRunning().catch(() => {});
    const cur = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5 ? 1 : 0;
    engine.setParam(PARAM_ID.PATTERN_PLAY, cur ? 0 : 1, true);
  });

  const patSel = document.createElement('select');
  patSel.className = 's2-select kb-pat-sel';
  for (let i = 0; i < BASS_PATTERN_NAMES.length; i++) {
    const opt = document.createElement('option');
    opt.value = String(i);
    opt.textContent = `P${i + 1}: ${BASS_PATTERN_NAMES[i]}`;
    patSel.appendChild(opt);
  }
  patSel.addEventListener('change', () => {
    engine.setParam(PARAM_ID.PATTERN_IDX, Number(patSel.value), true);
  });

  const bpmWrap = document.createElement('div');
  bpmWrap.className = 'kb-bpm-wrap';
  const bpmLbl = document.createElement('span');
  bpmLbl.className = 's2-micro-lbl';
  bpmLbl.textContent = 'BPM';
  const bpmInput = document.createElement('input');
  bpmInput.type = 'number';
  bpmInput.min = '40';
  bpmInput.max = '240';
  bpmInput.step = '1';
  bpmInput.className = 's2-num-input kb-bpm-input';
  bpmInput.addEventListener('change', () => {
    engine.setParam(PARAM_ID.BPM, Number(bpmInput.value) || 128, true);
  });
  bpmWrap.appendChild(bpmLbl);
  bpmWrap.appendChild(bpmInput);

  const stepLedsEl = document.createElement('div');
  stepLedsEl.className = 'kb-step-leds';
  const stepLeds = [];
  for (let s = 0; s < 16; s++) {
    const led = document.createElement('span');
    led.className = 'kb-step-led' + (s % 4 === 0 ? ' is-beat' : '');
    led.title = `Step ${s + 1}`;
    stepLedsEl.appendChild(led);
    stepLeds.push(led);
  }

  seqGrp.appendChild(playBtn);
  seqGrp.appendChild(patSel);
  seqGrp.appendChild(bpmWrap);
  seqGrp.appendChild(stepLedsEl);
  topStrip.appendChild(seqGrp);

  // Kick Sidechain + Octave + Hold Group
  const kickOctGrp = document.createElement('div');
  kickOctGrp.className = 'kb-group kb-kick-oct';

  const kickScBtn = document.createElement('button');
  kickScBtn.type = 'button';
  kickScBtn.className = 's2-toggle is-amber kb-kick-sc';
  kickScBtn.textContent = 'KICK SC';
  kickScBtn.addEventListener('click', () => {
    const cur = engine.getParam(PARAM_ID.KICK_SC) >= 0.5 ? 1 : 0;
    engine.setParam(PARAM_ID.KICK_SC, cur ? 0 : 1, true);
  });

  const kickAudBtn = document.createElement('button');
  kickAudBtn.type = 'button';
  kickAudBtn.className = 's2-toggle is-amber kb-kick-aud';
  kickAudBtn.textContent = 'KICK AUDIO';
  kickAudBtn.addEventListener('click', () => {
    engine.ensureRunning().catch(() => {});
    const cur = engine.getParam(PARAM_ID.KICK_AUDIBLE) >= 0.5 ? 1 : 0;
    engine.setParam(PARAM_ID.KICK_AUDIBLE, cur ? 0 : 1, true);
  });

  const kickMeterWrap = document.createElement('div');
  kickMeterWrap.className = 'kb-kick-meter';
  kickMeterWrap.title = 'Kick Sidechain Level';
  const kickMeterFill = document.createElement('div');
  kickMeterFill.className = 'kb-kick-meter-fill';
  kickMeterWrap.appendChild(kickMeterFill);

  const octDec = document.createElement('button');
  octDec.type = 'button';
  octDec.className = 's2-step-btn';
  octDec.textContent = 'OCT-';
  const octBadge = document.createElement('span');
  octBadge.className = 'kb-oct-badge';
  const octInc = document.createElement('button');
  octInc.type = 'button';
  octInc.className = 's2-step-btn';
  octInc.textContent = 'OCT+';

  const holdBtn = document.createElement('button');
  holdBtn.type = 'button';
  holdBtn.className = 's2-toggle is-green kb-hold-btn';
  holdBtn.textContent = 'HOLD';
  holdBtn.addEventListener('click', () => {
    holdMode = !holdMode;
    holdBtn.classList.toggle('is-active', holdMode);
    if (!holdMode && heldLatchNotes.size > 0) {
      heldLatchNotes.forEach((n) => {
        engine.noteOff(n);
      });
      heldLatchNotes.clear();
    }
  });

  const midiBadge = document.createElement('span');
  midiBadge.className = 'kb-midi-badge';
  midiBadge.textContent = 'MIDI --';

  kickOctGrp.appendChild(kickScBtn);
  kickOctGrp.appendChild(kickAudBtn);
  kickOctGrp.appendChild(kickMeterWrap);
  kickOctGrp.appendChild(octDec);
  kickOctGrp.appendChild(octBadge);
  kickOctGrp.appendChild(octInc);
  kickOctGrp.appendChild(holdBtn);
  kickOctGrp.appendChild(midiBadge);

  // Serum keyboard settings: TRANSPOSE, KEY, SCALE
  const tuneGrp = document.createElement('div');
  tuneGrp.className = 'kb-group kb-tune-grp';
  const tuneLbl = (text) => {
    const l = document.createElement('span');
    l.className = 's2-micro-lbl';
    l.textContent = text;
    tuneGrp.appendChild(l);
  };
  tuneLbl('TRANSPOSE');
  const trDec = document.createElement('button');
  trDec.type = 'button';
  trDec.className = 's2-step-btn';
  trDec.textContent = '-';
  trDec.setAttribute('aria-label', 'Transpose down');
  const trVal = document.createElement('span');
  trVal.className = 's2-step-val';
  const trInc = document.createElement('button');
  trInc.type = 'button';
  trInc.className = 's2-step-btn';
  trInc.textContent = '+';
  trInc.setAttribute('aria-label', 'Transpose up');
  const syncTune = () => {
    const t = engine.getKeyboardTuning();
    trVal.textContent = (t.transpose > 0 ? '+' : '') + t.transpose;
  };
  trDec.addEventListener('click', () => {
    engine.setKeyboardTuning({ transpose: Math.max(-24, engine.getKeyboardTuning().transpose - 1) });
    syncTune();
  });
  trInc.addEventListener('click', () => {
    engine.setKeyboardTuning({ transpose: Math.min(24, engine.getKeyboardTuning().transpose + 1) });
    syncTune();
  });
  tuneGrp.appendChild(trDec);
  tuneGrp.appendChild(trVal);
  tuneGrp.appendChild(trInc);
  tuneLbl('KEY');
  const keySel = document.createElement('select');
  keySel.className = 's2-select';
  keySel.setAttribute('aria-label', 'Key');
  ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'].forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    keySel.appendChild(o);
  });
  keySel.addEventListener('change', () => {
    engine.setKeyboardTuning({ key: Number(keySel.value) });
    buildKeyboardKeys();
  });
  tuneGrp.appendChild(keySel);
  tuneLbl('SCALE');
  const scaleSel = document.createElement('select');
  scaleSel.className = 's2-select';
  scaleSel.setAttribute('aria-label', 'Scale');
  KEYBOARD_SCALES.forEach((sc, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = sc.name;
    scaleSel.appendChild(o);
  });
  scaleSel.addEventListener('change', () => {
    engine.setKeyboardTuning({ scale: Number(scaleSel.value) });
    buildKeyboardKeys();
  });
  tuneGrp.appendChild(scaleSel);
  syncTune();
  topStrip.appendChild(kickOctGrp);
  topStrip.appendChild(tuneGrp);

  // ==========================================================
  // MULTI-TOUCH PIANO KEYBOARD (25 KEYS: 2 OCTAVES + C)
  // ==========================================================
  const keysOuter = document.createElement('div');
  keysOuter.className = 'kb-keys-outer';
  keysOuter.style.touchAction = 'none';
  root.appendChild(keysOuter);

  const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  const IS_BLACK = [false, true, false, true, false, false, true, false, true, false, true, false];
  const KB_PREFS_KEY = 'bass-synth-kb-prefs-v1';
  const kbPrefs = { keys: 25, tall: false, vel: true, names: false };
  try {
    Object.assign(kbPrefs, JSON.parse(localStorage.getItem(KB_PREFS_KEY) || '{}'));
  } catch (_) {}
  const saveKbPrefs = () => {
    try {
      localStorage.setItem(KB_PREFS_KEY, JSON.stringify(kbPrefs));
    } catch (_) {}
  };
  const KEY_COUNTS = [13, 25, 37, 49];
  if (!KEY_COUNTS.includes(kbPrefs.keys)) kbPrefs.keys = 25;

  const pianoGrp = document.createElement('div');
  pianoGrp.className = 'kb-group kb-piano-grp';
  const sizeBtn = document.createElement('button');
  sizeBtn.type = 'button';
  sizeBtn.className = 's2-toggle kb-size-btn';
  const prefToggle = (label, prop, cls) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-toggle is-cyan ' + cls;
    b.textContent = label;
    b.classList.toggle('is-active', !!kbPrefs[prop]);
    b.addEventListener('click', () => {
      kbPrefs[prop] = !kbPrefs[prop];
      b.classList.toggle('is-active', kbPrefs[prop]);
      saveKbPrefs();
      buildKeyboardKeys();
    });
    return b;
  };
  sizeBtn.addEventListener('click', () => {
    kbPrefs.keys = KEY_COUNTS[(KEY_COUNTS.indexOf(kbPrefs.keys) + 1) % KEY_COUNTS.length];
    saveKbPrefs();
    buildKeyboardKeys();
  });
  pianoGrp.appendChild(sizeBtn);
  pianoGrp.appendChild(prefToggle('TALL', 'tall', 'kb-tall-btn'));
  pianoGrp.appendChild(prefToggle('VEL', 'vel', 'kb-vel-btn'));
  pianoGrp.appendChild(prefToggle('NAMES', 'names', 'kb-names-btn'));
  topStrip.appendChild(pianoGrp);

  function buildKeyboardKeys() {
    keysOuter.innerHTML = '';
    keyElemByMidi.clear();
    const startMidi = (baseOctave + 1) * 12; // baseOctave=1 => C1=24
    octBadge.textContent = `C${baseOctave}`;
    const NUM_KEYS = kbPrefs.keys;
    sizeBtn.textContent = `${Math.round((NUM_KEYS - 1) / 12)} OCT`;
    keysOuter.classList.toggle('is-tall', !!kbPrefs.tall);
    keysOuter.dataset.keys = String(NUM_KEYS);
    const tuning = engine.getKeyboardTuning ? engine.getKeyboardTuning() : { key: 0, scale: 0 };
    const scaleDef = KEYBOARD_SCALES[tuning.scale | 0];
    const scaleSteps = scaleDef && scaleDef.steps.length < 12 ? scaleDef.steps : null;

    // Count white keys for accurate responsive percentage positioning
    let whiteCount = 0;
    for (let i = 0; i < NUM_KEYS; i++) {
      if (!IS_BLACK[(startMidi + i) % 12]) whiteCount++;
    }
    const whiteWidthPct = 100 / whiteCount;

    let whiteIdx = 0;
    for (let i = 0; i < NUM_KEYS; i++) {
      const midi = startMidi + i;
      const pc = midi % 12;
      const black = IS_BLACK[pc];
      const key = document.createElement('div');
      key.dataset.midi = String(midi);
      key.setAttribute('role', 'button');
      key.setAttribute('aria-label', `${NOTE_NAMES[pc]}${Math.floor(midi / 12) - 1}`);

      if (!black) {
        key.className = 'kb-key kb-white';
        key.style.left = `${whiteIdx * whiteWidthPct}%`;
        key.style.width = `${whiteWidthPct}%`;
        if (pc === 0 || kbPrefs.names) {
          const lbl = document.createElement('span');
          lbl.className = 'kb-key-lbl';
          lbl.textContent = pc === 0 ? `C${Math.floor(midi / 12) - 1}` : NOTE_NAMES[pc];
          key.appendChild(lbl);
        }
        whiteIdx++;
      } else {
        key.className = 'kb-key kb-black';
        const bw = whiteWidthPct * 0.64;
        key.style.left = `${whiteIdx * whiteWidthPct - bw * 0.5}%`;
        key.style.width = `${bw}%`;
      }

      if (scaleSteps) {
        const rel = (((pc - tuning.key) % 12) + 12) % 12;
        if (rel === 0) key.classList.add('is-root');
        else if (!scaleSteps.includes(rel)) key.classList.add('is-off-scale');
      }
      if (activeNotes.has(midi)) {
        key.classList.add('is-active');
      }
      keysOuter.appendChild(key);
      keyElemByMidi.set(midi, key);
    }
  }

  octDec.addEventListener('click', () => {
    if (baseOctave > 0) {
      baseOctave--;
      buildKeyboardKeys();
    }
  });
  octInc.addEventListener('click', () => {
    if (baseOctave < 5) {
      baseOctave++;
      buildKeyboardKeys();
    }
  });

  function setActiveNote(note, on) {
    const n = Number(note) | 0;
    if (n < 0) {
      activeNotes.clear();
      keyElemByMidi.forEach((el) => el.classList.remove('is-active'));
      return;
    }
    if (on) {
      activeNotes.add(n);
    } else {
      activeNotes.delete(n);
    }
    const el = keyElemByMidi.get(n);
    if (el) el.classList.toggle('is-active', !!on);
  }

  function triggerKeyOn(midi, velocity) {
    engine.ensureRunning().catch(() => {});
    if (holdMode) {
      if (heldLatchNotes.has(midi)) {
        heldLatchNotes.delete(midi);
        engine.noteOff(midi);
      } else {
        heldLatchNotes.add(midi);
        engine.noteOn(midi, velocity);
      }
      return;
    }
    engine.noteOn(midi, velocity);
  }

  function triggerKeyOff(midi) {
    if (holdMode) return; // Latched until toggled or hold disabled
    engine.noteOff(midi);
  }

  function touchVelocity(midi, clientY) {
    const el = keyElemByMidi.get(midi);
    if (!kbPrefs.vel || !el) return 0.88;
    const r = el.getBoundingClientRect();
    const t = Math.max(0, Math.min(1, (clientY - r.top) / Math.max(1, r.height)));
    return 0.3 + 0.7 * t;
  }

  function midiFromPoint(clientX, clientY) {
    const el = document.elementFromPoint(clientX, clientY);
    if (!el) return null;
    const keyEl = el.closest ? el.closest('.kb-key') : null;
    if (!keyEl || !keysOuter.contains(keyEl)) return null;
    const m = Number(keyEl.dataset.midi);
    return Number.isFinite(m) ? m : null;
  }

  keysOuter.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    const midi = midiFromPoint(e.clientX, e.clientY);
    if (midi === null) return;
    e.preventDefault();
    try {
      keysOuter.setPointerCapture(e.pointerId);
    } catch (_) {}
    pointerNoteMap.set(e.pointerId, midi);
    triggerKeyOn(midi, touchVelocity(midi, e.clientY));
  });

  keysOuter.addEventListener('pointermove', (e) => {
    if (!pointerNoteMap.has(e.pointerId) || holdMode) return;
    e.preventDefault();
    const prevMidi = pointerNoteMap.get(e.pointerId);
    const nextMidi = midiFromPoint(e.clientX, e.clientY);
    if (nextMidi !== null && nextMidi !== prevMidi) {
      pointerNoteMap.set(e.pointerId, nextMidi);
      triggerKeyOff(prevMidi);
      triggerKeyOn(nextMidi, touchVelocity(nextMidi, e.clientY));
    }
  });

  const endPointerKey = (e) => {
    if (!pointerNoteMap.has(e.pointerId)) return;
    const midi = pointerNoteMap.get(e.pointerId);
    pointerNoteMap.delete(e.pointerId);
    try {
      keysOuter.releasePointerCapture(e.pointerId);
    } catch (_) {}
    triggerKeyOff(midi);
  };
  keysOuter.addEventListener('pointerup', endPointerKey);
  keysOuter.addEventListener('pointercancel', endPointerKey);

  // ==========================================================
  // QWERTY COMPUTER KEYBOARD MAPPING (Z..M & Q..P)
  // ==========================================================
  const QWERTY_OFFSETS = {
    KeyZ: 0,
    KeyS: 1,
    KeyX: 2,
    KeyD: 3,
    KeyC: 4,
    KeyV: 5,
    KeyG: 6,
    KeyB: 7,
    KeyH: 8,
    KeyN: 9,
    KeyJ: 10,
    KeyM: 11,
    Comma: 12,
    KeyQ: 12,
    Digit2: 13,
    KeyW: 14,
    Digit3: 15,
    KeyE: 16,
    KeyR: 17,
    Digit5: 18,
    KeyT: 19,
    Digit6: 20,
    KeyY: 21,
    Digit7: 22,
    KeyU: 23,
    KeyI: 24,
    Digit9: 25,
    KeyO: 26,
    Digit0: 27,
    KeyP: 28,
  };

  window.addEventListener('keydown', (e) => {
    if (e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
    const tag = e.target && e.target.tagName ? e.target.tagName.toUpperCase() : '';
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    if (!Object.prototype.hasOwnProperty.call(QWERTY_OFFSETS, e.code)) return;
    e.preventDefault();
    const midi = (baseOctave + 1) * 12 + QWERTY_OFFSETS[e.code];
    if (!qwertyDown.has(e.code)) {
      qwertyDown.set(e.code, midi);
      triggerKeyOn(midi, 0.88);
    }
  });

  window.addEventListener('keyup', (e) => {
    if (!qwertyDown.has(e.code)) return;
    const midi = qwertyDown.get(e.code);
    qwertyDown.delete(e.code);
    triggerKeyOff(midi);
  });

  // ==========================================================
  // WEB MIDI SUPPORT (Optional, gracefully guarded)
  // ==========================================================
  if (typeof navigator !== 'undefined' && typeof navigator.requestMIDIAccess === 'function') {
    navigator.requestMIDIAccess().then(
      (access) => {
        const bindInputs = () => {
          let count = 0;
          access.inputs.forEach((input) => {
            count++;
            input.onmidimessage = (ev) => {
              const data = ev.data;
              if (!data || data.length < 2) return;
              const status = data[0] & 0xf0;
              const d1 = data[1];
              const d2 = data.length > 2 ? data[2] : 0;
              if (status === 0x90 && d2 > 0) {
                engine.ensureRunning().catch(() => {});
                engine.noteOn(d1, d2 / 127);
              } else if (status === 0x80) {
                engine.noteOff(d1, d2 / 127);
              } else if (status === 0x90 && d2 === 0) {
                engine.noteOff(d1);
              } else if (status === 0xd0) {
                engine.setParam(PARAM_ID.AFTERTOUCH, d1 / 127, false);
              } else if (status === 0xe0 && data.length >= 3) {
                const raw14 = (d2 << 7) | d1;
                const bendNorm = (raw14 - 8192) / 8192;
                engine.setParam(PARAM_ID.PITCH_BEND_ST, bendNorm * 12, false);
              } else if (status === 0xb0) {
                const used = engine.handleMidiCc(d1, d2 / 127);
                if (d1 === 1) engine.setParam(PARAM_ID.MOD_WHEEL, d2 / 127, false);
                // With no Mod Wheel routing in the matrix the wheel keeps driving Macro 1
                let wheelRouted = false;
                for (let s = 0; s < 32 && !wheelRouted; s++) {
                  wheelRouted = engine.getParam(800 + s * 8) === 25 || engine.getParam(805 + s * 8) === 25;
                }
                if (!used && d1 === 1 && !wheelRouted) engine.setParam(PARAM_ID.MACRO_1, d2 / 127, false);
                else if (!used && d1 === 64 && d2 < 64) engine.allNotesOff();
              }
            };
          });
          midiBadge.textContent = count > 0 ? `MIDI (${count})` : 'MIDI READY';
          midiBadge.classList.toggle('is-active', count > 0);
        };
        bindInputs();
        access.onstatechange = bindInputs;
      },
      () => {
        midiBadge.textContent = 'MIDI OFF';
      }
    );
  }

  // ==========================================================
  // SYNC & TELEMETRY RENDERING
  // ==========================================================
  function syncAll() {
    const isMono = engine.getParam(PARAM_ID.MONO) >= 0.5;
    monoBtn.textContent = isMono ? 'MONO' : 'POLY';
    monoBtn.classList.toggle('is-active', isMono);
    legatoBtn.classList.toggle('is-active', engine.getParam(PARAM_ID.LEGATO) >= 0.5);
    alwaysBtn.classList.toggle('is-active', engine.getParam(PARAM_ID.PORTA_ALWAYS) >= 0.5);

    glideKnob.setValue(engine.getParam(PARAM_ID.GLIDE_MS));
    const pb = engine.getParam(PARAM_ID.PITCH_BEND_ST);
    pbSlider.value = String(pb);
    pbVal.textContent = (pb > 0 ? '+' : '') + pb.toFixed(1) + 'st';

    const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    playBtn.textContent = playing ? 'STOP' : 'PLAY';
    playBtn.classList.toggle('is-active', playing);

    patSel.value = String(Math.round(engine.getParam(PARAM_ID.PATTERN_IDX)));
    bpmInput.value = String(Math.round(engine.getParam(PARAM_ID.BPM)));

    const kSc = engine.getParam(PARAM_ID.KICK_SC) >= 0.5;
    kickScBtn.classList.toggle('is-active', kSc);
    const kAud = engine.getParam(PARAM_ID.KICK_AUDIBLE) >= 0.5;
    kickAudBtn.classList.toggle('is-active', kAud);
  }

  function renderFrame(telemetry) {
    const t = telemetry || engine.getTelemetry();
    if (!t || t.length < 808) return;

    const kickLvl = Math.max(0, Math.min(1, t[806]));
    kickMeterFill.style.width = `${Math.round(kickLvl * 100)}%`;

    const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    const curStep = Math.round(t[807]) & 15;
    for (let s = 0; s < 16; s++) {
      stepLeds[s].classList.toggle('is-on', playing && s === curStep);
    }
  }

  engine.on('note', (ev) => {
    if (!ev) return;
    setActiveNote(ev.note, ev.on);
  });
  engine.on('param', (id) => {
    if (
      id === PARAM_ID.MONO ||
      id === PARAM_ID.LEGATO ||
      id === PARAM_ID.PORTA_ALWAYS ||
      id === PARAM_ID.GLIDE_MS ||
      id === PARAM_ID.PITCH_BEND_ST ||
      id === PARAM_ID.PATTERN_PLAY ||
      id === PARAM_ID.PATTERN_IDX ||
      id === PARAM_ID.BPM ||
      id === PARAM_ID.KICK_SC ||
      id === PARAM_ID.KICK_AUDIBLE
    ) {
      syncAll();
    }
  });
  engine.on('refresh', syncAll);
  engine.on('preset', syncAll);

  buildKeyboardKeys();
  syncAll();

  return {
    syncAll,
    renderFrame,
    setActiveNote,
  };
}

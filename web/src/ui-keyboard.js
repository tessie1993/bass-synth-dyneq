// reference-style bottom strip: pitch and mod wheels, CLIP / ARP launch buttons, TRANSPOSE / KEY / SCALE / SWING,
// multi-touch + mouse + QWERTY + Web MIDI piano keyboard, voicing controls

import { PARAM_ID, createKnob, matrixParam, MOD_SLOT_COUNT } from './params.js';
import { KEYBOARD_SCALES } from './audio-engine.js';
import { openSheet, closeActiveSheet, makeCollapsible, setGroupExclusive } from './ui-shell.js';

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
  // TOP CONTROL STRIP: VOICING + SEQUENCER + OCTAVE/HOLD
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


  voiceGrp.insertBefore(monoBtn, voiceGrp.firstChild);
  voiceGrp.insertBefore(legatoBtn, monoBtn.nextSibling);
  voiceGrp.appendChild(alwaysBtn);
  topStrip.appendChild(voiceGrp);

  // CLIP / ARP launch groups (power, open editor, play / latch) + BPM
  const quickBar = document.createElement('div');
  quickBar.className = 'kb-quick';
  const openSeq = (mode) => {
    const app = window.__BASS_SYNTH_APP__;
    if (!app || !app.synthUi) return;
    closeActiveSheet();
    app.synthUi.setSubTab('seq');
    if (app.synthUi.seqUi) app.synthUi.seqUi.showMode(mode);
  };
  const ledFor = (id, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-led-btn kb-seq-led';
    b.title = title;
    b.setAttribute('aria-label', title);
    b.addEventListener('click', () => engine.setParam(id, engine.getParam(id) >= 0.5 ? 0 : 1, true));
    return b;
  };
  const seqGrp = document.createElement('div');
  seqGrp.className = 'kb-group kb-seq kb-clip-grp';
  const clipLed = ledFor(1929, 'Enable clip playback');
  const clipOpen = document.createElement('button');
  clipOpen.type = 'button';
  clipOpen.className = 'kb-seq-open kb-clip-open';
  clipOpen.textContent = 'CLIP';
  clipOpen.title = 'Open the clip editor';
  clipOpen.addEventListener('click', () => openSeq('clip'));
  const playBtn = document.createElement('button');
  playBtn.type = 'button';
  playBtn.className = 's2-toggle is-green kb-play-btn';
  playBtn.textContent = '▶';
  playBtn.setAttribute('aria-label', 'Play clip');
  playBtn.addEventListener('click', () => {
    engine.ensureRunning().catch(() => {});
    const cur = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5 ? 1 : 0;
    if (!cur && engine.getParam(1929) < 0.5) engine.setParam(1929, 1, false);
    engine.setParam(PARAM_ID.PATTERN_PLAY, cur ? 0 : 1, true);
  });
  seqGrp.appendChild(clipLed);
  seqGrp.appendChild(clipOpen);
  seqGrp.appendChild(playBtn);
  quickBar.appendChild(seqGrp);

  const arpGrp = document.createElement('div');
  arpGrp.className = 'kb-group kb-seq kb-arp-grp';
  const arpLed = ledFor(1500, 'Enable arpeggiator');
  const arpOpen = document.createElement('button');
  arpOpen.type = 'button';
  arpOpen.className = 'kb-seq-open kb-arp-open';
  arpOpen.textContent = 'ARP';
  arpOpen.title = 'Open the arpeggiator';
  arpOpen.addEventListener('click', () => openSeq('arp'));
  const latchBtn = document.createElement('button');
  latchBtn.type = 'button';
  latchBtn.className = 's2-toggle is-purple kb-latch-btn';
  latchBtn.textContent = 'LATCH';
  latchBtn.addEventListener('click', () => engine.setParam(1506, engine.getParam(1506) >= 0.5 ? 0 : 1, true));
  arpGrp.appendChild(arpLed);
  arpGrp.appendChild(arpOpen);
  arpGrp.appendChild(latchBtn);
  quickBar.appendChild(arpGrp);

  const bpmWrap = document.createElement('div');
  bpmWrap.className = 'kb-group kb-bpm-wrap';
  const bpmLbl = document.createElement('span');
  bpmLbl.className = 's2-micro-lbl';
  bpmLbl.textContent = 'BPM';
  const bpmInput = document.createElement('input');
  bpmInput.type = 'number';
  bpmInput.min = '40';
  bpmInput.max = '240';
  bpmInput.step = '1';
  bpmInput.inputMode = 'numeric';
  bpmInput.className = 's2-num-input kb-bpm-input';
  bpmInput.setAttribute('aria-label', 'Tempo in BPM');
  bpmInput.addEventListener('change', () => {
    engine.setParam(PARAM_ID.BPM, Number(bpmInput.value) || 128, true);
  });
  bpmWrap.appendChild(bpmLbl);
  bpmWrap.appendChild(bpmInput);
  quickBar.appendChild(bpmWrap);

  // Octave + Hold Group
  const octGrp = document.createElement('div');
  octGrp.className = 'kb-group kb-oct-grp';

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

  octGrp.appendChild(octDec);
  octGrp.appendChild(octBadge);
  octGrp.appendChild(octInc);
  octGrp.appendChild(holdBtn);
  octGrp.appendChild(midiBadge);

  // the reference synth keyboard settings: TRANSPOSE, KEY, SCALE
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
  tuneLbl('SWING');
  const swDec = document.createElement('button');
  swDec.type = 'button';
  swDec.className = 's2-step-btn';
  swDec.textContent = '-';
  swDec.setAttribute('aria-label', 'Less swing');
  const swVal = document.createElement('span');
  swVal.className = 's2-step-val kb-swing-val';
  const swInc = document.createElement('button');
  swInc.type = 'button';
  swInc.className = 's2-step-btn';
  swInc.textContent = '+';
  swInc.setAttribute('aria-label', 'More swing');
  const bumpSwing = (d) => {
    const cur = Math.round(engine.getParam(1505) * 100);
    engine.setParam(1505, Math.max(0, Math.min(75, cur + d)) / 100, true);
  };
  swDec.addEventListener('click', () => bumpSwing(-5));
  swInc.addEventListener('click', () => bumpSwing(5));
  tuneGrp.appendChild(swDec);
  tuneGrp.appendChild(swVal);
  tuneGrp.appendChild(swInc);
  syncTune();
  topStrip.appendChild(octGrp);
  topStrip.appendChild(tuneGrp);

  // ==========================================================
  // MULTI-TOUCH PIANO KEYBOARD (25 KEYS: 2 OCTAVES + C)
  // ==========================================================
  const keysOuter = document.createElement('div');
  keysOuter.className = 'kb-keys-outer';
  keysOuter.style.touchAction = 'none';
  const playArea = document.createElement('div');
  playArea.className = 'kb-play-area';
  const wheelsGrp = document.createElement('div');
  wheelsGrp.className = 'kb-wheels';
  playArea.appendChild(wheelsGrp);
  playArea.appendChild(keysOuter);
  root.appendChild(playArea);

  // ==========================================================
  // PHONE DOCK: toolbar, three-state handle, settings sheet
  // ==========================================================
  const DOCK_KEY = 'bass-synth-kb-dock-v1';
  const DOCK_STATES = ['full', 'mini', 'hidden'];
  const DOCK_LABEL = { full: 'full', mini: 'compact', hidden: 'hidden' };
  const landscapeMq = window.matchMedia ? window.matchMedia('(orientation: landscape)') : null;
  let dockStored = null;
  try {
    const v = localStorage.getItem(DOCK_KEY);
    if (DOCK_STATES.includes(v)) dockStored = v;
  } catch (_) {}
  let dockState = dockStored || (landscapeMq && landscapeMq.matches ? 'mini' : 'full');

  const dockBar = document.createElement('div');
  dockBar.className = 'kb-dock-bar';
  const mkBtn = (cls, text, label) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = cls;
    if (text) b.textContent = text;
    if (label) b.setAttribute('aria-label', label);
    return b;
  };
  const dockHandle = mkBtn('kb-dock-handle', '', '');
  dockHandle.innerHTML =
    '<svg viewBox="0 0 24 14" width="22" height="13" aria-hidden="true" focusable="false"><rect x="1" y="1" width="22" height="12" rx="2" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M6 1v12M12 1v12M18 1v12" stroke="currentColor" stroke-width="1.2"/></svg><span class="kb-dock-caret" aria-hidden="true"></span>';
  const tbOctDec = mkBtn('kb-tb-btn kb-tb-oct', '−', 'Octave down');
  const tbOct = document.createElement('span');
  tbOct.className = 'kb-tb-badge';
  const tbOctInc = mkBtn('kb-tb-btn kb-tb-oct', '+', 'Octave up');
  const tbPlay = mkBtn('kb-tb-btn kb-tb-play', '▶', 'Play clip');
  const tbArp = mkBtn('kb-tb-btn kb-tb-arp', 'ARP', 'Arpeggiator on');
  const tbBpmGrp = document.createElement('div');
  tbBpmGrp.className = 'kb-tb-bpmgrp';
  const tbBpm = mkBtn('kb-tb-btn kb-tb-bpm', '', 'Tempo');
  tbBpmGrp.append(tbBpm);
  const tbGear = mkBtn('kb-tb-btn kb-tb-gear', '⚙', 'Keyboard settings');
  // Transport, tempo and the arpeggiator live in the page transport and the track's devices, not here.
  const tbKeys = mkBtn('kb-tb-btn kb-tb-keys', '', 'Keyboard size');
  dockBar.append(dockHandle, tbOctDec, tbOct, tbOctInc, tbKeys);
  root.insertBefore(dockBar, playArea);

  const bendGrp = document.createElement('div');
  bendGrp.className = 'kb-group kb-bend-grp';

  function releaseHeldKeys() {
    pointerNoteMap.forEach((midi, id) => {
      try {
        keysOuter.releasePointerCapture(id);
      } catch (_) {}
      triggerKeyOff(midi);
    });
    pointerNoteMap.clear();
  }

  function applyDock(state, persist) {
    if (!DOCK_STATES.includes(state)) state = 'full';
    if (state !== dockState || persist) releaseHeldKeys();
    dockState = state;
    root.dataset.kbState = state;
    requestAnimationFrame(() => window.dispatchEvent(new Event('resize')));
    const label = `Keyboard ${DOCK_LABEL[state]}. Tap to change size`;
    dockHandle.setAttribute('aria-label', label);
    dockHandle.title = label;
    if (persist) {
      try {
        localStorage.setItem(DOCK_KEY, state);
      } catch (_) {}
    }
  }
  dockHandle.addEventListener('click', () => {
    applyDock(DOCK_STATES[(DOCK_STATES.indexOf(dockState) + 1) % DOCK_STATES.length], true);
  });
  if (landscapeMq && landscapeMq.addEventListener) {
    landscapeMq.addEventListener('change', () => {
      if (!dockStored && !localStorageHasDock()) applyDock(landscapeMq.matches ? 'mini' : 'full', false);
    });
  }
  function localStorageHasDock() {
    try {
      return DOCK_STATES.includes(localStorage.getItem(DOCK_KEY));
    } catch (_) {
      return false;
    }
  }

  tbPlay.addEventListener('click', () => playBtn.click());
  tbArp.addEventListener('click', () => arpLed.click());
  tbOctDec.addEventListener('click', () => octDec.click());
  tbOctInc.addEventListener('click', () => octInc.click());
  const bpmNow = () => engine.getParam(PARAM_ID.BPM);
  const setBpm = (v) => engine.setParam(PARAM_ID.BPM, Math.max(40, Math.min(240, Math.round(v * 10) / 10)), true);
  const holdRepeat = (btn, fn) => {
    let t1 = null;
    let t2 = null;
    const stop = () => {
      clearTimeout(t1);
      clearInterval(t2);
      t1 = t2 = null;
    };
    btn.addEventListener('pointerdown', (e) => {
      if (e.button !== undefined && e.button > 0) return;
      stop();
      fn();
      t1 = setTimeout(() => {
        t2 = setInterval(fn, 80);
      }, 400);
    });
    ['pointerup', 'pointercancel', 'pointerleave', 'blur'].forEach((ev) => btn.addEventListener(ev, stop));
    btn.addEventListener('contextmenu', (e) => e.preventDefault());
    btn.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        fn();
      }
    });
  };

  let tempoSync = null;
  const openTempo = () => {
    const wrap = document.createElement('div');
    wrap.className = 'kb-tempo';
    const num = document.createElement('input');
    num.type = 'number';
    num.min = '40';
    num.max = '240';
    num.step = '0.1';
    num.inputMode = 'decimal';
    num.className = 's2-num-input kb-tempo-num';
    num.setAttribute('aria-label', 'Tempo in BPM');
    const range = document.createElement('input');
    range.type = 'range';
    range.min = '40';
    range.max = '240';
    range.step = '1';
    range.className = 'kb-tempo-range';
    range.setAttribute('aria-label', 'Tempo slider');
    const steps = document.createElement('div');
    steps.className = 'kb-tempo-steps';
    [-5, -0.5, 0.5, 5].forEach((d) => {
      const b = mkBtn('s2-step-btn kb-tempo-step', (d > 0 ? '+' : '−') + Math.abs(d), `${d > 0 ? 'Increase' : 'Decrease'} tempo by ${Math.abs(d)}`);
      holdRepeat(b, () => setBpm(bpmNow() + d));
      steps.appendChild(b);
    });
    const tapBtn = mkBtn('s2-toggle is-cyan kb-tempo-tap', 'TAP TEMPO', 'Tap tempo');
    let taps = [];
    tapBtn.addEventListener('click', () => {
      const now = performance.now();
      if (taps.length && now - taps[taps.length - 1] > 2000) taps = [];
      taps.push(now);
      if (taps.length > 4) taps.shift();
      if (taps.length >= 2) setBpm(60000 / ((taps[taps.length - 1] - taps[0]) / (taps.length - 1)));
    });
    num.addEventListener('change', () => setBpm(Number(num.value) || bpmNow()));
    range.addEventListener('input', () => setBpm(Number(range.value)));
    wrap.append(num, range, steps, tapBtn);
    tempoSync = () => {
      const v = bpmNow();
      if (document.activeElement !== num) num.value = String(Math.round(v * 10) / 10);
      range.value = String(Math.round(v));
    };
    tempoSync();
    openSheet({ title: 'TEMPO', content: wrap, onClose: () => (tempoSync = null) });
  };
  tbBpm.addEventListener('click', openTempo);
  const syncTempoSheet = () => {
    if (tempoSync) tempoSync();
  };

  setGroupExclusive('kb-sheet', false);
  let sheetSections = null;
  const buildSections = () => {
    const mk = (id, title, defaultOpen, kids) => {
      const card = document.createElement('section');
      card.className = 'kb-sec';
      const head = document.createElement('div');
      head.className = 'kb-sec-head';
      const t = document.createElement('span');
      t.className = 'kb-sec-title';
      t.textContent = title;
      head.appendChild(t);
      const body = document.createElement('div');
      body.className = 'kb-sec-body';
      card.append(head, body);
      makeCollapsible(card, head, body, { id: 'kb-sheet-' + id, group: 'kb-sheet', defaultOpen });
      return { card, body, kids };
    };
    bendGrp.className = 'kb-group kb-bend-grp';
    const bendLbl = document.createElement('span');
    bendLbl.className = 's2-micro-lbl';
    bendLbl.textContent = 'BEND UP / DOWN';
    bendGrp.appendChild(bendLbl);
    return [
      mk('voicing', 'VOICING', true, [voiceGrp]),
      mk('tuning', 'TUNING', true, [tuneGrp]),
      mk('keys', 'KEYS', false, [octGrp, pianoGrp, bendGrp]),
      mk('seq', 'CLIP / ARP / TEMPO', false, [quickBar]),
    ];
  };

  tbGear.addEventListener('click', () => {
    releaseHeldKeys();
    if (!sheetSections) sheetSections = buildSections();
    const wrap = document.createElement('div');
    wrap.className = 'kb-sheet';
    sheetSections.forEach((sec) => {
      sec.kids.forEach((k) => sec.body.appendChild(k));
      wrap.appendChild(sec.card);
    });
    bendGrp.appendChild(rangeBox);
    syncAll();
    syncTune();
    openSheet({
      title: 'KEYBOARD',
      content: wrap,
      onClose: () => {
        topStrip.append(voiceGrp, octGrp, tuneGrp, pianoGrp);
        root.insertBefore(topStrip, dockBar);
        wheelsGrp.insertBefore(rangeBox, modWheel.el);
        syncAll();
        syncTune();
      },
    });
  });

  const dockEl = container;
  if (typeof ResizeObserver === 'function') {
    const setDockH = () => {
      const h = Math.round(dockEl.getBoundingClientRect().height * 100) / 100;
      document.documentElement.style.setProperty('--dock-h', `${h}px`);
    };
    new ResizeObserver(setDockH).observe(dockEl);
    setDockH();
  }

  const NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  const IS_BLACK = [false, true, false, true, false, false, true, false, true, false, true, false];
  const KB_PREFS_KEY = 'bass-synth-kb-prefs-v1';
  const kbPrefs = { keys: 25, tall: false, vel: true, names: false, bendUp: 2, bendDown: 2 };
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
  const bendRange = (dir) => Math.max(0, Math.min(24, Number(dir > 0 ? kbPrefs.bendUp : kbPrefs.bendDown) || 0));

  // Pitch wheel (springs back) with up / down range, and mod wheel (stays where it is left)
  const makeWheel = (cls, label, onValue, spring) => {
    const w = document.createElement('div');
    w.className = 'kb-wheel ' + cls;
    w.style.touchAction = 'none';
    w.setAttribute('role', 'slider');
    w.setAttribute('aria-label', label);
    w.setAttribute('aria-orientation', 'vertical');
    w.tabIndex = 0;
    const thumb = document.createElement('div');
    thumb.className = 'kb-wheel-thumb';
    w.appendChild(thumb);
    let active = null;
    const lo = spring ? -1 : 0;
    const show = (v) => {
      const t = (v - lo) / (1 - lo);
      thumb.style.top = `calc(${(1 - t).toFixed(4)} * (100% - 14px))`;
      w.setAttribute('aria-valuenow', v.toFixed(2));
    };
    const fromEvent = (e) => {
      const r = w.getBoundingClientRect();
      const t = 1 - Math.max(0, Math.min(1, (e.clientY - r.top - 6) / Math.max(1, r.height - 12)));
      return lo + t * (1 - lo);
    };
    w.addEventListener('pointerdown', (e) => {
      if (active !== null) return;
      e.preventDefault();
      active = e.pointerId;
      try {
        w.setPointerCapture(e.pointerId);
      } catch (_) {}
      const v = fromEvent(e);
      show(v);
      onValue(v);
    });
    w.addEventListener('pointermove', (e) => {
      if (active !== e.pointerId) return;
      e.preventDefault();
      const v = fromEvent(e);
      show(v);
      onValue(v);
    });
    const release = (e) => {
      if (active !== e.pointerId) return;
      active = null;
      if (spring) {
        show(0);
        onValue(0);
      }
    };
    w.addEventListener('pointerup', release);
    w.addEventListener('pointercancel', release);
    show(spring ? 0 : 0);
    return { el: w, show, busy: () => active !== null };
  };
  const wheelRouted = () => {
    for (let sl = 0; sl < MOD_SLOT_COUNT; sl++) {
      if (engine.getParam(matrixParam(sl, 0)) === 25 || engine.getParam(matrixParam(sl, 5)) === 25) return true;
    }
    return false;
  };
  const pitchWheel = makeWheel('kb-wheel-pitch', 'Pitch bend', (v) => {
    engine.setParam(PARAM_ID.PITCH_BEND_ST, v * bendRange(v), false);
  }, true);
  const modWheel = makeWheel('kb-wheel-mod', 'Mod wheel', (v) => {
    engine.setParam(PARAM_ID.MOD_WHEEL, v, false);
    // With no Mod Wheel routing in the matrix the wheel drives Macro 1, like a hardware wheel does here
    if (!wheelRouted()) engine.setParam(PARAM_ID.MACRO_1, v, false);
  }, false);
  const rangeBox = document.createElement('div');
  rangeBox.className = 'kb-bend-range';
  const mkRange = (prop, sign, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'kb-bend-btn';
    b.title = title;
    b.setAttribute('aria-label', title);
    const paint = () => (b.textContent = (sign < 0 ? '-' : '') + bendRange(sign));
    b.addEventListener('click', () => {
      const txt = window.prompt(title + ' (0-24 semitones)', String(bendRange(sign)));
      const v = txt == null ? NaN : Math.abs(Number(txt));
      if (!Number.isFinite(v)) return;
      kbPrefs[prop] = Math.max(0, Math.min(24, Math.round(v)));
      saveKbPrefs();
      paint();
    });
    paint();
    return b;
  };
  rangeBox.appendChild(mkRange('bendUp', 1, 'Pitch bend up range'));
  rangeBox.appendChild(mkRange('bendDown', -1, 'Pitch bend down range'));
  wheelsGrp.appendChild(pitchWheel.el);
  wheelsGrp.appendChild(rangeBox);
  wheelsGrp.appendChild(modWheel.el);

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
  tbKeys.addEventListener('click', () => sizeBtn.click());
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
    tbOct.textContent = `C${baseOctave}`;
    const NUM_KEYS = kbPrefs.keys;
    sizeBtn.textContent = `${Math.round((NUM_KEYS - 1) / 12)} OCT`;
    tbKeys.textContent = `${Math.round((NUM_KEYS - 1) / 12)} OCT`;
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
                engine.setParam(PARAM_ID.PITCH_BEND_ST, bendNorm * bendRange(bendNorm), false);
              } else if (status === 0xb0) {
                const used = engine.handleMidiCc(d1, d2 / 127);
                if (d1 === 1) engine.setParam(PARAM_ID.MOD_WHEEL, d2 / 127, false);
                // With no Mod Wheel routing in the matrix the wheel keeps driving Macro 1
                let wheelRouted = false;
                for (let s = 0; s < MOD_SLOT_COUNT && !wheelRouted; s++) {
                  wheelRouted = engine.getParam(matrixParam(s, 0)) === 25 || engine.getParam(matrixParam(s, 5)) === 25;
                }
                if (!used && d1 === 1 && !wheelRouted) engine.setParam(PARAM_ID.MACRO_1, d2 / 127, false);
                else if (!used && d1 === 64 && engine.getParam(1500) >= 0.5) engine.setParam(1506, d2 >= 64 ? 1 : 0, false);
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
    if (!pitchWheel.busy()) pitchWheel.show(Math.max(-1, Math.min(1, pb / (bendRange(pb) || 1))));
    if (!modWheel.busy()) modWheel.show(Math.max(0, Math.min(1, engine.getParam(PARAM_ID.MOD_WHEEL))));

    const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    playBtn.textContent = playing ? '■' : '▶';
    playBtn.setAttribute('aria-label', playing ? 'Stop clip' : 'Play clip');
    playBtn.classList.toggle('is-active', playing);
    const clipOn = engine.getParam(1929) >= 0.5;
    clipLed.classList.toggle('is-on', clipOn);
    seqGrp.classList.toggle('is-enabled', clipOn);
    const arpOn = engine.getParam(1500) >= 0.5;
    arpLed.classList.toggle('is-on', arpOn);
    arpGrp.classList.toggle('is-enabled', arpOn);
    latchBtn.classList.toggle('is-active', engine.getParam(1506) >= 0.5);
    const sw = Math.round(engine.getParam(1505) * 100);
    swVal.textContent = sw > 0 ? sw + '%' : 'OFF';

    bpmInput.value = String(Math.round(engine.getParam(PARAM_ID.BPM)));

    tbPlay.textContent = playing ? '\u25A0' : '\u25B6';
    tbPlay.setAttribute('aria-label', playing ? 'Stop clip' : 'Play clip');
    tbPlay.classList.toggle('is-active', playing);
    tbArp.classList.toggle('is-active', arpOn);
    const bv = engine.getParam(PARAM_ID.BPM);
    tbBpm.textContent = String(Number.isInteger(bv) ? bv : Math.round(bv * 10) / 10);
    syncTempoSheet();
  }

  function renderFrame(telemetry) {
    const t = telemetry || engine.getTelemetry();
    if (!t || t.length < 808) return;

    // Keys light up for the notes the arp and the clip player generate
    const gen = t.length >= 832 ? [Math.round(t[829]), Math.round(t[831])] : [-1, -1];
    if (gen[0] !== genNotes[0] || gen[1] !== genNotes[1]) {
      genNotes.forEach((n) => {
        const el = n >= 0 ? keyElemByMidi.get(n) : null;
        if (el) el.classList.remove('is-gen');
      });
      gen.forEach((n) => {
        const el = n >= 0 ? keyElemByMidi.get(n) : null;
        if (el) el.classList.add('is-gen');
      });
      genNotes = gen;
    }
    playBtn.classList.toggle('is-running', t.length >= 832 && t[830] >= 0);
  }
  let genNotes = [-1, -1];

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
      id === PARAM_ID.MOD_WHEEL ||
      id === 1929 ||
      id === 1500 ||
      id === 1505 ||
      id === 1506 ||
      id === PARAM_ID.BPM
    ) {
      syncAll();
    }
  });
  engine.on('refresh', syncAll);
  engine.on('preset', syncAll);

  // SONG page: the keyboard stays hidden unless the page's keyboard toggle shows it.
  let kbSong = false;
  let kbSongShown = false;
  let kbBeforeSong = null;
  const kbPaintSong = () => {
    root.dataset.kbPage = kbSong ? 'song' : '';
    container.classList.toggle('is-song-hidden', kbSong && !kbSongShown);
    window.dispatchEvent(new CustomEvent('kb-shown', { detail: { shown: !kbSong || kbSongShown } }));
  };
  window.addEventListener('kb-page', (e) => {
    const song = !!(e.detail && e.detail.page === 'arrange');
    if (song === kbSong) return;
    kbSong = song;
    if (song) {
      kbBeforeSong = dockState;
      releaseHeldKeys();
      applyDock(kbSongShown ? kbBeforeSong || 'full' : 'hidden', false);
    } else if (kbBeforeSong) {
      applyDock(kbBeforeSong, false);
      kbBeforeSong = null;
    }
    kbPaintSong();
  });
  window.addEventListener('kb-toggle', (e) => {
    if (!kbSong) return;
    kbSongShown = e.detail && typeof e.detail.shown === 'boolean' ? e.detail.shown : !kbSongShown;
    releaseHeldKeys();
    applyDock(kbSongShown ? (kbBeforeSong && kbBeforeSong !== 'hidden' ? kbBeforeSong : 'full') : 'hidden', false);
    kbPaintSong();
  });

  buildKeyboardKeys();
  syncAll();
  applyDock(dockState, false);

  return {
    syncAll,
    renderFrame,
    setActiveNote,
    openTempo,
  };
}

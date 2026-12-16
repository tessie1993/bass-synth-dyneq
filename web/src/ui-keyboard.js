// reference-style bottom strip: pitch and mod wheels, CLIP / ARP launch buttons, TRANSPOSE / KEY / SCALE / SWING,
// multi-touch + mouse + QWERTY + Web MIDI piano keyboard, voicing controls

import { UI_THEME } from './ui-theme.js';
import { PARAM_ID, PARAM_META, TELE, NOTE_CLASS_NAMES, paramEditText, paramParseText, wheelSourceId, NAV, KB_BAR_LABELS, WHEEL, wheelThumb } from './web-audio.js';
import { createKnob } from './ui-knob.js';
import { SEQ_ID } from './seq-data.js';
import { openSheet, closeActiveSheet, makeCollapsible, setGroupExclusive, onLayoutReset } from './ui-shell.js';
import { attachResize } from './ui-resize.js';
import { ASSET_TARGET, currentTuning, importAndReport, onAssetChange, pickFiles, useTuning } from './asset-import.js';

// modHooks.registerModSource makes the mod wheel's tab a modulation source (mod-assign.js)
export function mountKeyboardBar(container, host, modHooks) {
  if (!container) throw new Error('mountKeyboardBar requires a container element');

  const root = document.createElement('div');
  root.className = 'kb-dock';
  container.innerHTML = '';
  container.appendChild(root);

  const sq = (fn, ...a) => host.seqCall(fn, ...a);
  const sqText = (fn, ...a) => host.seqText(sq(fn, ...a));
  const gp = (id) => host.getParam(id);
  const ptext = (id) => sqText('seq_param_text', id, gp(id));
  const stepParam = (id, d, undo) => host.setParam(id, sq('seq_param_step', id, gp(id), d), undo);
  const holdOn = () => gp(SEQ_ID.KB_HOLD) >= 0.5;
  const SCALES = host.scaleList();
  const activeNotes = new Set();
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
    const cur = host.getParam(PARAM_ID.MONO) >= 0.5 ? 1 : 0;
    host.setParam(PARAM_ID.MONO, cur ? 0 : 1, true);
  });

  const voiceFlag = (id, label, cls, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-toggle is-cyan ' + cls;
    b.textContent = label;
    b.title = title;
    b.addEventListener('click', () => host.setParam(id, host.getParam(id) >= 0.5 ? 0 : 1, true));
    return b;
  };
  const legatoBtn = voiceFlag(PARAM_ID.LEGATO, 'LEGATO', 'kb-legato-btn', 'Mono: overlapping notes do not retrigger envelopes and LFOs');
  const alwaysBtn = voiceFlag(PARAM_ID.PORTA_ALWAYS, 'ALWAYS', 'kb-always-btn', 'Glide on every note; off = only when notes overlap');

  const glideKnob = createKnob(voiceGrp, {
    label: 'GLIDE',
    host,
    paramId: PARAM_ID.GLIDE_MS,
    size: 36,
    color: UI_THEME.sig,
    onReset: () => host.resetParam(PARAM_ID.GLIDE_MS),
    onStart: () => host.editBegin(),
    onEnd: () => host.editEnd(),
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
    app.synthUi.setSubTab(mode === 'arp' ? 'arp' : 'clip');
  };
  const ledFor = (id, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-led-btn kb-seq-led';
    b.title = title;
    b.setAttribute('aria-label', title);
    b.addEventListener('click', () => host.setParam(id, host.getParam(id) >= 0.5 ? 0 : 1, true));
    return b;
  };
  const seqGrp = document.createElement('div');
  seqGrp.className = 'kb-group kb-seq kb-clip-grp';
  const clipLed = ledFor(SEQ_ID.CLIP_ON, 'Enable clip playback');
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
    host.ensureRunning().catch(() => {});
    const cur = host.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5 ? 1 : 0;
    if (!cur && gp(SEQ_ID.CLIP_ON) < 0.5) host.setParam(SEQ_ID.CLIP_ON, 1, false);
    host.setParam(PARAM_ID.PATTERN_PLAY, cur ? 0 : 1, true);
  });
  seqGrp.appendChild(clipLed);
  seqGrp.appendChild(clipOpen);
  seqGrp.appendChild(playBtn);
  quickBar.appendChild(seqGrp);

  const arpGrp = document.createElement('div');
  arpGrp.className = 'kb-group kb-seq kb-arp-grp';
  const arpLed = ledFor(SEQ_ID.ARP_ON, 'Enable arpeggiator');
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
  latchBtn.addEventListener('click', () => host.setParam(SEQ_ID.ARP_LATCH, gp(SEQ_ID.ARP_LATCH) >= 0.5 ? 0 : 1, true));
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
  const bpmMeta = PARAM_META[PARAM_ID.BPM];
  bpmInput.min = String(bpmMeta.min);
  bpmInput.max = String(bpmMeta.max);
  bpmInput.step = '1';
  bpmInput.inputMode = 'numeric';
  bpmInput.className = 's2-num-input kb-bpm-input';
  bpmInput.setAttribute('aria-label', 'Tempo in BPM');
  bpmInput.addEventListener('change', () => setBpm(paramParseText(PARAM_ID.BPM, bpmInput.value)));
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
  holdBtn.addEventListener('click', () => host.setParam(SEQ_ID.KB_HOLD, holdOn() ? 0 : 1));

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
  const syncTune = () => (trVal.textContent = ptext(SEQ_ID.KB_TRANSPOSE));
  trDec.addEventListener('click', () => stepParam(SEQ_ID.KB_TRANSPOSE, -1));
  trInc.addEventListener('click', () => stepParam(SEQ_ID.KB_TRANSPOSE, 1));
  tuneGrp.appendChild(trDec);
  tuneGrp.appendChild(trVal);
  tuneGrp.appendChild(trInc);
  tuneLbl('KEY');
  const keySel = document.createElement('select');
  keySel.className = 's2-select';
  keySel.setAttribute('aria-label', 'Key');
  NOTE_CLASS_NAMES.forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    keySel.appendChild(o);
  });
  keySel.addEventListener('change', () => {
    host.setParam(SEQ_ID.KB_KEY, Number(keySel.value));
    buildKeyboardKeys();
  });
  tuneGrp.appendChild(keySel);
  tuneLbl('SCALE');
  const scaleSel = document.createElement('select');
  scaleSel.className = 's2-select';
  scaleSel.setAttribute('aria-label', 'Scale');
  SCALES.forEach((sc, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = sc.name;
    scaleSel.appendChild(o);
  });
  scaleSel.addEventListener('change', () => {
    host.setParam(SEQ_ID.KB_SCALE, Number(scaleSel.value));
    buildKeyboardKeys();
  });
  tuneGrp.appendChild(scaleSel);
  // Tuning file (.tun / .scl) for this device, not the patch
  tuneLbl('TUNING');
  const tunBtn = document.createElement('button');
  tunBtn.type = 'button';
  tunBtn.className = 's2-step-btn kb-tun-btn';
  tunBtn.setAttribute('aria-label', 'Tuning file');
  const syncTunBtn = () => {
    const t = currentTuning();
    tunBtn.textContent = t ? t.name : '12-TET';
    tunBtn.title = t ? `Tuning file: ${t.name}` : 'Equal temperament: load a .tun or .scl tuning file';
  };
  tunBtn.addEventListener('click', () => {
    const box = document.createElement('div');
    box.className = 'ai-menu';
    const item = (label, fn, disabled) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 's2-toggle s2-menu-item ai-menu-item';
      b.textContent = label;
      b.disabled = !!disabled;
      b.addEventListener('click', () => {
        closeActiveSheet();
        fn();
      });
      box.appendChild(b);
    };
    item('LOAD TUNING (.tun / .scl)…', () =>
      pickFiles({ multiple: false }).then((files) => {
        if (files.length) importAndReport(host, files, { target: ASSET_TARGET.PAGE });
      })
    );
    item('CLEAR TUNING', () => useTuning(host, null), !currentTuning());
    openSheet({ title: 'TUNING', content: box });
  });
  onAssetChange((kind) => {
    if (kind === 'tuning') syncTunBtn();
  });
  syncTunBtn();
  tuneGrp.appendChild(tunBtn);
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
  swDec.addEventListener('click', () => stepParam(SEQ_ID.SWING, -1, true));
  swInc.addEventListener('click', () => stepParam(SEQ_ID.SWING, 1, true));
  tuneGrp.appendChild(swDec);
  tuneGrp.appendChild(swVal);
  tuneGrp.appendChild(swInc);
  // The swing division: the note length whose every second note swing delays (shown while swing is on)
  const swDiv = document.createElement('select');
  swDiv.className = 's2-select';
  swDiv.setAttribute('aria-label', 'Swing division');
  sqText('kb_swing_divs').split('\n').forEach((n, i) => {
    const o = document.createElement('option');
    o.value = String(i);
    o.textContent = n;
    swDiv.appendChild(o);
  });
  swDiv.addEventListener('change', () => host.setParam(SEQ_ID.SWING_DIV, Number(swDiv.value), true));
  tuneGrp.appendChild(swDiv);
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
  playArea.appendChild(quickBar);
  playArea.appendChild(keysOuter);
  root.appendChild(playArea);

  // ==========================================================
  // PHONE DOCK: toolbar, three-state handle, settings sheet
  // ==========================================================
  // The dock toggles between hidden (a slim bar) and its shown size (full or compact, chosen in the settings sheet);
  // both persist. With nothing stored, landscape starts hidden and portrait full.
  const DOCK_KEY = 'bass-synth-kb-dock-v1';
  const DOCK_SIZE_KEY = 'bass-synth-kb-size-v1';
  const DOCK_STATES = ['full', 'mini', 'hidden'];
  const landscapeMq = window.matchMedia ? window.matchMedia('(orientation: landscape)') : null;
  let dockStored = null;
  let dockSize = 'full';
  try {
    const v = localStorage.getItem(DOCK_KEY);
    if (DOCK_STATES.includes(v)) dockStored = v;
    const z = localStorage.getItem(DOCK_SIZE_KEY);
    if (z === 'full' || z === 'mini') dockSize = z;
    else if (dockStored && dockStored !== 'hidden') dockSize = dockStored;
  } catch (_) {}
  let dockState = dockStored || (landscapeMq && landscapeMq.matches ? 'hidden' : dockSize);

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
  // One octave control: the octave shown, a tap opens its steps
  const tbOctDec = mkBtn('s2-step-btn kb-oct-step', '−', 'Octave down');
  const tbOct = mkBtn('kb-tb-btn kb-tb-octave', '', 'Octave');
  tbOct.setAttribute('aria-haspopup', 'dialog');
  const tbOctVal = document.createElement('span');
  tbOctVal.className = 'kb-oct-val';
  const tbOctInc = mkBtn('s2-step-btn kb-oct-step', '+', 'Octave up');
  const octSheet = document.createElement('div');
  octSheet.className = 'kb-oct-sheet';
  octSheet.append(tbOctDec, tbOctVal, tbOctInc);
  tbOct.addEventListener('click', () => openSheet({ title: KB_BAR_LABELS[1], content: octSheet }));
  // The MOD source tab of mod-assign.js docks here on a phone, instead of floating over the page
  const tbMod = document.createElement('span');
  tbMod.className = 'kb-tb-mod';
  const tbPlay = mkBtn('kb-tb-btn kb-tb-play', '▶', 'Play clip');
  const tbArp = mkBtn('kb-tb-btn kb-tb-arp', 'ARP', 'Arpeggiator on');
  const tbBpmGrp = document.createElement('div');
  tbBpmGrp.className = 'kb-tb-bpmgrp';
  const tbBpm = mkBtn('kb-tb-btn kb-tb-bpm', '', 'Tempo');
  tbBpmGrp.append(tbBpm);
  const tbGear = mkBtn('kb-tb-btn kb-tb-gear', '⚙', 'Keyboard settings');
  dockBar.append(dockHandle, tbOct, tbPlay, tbArp, tbBpmGrp, tbMod, tbGear);
  const trayTab = modHooks && modHooks.trayTab;
  if (trayTab && window.matchMedia) {
    const home = trayTab.parentNode;
    const phoneMq = window.matchMedia('(max-width: 599.98px), (max-width: 1099px) and (max-height: 520px) and (orientation: landscape)');
    const dockTab = () => {
      if (phoneMq.matches) tbMod.appendChild(trayTab);
      else if (home) home.insertBefore(trayTab, home.firstChild);
    };
    phoneMq.addEventListener('change', dockTab);
    dockTab();
  }
  // The bar is the page's transport row, not part of the keyboard: it sits under the header and stays there
  // while the page scrolls; the keyboard alone is left at the bottom.
  const shellEl = container.closest('.app-shell');
  const headerEl = shellEl && shellEl.querySelector(':scope > .app-header');
  if (shellEl && headerEl) headerEl.insertAdjacentElement('afterend', dockBar);
  else root.insertBefore(dockBar, playArea);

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

  const sizeSyncs = [];
  function applyDock(state, persist) {
    if (!DOCK_STATES.includes(state)) state = 'full';
    if (state !== dockState || persist) releaseHeldKeys();
    dockState = state;
    if (state !== 'hidden') dockSize = state;
    root.dataset.kbState = state;
    dockBar.dataset.kbState = state;
    requestAnimationFrame(() => window.dispatchEvent(new Event('resize')));
    const shown = state !== 'hidden';
    const label = shown ? 'Hide keyboard' : 'Show keyboard';
    dockHandle.setAttribute('aria-label', label);
    dockHandle.setAttribute('aria-expanded', shown ? 'true' : 'false');
    dockHandle.setAttribute('aria-controls', playArea.id);
    dockHandle.title = label;
    sizeSyncs.forEach((fn) => fn());
    if (persist) {
      try {
        localStorage.setItem(DOCK_KEY, state);
        localStorage.setItem(DOCK_SIZE_KEY, dockSize);
      } catch (_) {}
    }
  }
  if (!playArea.id) playArea.id = 'kb-play-area';
  dockHandle.addEventListener('click', () => {
    applyDock(dockState === 'hidden' ? dockSize : 'hidden', true);
  });
  if (landscapeMq && landscapeMq.addEventListener) {
    landscapeMq.addEventListener('change', () => {
      if (!dockStored && !localStorageHasDock()) applyDock(landscapeMq.matches ? 'hidden' : dockSize, false);
    });
  }
  // Reset layout: the dock as it starts with nothing stored
  onLayoutReset(() => {
    try {
      localStorage.removeItem(DOCK_KEY);
      localStorage.removeItem(DOCK_SIZE_KEY);
    } catch (_) {}
    dockStored = null;
    dockSize = 'full';
    applyDock(landscapeMq && landscapeMq.matches ? 'hidden' : 'full', false);
  });
  // Keyboard height from its drag handle (ui-resize.js); a compact size is the COMPACT dock
  let kbSize = null;
  // Shown size, in the settings sheet: the dock bar keeps a single show / hide toggle
  const sizeGrp = document.createElement('div');
  sizeGrp.className = 'kb-group kb-size-grp';
  sizeGrp.setAttribute('role', 'radiogroup');
  sizeGrp.setAttribute('aria-label', 'Keyboard size when shown');
  const sizeLbl = document.createElement('span');
  sizeLbl.className = 's2-micro-lbl';
  sizeLbl.textContent = 'SIZE WHEN SHOWN';
  sizeGrp.appendChild(sizeLbl);
  [['full', 'FULL'], ['mini', 'COMPACT']].forEach(([v, text]) => {
    const b = mkBtn('s2-toggle is-cyan kb-size-btn', text, '');
    b.setAttribute('role', 'radio');
    b.addEventListener('click', () => {
      if (v === 'full' && kbSize && kbSize.compact()) kbSize.reset();
      dockSize = v;
      applyDock(dockState === 'hidden' ? 'hidden' : v, true);
    });
    sizeSyncs.push(() => {
      b.classList.toggle('is-active', dockSize === v);
      b.setAttribute('aria-checked', dockSize === v ? 'true' : 'false');
    });
    sizeGrp.appendChild(b);
  });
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
  const bpmNow = () => gp(PARAM_ID.BPM);
  function setBpm(v) {
    if (v != null) host.setParam(PARAM_ID.BPM, sq('kb_bpm', v), true);
  }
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
    num.min = String(bpmMeta.min);
    num.max = String(bpmMeta.max);
    num.step = '0.1';
    num.inputMode = 'decimal';
    num.className = 's2-num-input kb-tempo-num';
    num.setAttribute('aria-label', 'Tempo in BPM');
    const range = document.createElement('input');
    range.type = 'range';
    range.min = String(bpmMeta.min);
    range.max = String(bpmMeta.max);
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
    tapBtn.addEventListener('click', () => {
      const bpm = host.tapTempo();
      if (bpm > 0) setBpm(bpm);
    });
    num.addEventListener('change', () => setBpm(paramParseText(PARAM_ID.BPM, num.value)));
    range.addEventListener('input', () => setBpm(Number(range.value)));
    wrap.append(num, range, steps, tapBtn);
    tempoSync = () => {
      if (document.activeElement !== num) num.value = ptext(PARAM_ID.BPM);
      range.value = String(bpmNow());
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
      mk('keys', 'KEYS', false, [sizeGrp, octGrp, pianoGrp, bendGrp]),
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
        root.insertBefore(topStrip, playArea);
        wheelsGrp.insertBefore(rangeBox, modStack);
        playArea.insertBefore(quickBar, keysOuter);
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

  const KB_PREFS_KEY = 'bass-synth-kb-prefs-v1';
  const kbPrefs = { keys: window.innerWidth < 600 ? 13 : 25, tall: false, vel: true, names: false, wheels: NAV.WHEELS_SHOWN === 1 };
  try {
    Object.assign(kbPrefs, JSON.parse(localStorage.getItem(KB_PREFS_KEY) || '{}'));
  } catch (_) {}
  const saveKbPrefs = () => {
    try {
      localStorage.setItem(KB_PREFS_KEY, JSON.stringify(kbPrefs));
    } catch (_) {}
  };
  kbPrefs.keys = sq('kb_key_count', kbPrefs.keys, 0);

  // Pitch wheel (springs back) with up / down range, and mod wheel (stays where it is left). The Rust engine sets the
  // wheel from the pointer; the thumb draws the value it reports.
  const makeWheel = (cls, label, wheel, id) => {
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
    let track = null;
    const show = () => {
      const v = host.getParam(id);
      thumb.style.top = `calc(${wheelThumb(wheel, v)} * (100% - 14px))`;
      w.setAttribute('aria-valuenow', String(v));
    };
    const send = (e, release) => host.wheelInput(wheel, release, e.clientY, track.top, track.height, e.timeStamp);
    w.addEventListener('pointerdown', (e) => {
      if (active !== null) return;
      e.preventDefault();
      active = e.pointerId;
      track = w.getBoundingClientRect();
      try {
        w.setPointerCapture(e.pointerId);
      } catch (_) {}
      send(e, false);
    });
    w.addEventListener('pointermove', (e) => {
      if (active !== e.pointerId) return;
      e.preventDefault();
      send(e, false);
    });
    const release = (e) => {
      if (active !== e.pointerId) return;
      active = null;
      send(e, true);
    };
    w.addEventListener('pointerup', release);
    w.addEventListener('pointercancel', release);
    host.on('param', (p) => {
      if (p === id) show();
    });
    host.on('refresh', show);
    show();
    return { el: w };
  };
  // With no Mod Wheel row the Rust engine opens Filter 1's cutoff from the wheel
  const pitchWheel = makeWheel('kb-wheel-pitch', 'Pitch bend', WHEEL.PITCH, SEQ_ID.PITCH_WHEEL);
  const modWheel = makeWheel('kb-wheel-mod', 'Mod wheel', WHEEL.MOD, PARAM_ID.MOD_WHEEL);
  // The tab above the strip is the wheel as a source: drag it onto a control, or arm it and tap one
  const modStack = document.createElement('div');
  modStack.className = 'kb-wheel-stack';
  const modTab = document.createElement('button');
  modTab.type = 'button';
  modTab.className = 'kb-wheel-src';
  modTab.textContent = 'MOD';
  modStack.append(modTab, modWheel.el);
  if (modHooks && modHooks.registerModSource) modHooks.registerModSource(modTab, wheelSourceId());
  const rangeBox = document.createElement('div');
  rangeBox.className = 'kb-bend-range';
  const mkRange = (id, title) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'kb-bend-btn';
    b.title = title;
    b.setAttribute('aria-label', title);
    const paint = () => (b.textContent = ptext(id));
    b.addEventListener('click', () => {
      const txt = window.prompt(`${title} (${PARAM_META[id].min}-${PARAM_META[id].max} semitones)`, paramEditText(id, gp(id)));
      const v = txt == null ? null : paramParseText(id, txt);
      if (v != null) host.setParam(id, v, true);
    });
    paint();
    rangePaint.push(paint);
    return b;
  };
  const rangePaint = [];
  rangeBox.appendChild(mkRange(SEQ_ID.BEND_UP, 'Pitch bend up range'));
  rangeBox.appendChild(mkRange(SEQ_ID.BEND_DOWN, 'Pitch bend down range'));
  wheelsGrp.appendChild(pitchWheel.el);
  wheelsGrp.appendChild(rangeBox);
  wheelsGrp.appendChild(modStack);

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
    kbPrefs.keys = sq('kb_key_count', kbPrefs.keys, 1);
    saveKbPrefs();
    buildKeyboardKeys();
  });
  pianoGrp.appendChild(sizeBtn);
  const tallBtn = prefToggle('TALL', 'tall', 'kb-tall-btn');
  tallBtn.addEventListener('click', () => {
    if (kbSize) kbSize.reset();
  });
  pianoGrp.appendChild(tallBtn);
  pianoGrp.appendChild(prefToggle('VEL', 'vel', 'kb-vel-btn'));
  pianoGrp.appendChild(prefToggle('NAMES', 'names', 'kb-names-btn'));
  pianoGrp.appendChild(prefToggle(KB_BAR_LABELS[0], 'wheels', 'kb-wheels-btn'));
  topStrip.appendChild(pianoGrp);

  function buildKeyboardKeys() {
    keysOuter.innerHTML = '';
    keyElemByMidi.clear();
    const octave = `C${sq('kb_octave', 0)}`;
    octBadge.textContent = octave;
    tbOct.textContent = octave;
    tbOctVal.textContent = octave;
    root.toggleAttribute('data-wheels', !!kbPrefs.wheels);
    const rows = host.seqNumsOut(5 * sq('kb_layout', kbPrefs.keys, gp(SEQ_ID.KB_KEY), gp(SEQ_ID.KB_SCALE)));
    sizeBtn.textContent = `${sq('seq_result', 0)} OCT`;
    const names = sqText('kb_names', kbPrefs.keys).split('\n');
    keysOuter.classList.toggle('is-tall', !!kbPrefs.tall);
    keysOuter.dataset.keys = String(kbPrefs.keys);
    names.forEach((line, i) => {
      const [name, cls] = line.split('\t');
      const [midi, black, left, width, flags] = rows.subarray(i * 5, i * 5 + 5);
      const key = document.createElement('div');
      key.dataset.midi = String(midi);
      key.setAttribute('role', 'button');
      key.setAttribute('aria-label', name);
      key.className = black ? 'kb-key kb-black' : 'kb-key kb-white';
      key.style.left = `${left}%`;
      key.style.width = `${width}%`;
      if (!black && (flags & KEY.C || kbPrefs.names)) {
        const lbl = document.createElement('span');
        lbl.className = 'kb-key-lbl';
        lbl.textContent = flags & KEY.C ? name : cls;
        key.appendChild(lbl);
      }
      key.classList.toggle('is-root', !!(flags & KEY.ROOT));
      key.classList.toggle('is-off-scale', !!(flags & KEY.OFF_SCALE));
      key.classList.toggle('is-active', activeNotes.has(midi));
      keysOuter.appendChild(key);
      keyElemByMidi.set(midi, key);
    });
  }
  const KEY = { ROOT: 1, OFF_SCALE: 2, C: 4 };

  const shiftOctave = (d) => {
    sq('kb_octave', d);
    buildKeyboardKeys();
  };
  octDec.addEventListener('click', () => shiftOctave(-1));
  octInc.addEventListener('click', () => shiftOctave(1));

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

  // HOLD latching happens in the Rust engine: a key up is ignored and a second press releases the note.
  function triggerKeyOn(midi, velocity) {
    host.ensureRunning().catch(() => {});
    host.noteOn(midi, velocity);
  }

  function triggerKeyOff(midi) {
    host.noteOff(midi);
  }

  function touchVelocity(midi, clientY) {
    const el = keyElemByMidi.get(midi);
    const r = el ? el.getBoundingClientRect() : null;
    return sq('kb_velocity', r ? (clientY - r.top) / r.height : NaN, kbPrefs.vel ? 1 : 0);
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
    if (!pointerNoteMap.has(e.pointerId) || holdOn()) return;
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
  window.addEventListener('keydown', (e) => {
    if (e.repeat || e.ctrlKey || e.metaKey || e.altKey) return;
    const tag = e.target && e.target.tagName ? e.target.tagName.toUpperCase() : '';
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    const midi = sq('kb_code_note', host.seqTextIn(e.code));
    if (midi < 0) return;
    e.preventDefault();
    if (!qwertyDown.has(e.code)) {
      qwertyDown.set(e.code, midi);
      triggerKeyOn(midi, sq('kb_velocity', NaN, 0));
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
            input.onmidimessage = (ev) => host.handleMidiMessage(ev.data, ev.timeStamp);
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
    const isMono = host.getParam(PARAM_ID.MONO) >= 0.5;
    monoBtn.textContent = isMono ? 'MONO' : 'POLY';
    monoBtn.classList.toggle('is-active', isMono);
    legatoBtn.classList.toggle('is-active', host.getParam(PARAM_ID.LEGATO) >= 0.5);
    alwaysBtn.classList.toggle('is-active', host.getParam(PARAM_ID.PORTA_ALWAYS) >= 0.5);

    glideKnob.refresh();
    rangePaint.forEach((f) => f());
    holdBtn.classList.toggle('is-active', holdOn());
    holdBtn.setAttribute('aria-pressed', holdOn() ? 'true' : 'false');
    syncTune();
    keySel.value = String(gp(SEQ_ID.KB_KEY));
    scaleSel.value = String(gp(SEQ_ID.KB_SCALE));

    const playing = host.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    playBtn.textContent = playing ? '■' : '▶';
    playBtn.setAttribute('aria-label', playing ? 'Stop clip' : 'Play clip');
    playBtn.classList.toggle('is-active', playing);
    const clipOn = gp(SEQ_ID.CLIP_ON) >= 0.5;
    clipLed.classList.toggle('is-on', clipOn);
    seqGrp.classList.toggle('is-enabled', clipOn);
    const arpOn = gp(SEQ_ID.ARP_ON) >= 0.5;
    arpLed.classList.toggle('is-on', arpOn);
    arpGrp.classList.toggle('is-enabled', arpOn);
    latchBtn.classList.toggle('is-active', gp(SEQ_ID.ARP_LATCH) >= 0.5);
    swVal.textContent = ptext(SEQ_ID.SWING);
    swDiv.hidden = !(gp(SEQ_ID.SWING) > 0);
    swDiv.value = String(gp(SEQ_ID.SWING_DIV));

    bpmInput.value = ptext(PARAM_ID.BPM);

    tbPlay.textContent = playing ? '\u25A0' : '\u25B6';
    tbPlay.setAttribute('aria-label', playing ? 'Stop clip' : 'Play clip');
    tbPlay.classList.toggle('is-active', playing);
    tbArp.classList.toggle('is-active', arpOn);
    tbBpm.textContent = ptext(PARAM_ID.BPM);
    syncTempoSheet();
  }

  function renderFrame(telemetry) {
    const t = telemetry || host.getTelemetry();
    if (!t || t.length <= TELE.clipNote) return;

    // Keys light up for the notes the arp and the clip player generate
    const gen = [Math.round(t[TELE.arpNote]), Math.round(t[TELE.clipNote])];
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
    playBtn.classList.toggle('is-running', t[TELE.clipPos] >= 0);
  }
  let genNotes = [-1, -1];

  host.on('note', (ev) => {
    if (!ev) return;
    setActiveNote(ev.note, ev.on);
  });
  const SYNC_IDS = new Set([
    PARAM_ID.MONO, PARAM_ID.LEGATO, PARAM_ID.PORTA_ALWAYS, PARAM_ID.GLIDE_MS, PARAM_ID.PITCH_BEND_ST, PARAM_ID.PATTERN_PLAY,
    PARAM_ID.BPM, SEQ_ID.KB_TRANSPOSE, SEQ_ID.KB_KEY, SEQ_ID.KB_SCALE, SEQ_ID.BEND_UP, SEQ_ID.BEND_DOWN,
    SEQ_ID.KB_HOLD, SEQ_ID.CLIP_ON, SEQ_ID.ARP_ON, SEQ_ID.SWING, SEQ_ID.SWING_DIV, SEQ_ID.ARP_LATCH,
  ]);
  host.on('param', (id) => {
    if (SYNC_IDS.has(id)) syncAll();
  });
  host.on('refresh', syncAll);
  host.on('preset', syncAll);

  buildKeyboardKeys();
  syncAll();
  applyDock(dockState, false);
  kbSize = attachResize({
    host,
    area: 'keys',
    label: 'keyboard',
    target: keysOuter,
    place: (el) => root.insertBefore(el, playArea),
    apply: (px, is, user) => {
      if (px) root.style.setProperty('--kb-keys-h', px + 'px');
      else root.style.removeProperty('--kb-keys-h');
      root.toggleAttribute('data-sized', !!px);
      if (user && dockState !== 'hidden' && is.compact !== (dockState === 'mini')) applyDock(is.compact ? 'mini' : 'full', true);
    },
  });

  return {
    syncAll,
    renderFrame,
    setActiveNote,
    openTempo,
  };
}

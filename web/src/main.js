// Application Bootstrap: Unites Serum 2 Bass Synth, Melda MAutoDynamicEq,
// Multi-Touch Keyboard/Sequencer Dock, AudioContext Gesture Unlock & RAF Loop.

import { PARAM_ID, PRESET_NAMES, PRESET_CATEGORIES } from './params.js';
import { BassSynthAudioEngine } from './audio-engine.js';
import { mountSynthUi } from './ui-synth.js';
import { mountDynamicEqUi } from './ui-eq.js';
import { mountKeyboardBar } from './ui-keyboard.js';

function bootstrapBassSynthApp() {
  const headerEl = document.getElementById('app-header');
  const workspaceEl = document.getElementById('main-workspace');
  const synthPane = document.getElementById('synth-pane');
  const eqPane = document.getElementById('eq-pane');
  const keyboardDock = document.getElementById('keyboard-dock');

  if (!headerEl || !workspaceEl || !synthPane || !eqPane || !keyboardDock) {
    throw new Error('Missing required application mount containers');
  }

  // Build Top Header Bar
  headerEl.innerHTML = '';

  const brandBadge = document.createElement('div');
  brandBadge.className = 'brand-badge';
  const brandDot = document.createElement('span');
  brandDot.className = 'brand-dot';
  const brandTitle = document.createElement('span');
  brandTitle.textContent = 'SERUM 2 BASS';
  brandTitle.className = 'brand-title';
  const statusPill = document.createElement('span');
  statusPill.className = 'kb-oct-badge';
  statusPill.textContent = 'INIT WASM...';
  brandBadge.appendChild(brandDot);
  brandBadge.appendChild(brandTitle);
  brandBadge.appendChild(statusPill);
  headerEl.appendChild(brandBadge);

  // View Mode Tabs (SPLIT / SYNTH / DYNAMIC EQ)
  const modeTabs = document.createElement('div');
  modeTabs.className = 'mode-tabs';
  const tabDefs = [
    { id: 'split', label: 'SPLIT' },
    { id: 'synth', label: 'SYNTH' },
    { id: 'eq', label: 'DYNAMIC EQ' },
  ];
  const tabButtons = {};
  for (let i = 0; i < tabDefs.length; i++) {
    const def = tabDefs[i];
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'mode-tab';
    btn.dataset.view = def.id;
    btn.textContent = def.label;
    modeTabs.appendChild(btn);
    tabButtons[def.id] = btn;
  }
  headerEl.appendChild(modeTabs);

  // Preset Selector (< [select] >)
  const presetBar = document.createElement('div');
  presetBar.className = 'preset-bar';
  const prevPresetBtn = document.createElement('button');
  prevPresetBtn.type = 'button';
  prevPresetBtn.className = 'hdr-btn';
  prevPresetBtn.textContent = '<';
  prevPresetBtn.title = 'Previous Preset';
  prevPresetBtn.setAttribute('aria-label', 'Previous Preset');

  const presetSel = document.createElement('select');
  presetSel.className = 's2-select';
  presetSel.setAttribute('aria-label', 'Preset Selector');
  // Option values: "f:<index>" factory, "u:<name>" user
  function rebuildPresetOptions() {
    presetSel.innerHTML = '';
    const users = engine.listUserPresets();
    if (users.length) {
      const g = document.createElement('optgroup');
      g.label = 'User';
      users.forEach((u) => {
        const opt = document.createElement('option');
        opt.value = 'u:' + u.name;
        opt.textContent = u.name;
        g.appendChild(opt);
      });
      presetSel.appendChild(g);
    }
    const cats = [];
    PRESET_CATEGORIES.forEach((c) => {
      if (!cats.includes(c)) cats.push(c);
    });
    cats.forEach((cat) => {
      const g = document.createElement('optgroup');
      g.label = cat;
      PRESET_NAMES.forEach((name, i) => {
        if (PRESET_CATEGORIES[i] !== cat) return;
        const opt = document.createElement('option');
        opt.value = 'f:' + i;
        opt.textContent = name;
        g.appendChild(opt);
      });
      presetSel.appendChild(g);
    });
  }

  function presetValues() {
    return Array.from(presetSel.options).map((o) => o.value);
  }

  function loadPresetValue(val) {
    if (val.startsWith('u:')) engine.loadUserPreset(val.slice(2));
    else engine.loadPreset(Number(val.slice(2)) || 0);
  }

  function stepPreset(dir) {
    const vals = presetValues();
    const cur = Math.max(0, vals.indexOf(presetSel.value));
    loadPresetValue(vals[(cur + dir + vals.length) % vals.length]);
  }

  const nextPresetBtn = document.createElement('button');
  nextPresetBtn.type = 'button';
  nextPresetBtn.className = 'hdr-btn';
  nextPresetBtn.textContent = '>';
  nextPresetBtn.title = 'Next Preset';
  nextPresetBtn.setAttribute('aria-label', 'Next Preset');

  presetBar.appendChild(prevPresetBtn);
  presetBar.appendChild(presetSel);
  presetBar.appendChild(nextPresetBtn);

  const savePresetBtn = document.createElement('button');
  savePresetBtn.type = 'button';
  savePresetBtn.className = 'hdr-btn';
  savePresetBtn.textContent = 'SAVE';
  savePresetBtn.title = 'Save current sound as a user preset';
  presetBar.appendChild(savePresetBtn);

  const delPresetBtn = document.createElement('button');
  delPresetBtn.type = 'button';
  delPresetBtn.className = 'hdr-btn';
  delPresetBtn.textContent = 'DEL';
  delPresetBtn.title = 'Delete this user preset';
  presetBar.appendChild(delPresetBtn);

  const initPresetBtn = document.createElement('button');
  initPresetBtn.type = 'button';
  initPresetBtn.className = 'hdr-btn';
  initPresetBtn.textContent = 'INIT';
  initPresetBtn.title = 'Init Preset: reset everything to defaults';
  initPresetBtn.addEventListener('click', () => {
    const text = engine.getInitPatchText();
    if (!text) return;
    engine.pushUndo();
    engine.loadPatchText(text);
    // Serum-style init: one plain wavetable oscillator, no modulation, no effects
    const zero = [120, 140, 160, 170, 1500, 1440, 1445, 1450, 1455, 1460, 1470, 1480,
      PARAM_ID.FX_DIST_EN, PARAM_ID.FX_HYPER_EN, PARAM_ID.FX_OTT_EN, PARAM_ID.FX_DELAY_EN, 101, 102];
    for (let i = 0; i < zero.length; i++) engine.setParam(zero[i], 0, false);
    for (let id = 800; id <= 1055; id++) engine.setParam(id, 0, false);
    engine.setParam(100, 1, false);
    engine.setParam(107, 1, false);
    if (synthUi) synthUi.syncAll();
  });
  presetBar.appendChild(initPresetBtn);
  headerEl.appendChild(presetBar);

  // Header Actions (Start Audio / Play Bass, Panic, Main Gain + Stereo Meter, Export/Import JSON)
  const actionsBar = document.createElement('div');
  actionsBar.className = 'header-actions';

  const audioBtn = document.createElement('button');
  audioBtn.type = 'button';
  audioBtn.className = 'hdr-btn is-audio-btn';
  audioBtn.textContent = '▶ START';

  const panicBtn = document.createElement('button');
  panicBtn.type = 'button';
  panicBtn.className = 'hdr-btn is-panic';
  panicBtn.textContent = 'PANIC';

  const mainWrap = document.createElement('div');
  mainWrap.className = 'kb-pb-wrap';
  const mainLbl = document.createElement('span');
  mainLbl.className = 's2-micro-lbl';
  mainLbl.textContent = 'MAIN';
  const mainSlider = document.createElement('input');
  mainSlider.type = 'range';
  mainSlider.min = '0';
  mainSlider.max = '1';
  mainSlider.step = '0.01';
  mainSlider.value = '0.8';
  mainSlider.className = 'kb-pb-slider';
  mainSlider.style.touchAction = 'none';
  mainSlider.setAttribute('aria-label', 'Main Volume');

  const meterWrap = document.createElement('div');
  meterWrap.className = 'master-meter';
  meterWrap.title = 'Stereo Output Peak';
  const meterFill = document.createElement('div');
  meterFill.className = 'master-meter-fill';
  meterWrap.appendChild(meterFill);

  mainWrap.appendChild(mainLbl);
  mainWrap.appendChild(mainSlider);
  mainWrap.appendChild(meterWrap);

  const exportBtn = document.createElement('button');
  exportBtn.type = 'button';
  exportBtn.className = 'hdr-btn';
  exportBtn.textContent = 'EXPORT JSON';

  const importBtn = document.createElement('button');
  importBtn.type = 'button';
  importBtn.className = 'hdr-btn';
  importBtn.textContent = 'IMPORT JSON';

  const importInput = document.createElement('input');
  importInput.type = 'file';
  importInput.accept = '.json,application/json';
  importInput.style.display = 'none';

  const menuWrap = document.createElement('div');
  menuWrap.className = 'hdr-menu';
  const menuBtn = document.createElement('button');
  menuBtn.type = 'button';
  menuBtn.className = 'hdr-btn hdr-menu-btn';
  menuBtn.textContent = 'MENU';
  menuBtn.setAttribute('aria-haspopup', 'true');
  const menuPanel = document.createElement('div');
  menuPanel.className = 'hdr-menu-panel';
  menuPanel.hidden = true;
  [savePresetBtn, delPresetBtn, initPresetBtn, exportBtn, importBtn, panicBtn].forEach((b) => menuPanel.appendChild(b));
  savePresetBtn.textContent = 'SAVE PRESET';
  delPresetBtn.textContent = 'DELETE PRESET';
  initPresetBtn.textContent = 'INIT PRESET';
  exportBtn.textContent = 'EXPORT PATCH';
  importBtn.textContent = 'IMPORT PATCH';
  menuPanel.setAttribute('role', 'menu');
  menuBtn.setAttribute('aria-expanded', 'false');
  // A full-screen backdrop takes the outside tap, so closing the menu never also presses what is underneath
  const menuBackdrop = document.createElement('div');
  menuBackdrop.className = 'hdr-menu-backdrop';
  menuBackdrop.hidden = true;
  const setMenu = (open) => {
    menuPanel.hidden = !open;
    menuBackdrop.hidden = !open;
    menuBtn.classList.toggle('is-active', open);
    menuBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
  };
  menuBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    setMenu(menuPanel.hidden);
  });
  menuPanel.addEventListener('click', () => setMenu(false));
  menuBackdrop.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu(false);
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !menuPanel.hidden) setMenu(false);
  });
  menuWrap.appendChild(menuBtn);
  menuWrap.appendChild(menuBackdrop);
  menuWrap.appendChild(menuPanel);

  actionsBar.appendChild(menuWrap);
  actionsBar.appendChild(audioBtn);
  actionsBar.appendChild(mainWrap);
  actionsBar.appendChild(importInput);
  headerEl.appendChild(actionsBar);

  // Instantiate Engine and wire UI
  const engine = new BassSynthAudioEngine();
  let synthUi = null;
  let eqUi = null;
  let keyboardUi = null;
  let currentView = 'synth';
  let rafId = 0;

  const navHost = document.createElement('div');
  navHost.className = 'app-nav';
  workspaceEl.parentNode.insertBefore(navHost, workspaceEl);

  // The open page lives in the URL hash: reload keeps it, and the browser Back button steps through pages.
  const NAV_TABS = ['osc', 'mix', 'fx', 'matrix', 'global', 'mod', 'seq', 'eq', 'rec'];
  function readNavHash() {
    const h = String(window.location.hash || '').replace(/^#/, '').toLowerCase();
    return NAV_TABS.includes(h) ? h : '';
  }
  function writeNavHash(tab, push) {
    if (readNavHash() === tab) return;
    try {
      if (push) window.history.pushState({ tab }, '', '#' + tab);
      else window.history.replaceState({ tab }, '', '#' + tab);
    } catch (_) {
      // Sandboxed frames may refuse history changes; navigation still works without them.
    }
  }

  function setView(mode) {
    const next = mode === 'split' || mode === 'synth' || mode === 'eq' ? mode : 'synth';
    currentView = next;
    Object.keys(tabButtons).forEach((k) => {
      tabButtons[k].classList.toggle('is-active', k === next);
      tabButtons[k].setAttribute('aria-pressed', k === next ? 'true' : 'false');
    });

    if (next === 'split') {
      workspaceEl.classList.add('is-split');
      synthPane.classList.remove('is-hidden');
      eqPane.classList.remove('is-hidden');
    } else if (next === 'synth') {
      workspaceEl.classList.remove('is-split');
      synthPane.classList.remove('is-hidden');
      eqPane.classList.add('is-hidden');
    } else {
      workspaceEl.classList.remove('is-split');
      synthPane.classList.add('is-hidden');
      eqPane.classList.remove('is-hidden');
    }

    if (synthUi && synthUi.onViewChange) synthUi.onViewChange(next);
    if (eqUi && (next === 'split' || next === 'eq')) {
      eqUi.resize();
      requestAnimationFrame(() => {
        if (eqUi) eqUi.resize();
      });
    }
  }

  Object.keys(tabButtons).forEach((k) => {
    tabButtons[k].addEventListener('click', () => setView(k));
  });

  function syncHeaderStatus(status) {
    const st = status || engine.getStatus();
    if (!st.ready) {
      statusPill.textContent = 'INIT WASM...';
      statusPill.classList.remove('is-active');
    } else if (st.running) {
      statusPill.textContent = st.isJsFallback
        ? 'AUDIO ON (CSP FALLBACK)'
        : st.mode === 'worklet'
          ? 'RUST WASM | AUDIO ON'
          : 'RUST WASM | SCRIPT ON';
      statusPill.title = st.wasmError ? `Host CSP blocked WebAssembly: ${st.wasmError}` : 'Pure Rust WebAssembly DSP running';
      statusPill.classList.add('is-active');
      brandDot.style.background = '#2ba6e1';
      brandDot.style.boxShadow = '0 0 8px #2ba6e1';
    } else {
      statusPill.textContent = st.isJsFallback ? 'READY (CSP FALLBACK)' : 'RUST WASM READY';
      statusPill.title = st.wasmError ? `Host CSP blocked WebAssembly: ${st.wasmError}` : 'Pure Rust WebAssembly DSP ready';
      statusPill.classList.remove('is-active');
      brandDot.style.background = '#75c240';
      brandDot.style.boxShadow = '0 0 8px #75c240';
    }

    const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    audioBtn.classList.toggle('is-running', st.running);
    if (!st.running) {
      audioBtn.textContent = '▶ START';
    } else {
      audioBtn.textContent = playing ? '■ STOP' : '▶ PLAY';
    }
  }

  function syncHeaderControls() {
    const st = engine.getStatus();
    rebuildPresetOptions();
    const userName = engine.getUserPresetName();
    presetSel.value = userName ? 'u:' + userName : 'f:' + (st.presetIndex || 0);
    delPresetBtn.disabled = !userName;
    mainSlider.value = String(engine.getParam(PARAM_ID.MASTER_GAIN));
    syncHeaderStatus(st);
  }

  // Header Event Wiring
  prevPresetBtn.addEventListener('click', () => {
    if (engine.getStatus().ready) stepPreset(-1);
  });

  nextPresetBtn.addEventListener('click', () => {
    if (engine.getStatus().ready) stepPreset(1);
  });

  presetSel.addEventListener('change', () => {
    if (engine.getStatus().ready) loadPresetValue(presetSel.value);
  });

  savePresetBtn.addEventListener('click', () => {
    if (!engine.getStatus().ready) return;
    const current = engine.getUserPresetName() || '';
    const name = window.prompt('Preset name', current || 'My Bass');
    if (name === null) return;
    const clean = name.trim();
    if (!clean) return;
    const exists = engine.listUserPresets().some((p) => p.name === clean);
    if (exists && clean !== current && !window.confirm(`Overwrite "${clean}"?`)) return;
    if (!engine.saveUserPreset(clean)) {
      statusPill.textContent = 'COULD NOT SAVE PRESET';
    }
    syncHeaderControls();
  });

  delPresetBtn.addEventListener('click', () => {
    const name = engine.getUserPresetName();
    if (!name || !window.confirm(`Delete user preset "${name}"?`)) return;
    engine.deleteUserPreset(name);
    syncHeaderControls();
  });

  audioBtn.addEventListener('click', async () => {
    if (!engine.getStatus().ready) return;
    const wasRunning = engine.getStatus().running;
    try {
      await engine.ensureRunning();
    } catch (err) {
      const msg = err && err.message ? err.message : String(err);
      statusPill.textContent = `AUDIO ERROR: ${msg.slice(0, 64)}`;
      statusPill.title = msg;
      console.error('[BassSynth Start Audio]', err);
      return;
    }
    if (!wasRunning) {
      if (engine.getParam(PARAM_ID.PATTERN_PLAY) < 0.5) {
        engine.setParam(PARAM_ID.PATTERN_PLAY, 1, false);
      }
    } else {
      const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
      engine.setParam(PARAM_ID.PATTERN_PLAY, playing ? 0 : 1, true);
    }
    syncHeaderStatus();
  });

  panicBtn.addEventListener('click', () => {
    engine.allNotesOff();
    if (keyboardUi) keyboardUi.syncAll();
  });

  mainSlider.addEventListener('input', () => {
    engine.setParam(PARAM_ID.MASTER_GAIN, Number(mainSlider.value), false);
  });

  exportBtn.addEventListener('click', () => {
    const jsonText = engine.exportJson();
    const blob = new Blob([jsonText], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    const label = engine.getUserPresetName() || PRESET_NAMES[engine.getStatus().presetIndex || 0] || 'patch';
    a.download = `${label.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.bass-synth.json`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });

  importBtn.addEventListener('click', () => {
    importInput.value = '';
    importInput.click();
  });

  importInput.addEventListener('change', async () => {
    const file = importInput.files && importInput.files[0];
    if (!file) return;
    try {
      const text = await file.text();
      engine.importJson(text);
    } catch (err) {
      statusPill.textContent = 'INVALID PATCH JSON';
      if (typeof console !== 'undefined' && console.error) {
        console.error('[Import JSON]', err);
      }
    }
  });

  // Transparent first-gesture AudioContext unlock
  // Only events that grant user activation can resume an AudioContext (not pointerdown/touchstart on touch).
  const unlockEvents = ['pointerup', 'touchend', 'click', 'keydown'];
  function handleGestureUnlock() {
    const st = engine.getStatus();
    if (!st.ready || st.running) return;
    engine
      .ensureRunning()
      .then(() => {
        syncHeaderStatus();
        if (engine.getStatus().running) {
          unlockEvents.forEach((ev) => document.removeEventListener(ev, handleGestureUnlock, true));
        }
      })
      .catch((err) => {
        console.warn('[BassSynth gesture unlock]', err);
      });
  }
  unlockEvents.forEach((ev) => document.addEventListener(ev, handleGestureUnlock, true));

  // Initialize WASM & mount all UIs
  const wasmSource =
    (typeof window !== 'undefined' && window.__BASS_SYNTH_WASM_B64__) ||
    '../target/wasm32-unknown-unknown/release/bass_synth_wasm.wasm';

  engine
    .init(wasmSource)
    .then(() => {
      synthUi = mountSynthUi(synthPane, engine);
      eqUi = mountDynamicEqUi(eqPane, engine);
      keyboardUi = mountKeyboardBar(keyboardDock, engine);

      setView(currentView);
      syncHeaderControls();

      engine.on('preset', () => {
        syncHeaderControls();
      });
      engine.on('refresh', () => {
        syncHeaderControls();
      });
      engine.on('status', (st) => {
        syncHeaderStatus(st);
      });
      engine.on('param', (id) => {
        if (id === PARAM_ID.MASTER_GAIN || id === PARAM_ID.PATTERN_PLAY) {
          syncHeaderControls();
        }
      });

      window.addEventListener('resize', () => {
        if (eqUi) eqUi.resize();
      });

      window.__BASS_SYNTH_APP__ = {
        engine,
        synthUi,
        eqUi,
        keyboardUi,
        setView,
        getView: () => currentView,
        onNavPage: (tab, changed, fromHistory) => {
          // The tab bar is sticky, so its own rect cannot tell where it rests: measure from the header above it.
          const top = headerEl.getBoundingClientRect().bottom + window.scrollY;
          if (changed && window.scrollY > top) window.scrollTo(0, Math.max(0, Math.ceil(top)));
          if (changed && !fromHistory) writeNavHash(tab, true);
        },
      };
      navHost.appendChild(synthUi.navEl);
      const startTab = readNavHash();
      if (startTab) {
        synthUi.setSubTab(startTab, true);
      } else {
        writeNavHash('osc', false);
      }
      window.addEventListener('popstate', () => {
        synthUi.setSubTab(readNavHash() || 'osc', true);
      });
      const syncNavH = () => document.documentElement.style.setProperty('--nav-h', navHost.offsetHeight + 'px');
      syncNavH();
      window.addEventListener('resize', syncNavH);
      synthUi.onViewChange(currentView);

      const renderLoop = () => {
        const telemetry = engine.getTelemetry();
        if (synthUi) synthUi.renderFrame(telemetry);
        if (eqUi) eqUi.renderFrame(telemetry);
        if (keyboardUi) keyboardUi.renderFrame(telemetry);
        if (telemetry && telemetry.length >= 804) {
          const peak = Math.max(Math.abs(telemetry[802] || 0), Math.abs(telemetry[803] || 0));
          const pct = Math.max(0, Math.min(100, peak * 100));
          meterFill.style.width = `${pct.toFixed(1)}%`;
        }
        rafId = requestAnimationFrame(renderLoop);
      };
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(renderLoop);
    })
    .catch((err) => {
      const msg = err && err.message ? err.message : String(err);
      statusPill.textContent = `INIT ERROR: ${msg.slice(0, 64)}`;
      statusPill.title = msg;
      if (typeof console !== 'undefined' && console.error) {
        console.error('[BassSynth Init Error]', err);
      }
    });
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bootstrapBassSynthApp, { once: true });
  } else {
    bootstrapBassSynthApp();
  }
}

// Application bootstrap: mounts the panels, unlocks audio on the first gesture and runs the frame loop.

import { PARAM_ID, PRESET_NAMES, PRESET_CATEGORIES, TELE } from './params.js';
import { BassSynthAudioEngine } from './audio-engine.js';
import { mountSynthUi } from './ui-synth.js';
import { mountDynamicEqUi } from './ui-eq.js';
import { mountKeyboardBar } from './ui-keyboard.js';
import { mountRefPresetImport } from './ref-preset-import.js';
import { ASSET_TARGET, importAndReport, mountAssetImport, pickFiles, setAssetHandler } from './asset-import.js';
import { askPersistence, exportPatchFile, importPatchFile, onStoreNotice, openDeviceStore } from './device-store.js';
import { makeCollapsible, cardStore, openSheet, setGroupExclusive, decoratePhoneCards, mountCardsWhenPhone, refreshCardSummaries, scheduleCardSummaries } from './ui-shell.js';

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
  brandTitle.textContent = 'BASS SYNTH';
  brandTitle.className = 'brand-title';
  brandTitle.dataset.short = 'BASS';
  const statusPill = document.createElement('span');
  statusPill.className = 'kb-oct-badge';
  statusPill.textContent = 'INIT WASM...';
  brandBadge.appendChild(brandDot);
  brandBadge.appendChild(brandTitle);
  brandBadge.appendChild(statusPill);
  const buildStamp = document.createElement('span');
  buildStamp.className = 'build-stamp';
  const shared = typeof SharedArrayBuffer === 'function' && window.crossOriginIsolated;
  buildStamp.textContent = `BUILD ${window.__BUILD_ID__ || 'DEV'} · ${shared ? 'SHARED MEM' : 'NO SHARED MEM'} · ${navigator.hardwareConcurrency || 1} CORES`;
  brandBadge.appendChild(buildStamp);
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
        opt.textContent = opt.dataset.name = u.name;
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
        opt.textContent = opt.dataset.name = name;
        g.appendChild(opt);
      });
      presetSel.appendChild(g);
    });
  }

  function presetValues() {
    return Array.from(presetSel.options).map((o) => o.value).filter((v) => !v.startsWith('x:'));
  }

  function loadPresetValue(val) {
    if (!val.startsWith('u:')) {
      engine.loadPreset(Number(val.slice(2)) || 0);
      return;
    }
    engine.loadUserPreset(val.slice(2)).catch((err) => {
      syncHeaderControls();
      const msg = err && err.message ? err.message : String(err);
      statusPill.textContent = msg.toUpperCase().slice(0, 64);
      statusPill.title = 'This preset was saved by an older version and can no longer be loaded';
    });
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
    engine.loadInitPatch();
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

  // Any user content: the engine sorts out what each file is and where it goes
  const assetFilesBtn = document.createElement('button');
  assetFilesBtn.type = 'button';
  assetFilesBtn.className = 'hdr-btn';
  assetFilesBtn.textContent = 'IMPORT FILES…';
  assetFilesBtn.title = 'Import wavetables, samples, noises, LFO shapes, tunings, MIDI, presets or zips (or drop them on the page)';
  const assetFolderBtn = document.createElement('button');
  assetFolderBtn.type = 'button';
  assetFolderBtn.className = 'hdr-btn';
  assetFolderBtn.textContent = 'IMPORT FOLDER…';
  assetFolderBtn.title = 'Import a folder: tables, noises, samples, LFO shapes and presets are sorted by kind';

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
  [savePresetBtn, delPresetBtn, initPresetBtn, assetFilesBtn, assetFolderBtn, exportBtn, importBtn, panicBtn].forEach((b) =>
    menuPanel.appendChild(b)
  );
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

  // Always-visible transport, tempo and preset switch
  const mkHdrBtn = (cls, text, label) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = cls;
    b.textContent = text;
    b.setAttribute('aria-label', label);
    return b;
  };
  const quickBar = document.createElement('div');
  quickBar.className = 'hdr-quick';
  const hdrPlay = mkHdrBtn('hdr-btn hdr-quick-play', '\u25B6', 'Play');
  const hdrBpm = mkHdrBtn('hdr-btn hdr-quick-bpm', '', 'Tempo');
  const deskBpm = mkHdrBtn('hdr-btn hdr-bpm-desk', '', 'Tempo');
  const presetSwitch = document.createElement('div');
  presetSwitch.className = 'hdr-pset';
  const hdrPrev = mkHdrBtn('hdr-btn hdr-pset-step', '\u25C0', 'Previous Preset');
  const hdrName = mkHdrBtn('hdr-btn hdr-pset-name', '', 'Choose preset');
  hdrName.setAttribute('aria-haspopup', 'dialog');
  const hdrNext = mkHdrBtn('hdr-btn hdr-pset-step', '\u25B6', 'Next Preset');
  presetSwitch.append(hdrPrev, hdrName, hdrNext);
  const hdrUndo = mkHdrBtn('hdr-btn hdr-hist hdr-undo', '\u21B6', 'Undo the last synth edit');
  const hdrRedo = mkHdrBtn('hdr-btn hdr-hist hdr-redo', '\u21B7', 'Redo the synth edit');
  // The same history buttons in the desktop header, next to the preset switch
  const deskHist = document.createElement('div');
  deskHist.className = 'hdr-hist-desk';
  const deskUndo = mkHdrBtn('hdr-btn hdr-hist hdr-undo', '\u21B6', 'Undo the last synth edit');
  const deskRedo = mkHdrBtn('hdr-btn hdr-hist hdr-redo', '\u21B7', 'Redo the synth edit');
  deskHist.append(deskUndo, deskRedo);
  presetBar.appendChild(deskHist);
  const syncHist = () => {
    const u = engine.undoDepth ? engine.undoDepth() : 0;
    const r = engine.redoDepth ? engine.redoDepth() : 0;
    const undoTitle = u ? 'Undo: ' + u + (u === 1 ? ' synth step' : ' synth steps') : 'Nothing to undo';
    const redoTitle = r ? 'Redo: ' + r + (r === 1 ? ' synth step' : ' synth steps') : 'Nothing to redo';
    [hdrUndo, deskUndo].forEach((b) => {
      b.disabled = u === 0;
      b.title = undoTitle;
    });
    [hdrRedo, deskRedo].forEach((b) => {
      b.disabled = r === 0;
      b.title = redoTitle;
    });
  };
  const holdTip = (b) => {
    let t = 0;
    const tip = document.createElement('span');
    tip.className = 'hdr-hist-tip';
    tip.hidden = true;
    b.appendChild(tip);
    const end = () => {
      clearTimeout(t);
      setTimeout(() => (tip.hidden = true), 900);
    };
    b.addEventListener('pointerdown', () => {
      clearTimeout(t);
      t = setTimeout(() => {
        tip.textContent = b.title;
        tip.hidden = false;
      }, 450);
    });
    b.addEventListener('pointerup', end);
    b.addEventListener('pointercancel', end);
    b.addEventListener('pointerleave', end);
    b.addEventListener('contextmenu', (e) => e.preventDefault());
  };
  [hdrUndo, deskUndo].forEach((b) => b.addEventListener('click', () => engine.undo()));
  [hdrRedo, deskRedo].forEach((b) => b.addEventListener('click', () => engine.redo()));
  // Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z and Ctrl+Y: the engine says which key is which; text fields keep their own undo
  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.repeat) return;
    const t = e.target;
    const inText = !!t && (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName));
    const mods = (e.ctrlKey ? 1 : 0) | (e.metaKey ? 2 : 0) | (e.shiftKey ? 4 : 0) | (e.altKey ? 8 : 0) | (inText ? 16 : 0);
    const act = engine.historyKey ? engine.historyKey(e.key, mods) : 0;
    if (!act) return;
    e.preventDefault();
    if (act === 1) engine.undo();
    else engine.redo();
  });
  holdTip(hdrUndo);
  holdTip(hdrRedo);
  presetSwitch.append(hdrUndo, hdrRedo);
  quickBar.append(hdrPlay, hdrBpm, presetSwitch);
  headerEl.insertBefore(quickBar, modeTabs);
  actionsBar.insertBefore(deskBpm, audioBtn);

  function openPresetList() {
    const list = document.createElement('div');
    list.className = 'hdr-plist';
    let sheet = null;
    const addItem = (opt) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'hdr-plist-item' + (opt.value === presetSel.value ? ' is-current' : '');
      b.textContent = opt.textContent;
      b.addEventListener('click', () => {
        presetSel.value = opt.value;
        presetSel.dispatchEvent(new Event('change'));
        sheet.close();
      });
      list.appendChild(b);
    };
    Array.from(presetSel.children).forEach((n) => {
      if (n.tagName === 'OPTGROUP') {
        const h = document.createElement('div');
        h.className = 'hdr-plist-head';
        h.textContent = n.label;
        list.appendChild(h);
        Array.from(n.children).forEach(addItem);
      } else addItem(n);
    });
    sheet = openSheet({ title: 'PRESETS', content: list });
    const cur = list.querySelector('.is-current');
    if (cur) cur.scrollIntoView({ block: 'center' });
  }

  // Instantiate Engine and wire UI
  const engine = new BassSynthAudioEngine();
  engine.on('history', () => {
    syncHist();
    syncPresetLabel();
  });
  engine.on('refresh', syncHist);
  engine.on('preset', syncHist);
  syncHist();
  let synthUi = null;
  let eqUi = null;
  let keyboardUi = null;
  let currentView = 'synth';
  let rafId = 0;

  const navHost = document.createElement('div');
  navHost.className = 'app-nav';
  workspaceEl.parentNode.insertBefore(navHost, workspaceEl);

  // Phone: the header actions and presets live in a bottom sheet behind a single button.
  const makeMoreBtn = (cls) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'nav-more ' + cls;
    b.textContent = '\u22EF';
    b.setAttribute('aria-label', 'Menu');
    b.setAttribute('aria-haspopup', 'dialog');
    return b;
  };
  const ZOOM_STEPS = [80, 90, 100, 110, 125, 150];
  const ZOOM_KEY = 'bass-synth-ui-zoom-v1';
  let zoomPct = 100;
  try {
    const saved = parseInt(window.localStorage.getItem(ZOOM_KEY), 10);
    if (ZOOM_STEPS.includes(saved)) zoomPct = saved;
  } catch (_) {}
  const zoomReadouts = [];
  const zoomBtns = [];
  function applyZoom(pct, persist) {
    zoomPct = pct;
    document.documentElement.style.setProperty('--ui-zoom', String(pct / 100));
    zoomReadouts.forEach((r) => (r.textContent = pct + '%'));
    const i = ZOOM_STEPS.indexOf(pct);
    zoomBtns.forEach((b) => (b.disabled = b.dataset.dir === '-' ? i <= 0 : i >= ZOOM_STEPS.length - 1));
    if (persist) {
      try {
        window.localStorage.setItem(ZOOM_KEY, String(pct));
      } catch (_) {}
      window.dispatchEvent(new Event('resize'));
    }
  }
  function makeZoomGroup(cls) {
    const g = document.createElement('div');
    g.className = 'ui-zoom ' + cls;
    const mk = (dir, text, label) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'hdr-btn ui-zoom-btn';
      b.dataset.dir = dir;
      b.textContent = text;
      b.setAttribute('aria-label', label);
      b.addEventListener('click', () => {
        const i = ZOOM_STEPS.indexOf(zoomPct);
        const n = ZOOM_STEPS[Math.max(0, Math.min(ZOOM_STEPS.length - 1, i + (dir === '+' ? 1 : -1)))];
        applyZoom(n, true);
      });
      zoomBtns.push(b);
      return b;
    };
    const val = document.createElement('button');
    val.type = 'button';
    val.className = 'hdr-btn ui-zoom-val';
    val.setAttribute('aria-label', 'Reset zoom to 100%');
    val.addEventListener('click', () => applyZoom(100, true));
    zoomReadouts.push(val);
    g.append(mk('-', '\u2212', 'Zoom out'), val, mk('+', '+', 'Zoom in'));
    return g;
  }
  const headerZoom = makeZoomGroup('is-in-header');
  actionsBar.insertBefore(makeZoomGroup('is-in-actions'), actionsBar.firstChild);
  applyZoom(zoomPct, false);
  const headerMoreBtn = makeMoreBtn('is-in-header');
  headerEl.appendChild(headerZoom);
  const navMoreBtn = makeMoreBtn('is-in-nav');
  headerEl.appendChild(headerMoreBtn);
  function openHeaderSheet() {
    const holder = document.createElement('div');
    holder.className = 'hdr-sheet-content';
    holder.appendChild(presetBar);
    holder.appendChild(actionsBar);
    openSheet({
      title: 'Menu',
      content: holder,
      onClose: () => {
        setMenu(false);
        headerEl.insertBefore(presetBar, headerZoom);
        headerEl.insertBefore(actionsBar, headerZoom);
      },
    });
  }
  headerMoreBtn.addEventListener('click', openHeaderSheet);
  navMoreBtn.addEventListener('click', openHeaderSheet);

  const NAV_GROUPS = [
    { id: 'sound', label: 'SOUND', tabs: ['osc', 'mix'] },
    { id: 'mod', label: 'MOD', tabs: ['mod', 'matrix'] },
    { id: 'fx', label: 'FX', tabs: ['fx', 'eq'] },
    { id: 'play', label: 'PLAY', tabs: ['seq', 'rec'] },
    { id: 'global', label: 'GLOBAL', tabs: ['global'] },
  ];
  const groupOfTab = (tab) => NAV_GROUPS.find((g) => g.tabs.includes(tab)) || NAV_GROUPS[0];
  const lastTabInGroup = {};
  NAV_GROUPS.forEach((g) => (lastTabInGroup[g.id] = g.tabs[0]));
  const groupBar = document.createElement('nav');
  groupBar.className = 'nav-groups';
  groupBar.setAttribute('aria-label', 'Sections');
  const groupBtns = {};
  NAV_GROUPS.forEach((g) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'nav-group-btn';
    b.dataset.group = g.id;
    b.textContent = g.label;
    b.addEventListener('click', () => {
      if (!synthUi) return;
      const cur = lastTabInGroup[g.id];
      const active = b.classList.contains('is-active');
      synthUi.setSubTab(active && g.tabs.length > 1 ? g.tabs[(g.tabs.indexOf(cur) + 1) % g.tabs.length] : cur);
    });
    groupBar.appendChild(b);
    groupBtns[g.id] = b;
  });
  function syncNavGroups(tab) {
    const g = groupOfTab(tab);
    lastTabInGroup[g.id] = tab;
    navHost.dataset.group = g.id;
    navHost.dataset.multi = g.tabs.length > 1 ? 'true' : 'false';
    NAV_GROUPS.forEach((o) => {
      const on = o.id === g.id;
      groupBtns[o.id].classList.toggle('is-active', on);
      groupBtns[o.id].setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    if (synthUi) {
      synthUi.navEl.querySelectorAll('[data-tab]').forEach((b) => {
        b.dataset.group = groupOfTab(b.dataset.tab).id;
        b.classList.toggle('is-off-group', !g.tabs.includes(b.dataset.tab));
      });
    }
  }

  // The open page lives in the URL hash: reload keeps it, and the browser Back button steps through pages.
  const NAV_TABS = ['osc', 'mix', 'fx', 'matrix', 'global', 'mod', 'seq', 'arp', 'clip', 'eq', 'rec'];
  const navPage = (tab) => (tab === 'arp' || tab === 'clip' ? 'seq' : tab);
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

  // A storage notice holds the badge for a while; its whole text is the badge's tooltip.
  let noticeUntil = 0;
  onStoreNotice((n) => {
    noticeUntil = Date.now() + 12000;
    statusPill.textContent = n.text.slice(0, 64);
    statusPill.title = n.detail || n.text;
    setTimeout(() => syncHeaderStatus(), 12100);
  });

  function syncHeaderStatus(status) {
    const st = status || engine.getStatus();
    if (st.ready && Date.now() < noticeUntil) {
      statusPill.classList.toggle('is-active', !!st.running);
    } else if (!st.ready) {
      statusPill.textContent = 'INIT WASM...';
      statusPill.classList.remove('is-active');
    } else if (st.running) {
      statusPill.textContent = 'RUST WASM | AUDIO ON';
      statusPill.title = 'Pure Rust WebAssembly DSP running';
      statusPill.classList.add('is-active');
      brandDot.style.background = '#2ba6e1';
      brandDot.style.boxShadow = '0 0 8px #2ba6e1';
    } else {
      statusPill.textContent = 'RUST WASM READY';
      statusPill.title = 'Pure Rust WebAssembly DSP ready';
      statusPill.classList.remove('is-active');
      brandDot.style.background = '#75c240';
      brandDot.style.boxShadow = '0 0 8px #75c240';
    }

    const playing = engine.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    audioBtn.classList.toggle('is-running', st.running);
    const playingNow = st.running && playing;
    hdrPlay.textContent = playingNow ? '\u25A0' : '\u25B6';
    hdrPlay.setAttribute('aria-label', playingNow ? 'Stop' : 'Play');
    hdrPlay.classList.toggle('is-active', playingNow);
    const bv = engine.getParam(PARAM_ID.BPM);
    hdrBpm.textContent = deskBpm.textContent = String(Number.isInteger(bv) ? bv : Math.round(bv * 10) / 10);
    if (!st.running) {
      audioBtn.textContent = '▶ START';
    } else {
      audioBtn.textContent = playing ? '■ STOP' : '▶ PLAY';
    }
  }

  // The loaded preset's name, marked by the engine once the sound was edited
  function syncPresetLabel() {
    const selOpt = presetSel.options[presetSel.selectedIndex];
    if (!selOpt) {
      hdrName.textContent = hdrName.title = '';
      return;
    }
    const label = engine.presetLabel(selOpt.dataset.name);
    selOpt.textContent = label;
    hdrName.textContent = hdrName.title = label;
  }

  function syncHeaderControls() {
    const st = engine.getStatus();
    rebuildPresetOptions();
    const userName = engine.getUserPresetName();
    presetSel.value = userName ? 'u:' + userName : 'f:' + (st.presetIndex || 0);
    delPresetBtn.disabled = !userName;
    syncPresetLabel();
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

  hdrPlay.addEventListener('click', () => audioBtn.click());
  hdrPrev.addEventListener('click', () => prevPresetBtn.click());
  hdrNext.addEventListener('click', () => nextPresetBtn.click());
  hdrName.addEventListener('click', () => {
    if (engine.getStatus().ready) openPresetList();
  });
  [hdrBpm, deskBpm].forEach((b) =>
    b.addEventListener('click', () => {
      if (keyboardUi) keyboardUi.openTempo();
    })
  );

  mountRefPresetImport({
    engine,
    presetSel,
    refresh: () => {
      syncHeaderControls();
      if (synthUi) synthUi.syncAll();
    },
  });

  presetSel.addEventListener('change', () => {
    if (engine.getStatus().ready) loadPresetValue(presetSel.value);
  });

  savePresetBtn.addEventListener('click', async () => {
    if (!engine.getStatus().ready) return;
    const current = engine.getUserPresetName() || '';
    const name = window.prompt('Preset name', current || 'My Bass');
    if (name === null) return;
    const clean = name.trim();
    if (!clean) return;
    const exists = engine.listUserPresets().some((p) => p.name === clean);
    if (exists && clean !== current && !window.confirm(`Overwrite "${clean}"?`)) return;
    askPersistence();
    if (!(await engine.saveUserPreset(clean))) {
      statusPill.textContent = 'COULD NOT SAVE PRESET';
    }
    syncHeaderControls();
  });

  delPresetBtn.addEventListener('click', async () => {
    const name = engine.getUserPresetName();
    if (!name || !window.confirm(`Delete user preset "${name}"?`)) return;
    if (!(await engine.deleteUserPreset(name))) statusPill.textContent = 'COULD NOT DELETE PRESET';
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
    const action = engine.startAction(wasRunning);
    if (action === 1) engine.setParam(PARAM_ID.PATTERN_PLAY, 1, true);
    else if (action === 2) engine.setParam(PARAM_ID.PATTERN_PLAY, 0, true);
    syncHeaderStatus();
  });

  panicBtn.addEventListener('click', () => {
    engine.allNotesOff();
    if (keyboardUi) keyboardUi.syncAll();
  });

  mainSlider.addEventListener('input', () => {
    engine.setParam(PARAM_ID.MASTER_GAIN, Number(mainSlider.value), false);
  });

  exportBtn.addEventListener('click', async () => {
    const jsonText = await exportPatchFile(engine);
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
      await importPatchFile(engine, text);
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
        const msg = err && err.message ? err.message : String(err);
        statusPill.textContent = `AUDIO ERROR: ${msg.slice(0, 64)}`;
        statusPill.title = msg;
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
    .then(() => openDeviceStore(engine))
    .then(() => {
      synthUi = mountSynthUi(synthPane, engine);
      eqUi = mountDynamicEqUi(eqPane, engine, synthUi.modHooks);
      keyboardUi = mountKeyboardBar(keyboardDock, engine);
      mountAssetImport({ engine });
      setAssetHandler('refresh', () => {
        syncHeaderControls();
        if (synthUi) synthUi.syncAll();
      });
      const importAssets = (folder) =>
        pickFiles({ multiple: true, folder }).then((files) => {
          if (files.length) importAndReport(engine, files, { target: ASSET_TARGET.PAGE });
        });
      assetFilesBtn.addEventListener('click', () => importAssets(false));
      assetFolderBtn.addEventListener('click', () => importAssets(true));

      setView(currentView);
      syncHeaderControls();
      mountCardsWhenPhone(() => decoratePhoneCards(synthPane));

      engine.on('preset', () => {
        syncHeaderControls();
        refreshCardSummaries();
      });
      engine.on('refresh', () => {
        syncHeaderControls();
        refreshCardSummaries();
      });
      engine.on('status', (st) => {
        syncHeaderStatus(st);
      });
      engine.on('param', (id) => {
        scheduleCardSummaries();
        if (id === PARAM_ID.BPM) syncHeaderStatus();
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
        shell: { makeCollapsible, cardStore, openSheet, setGroupExclusive },
        setView,
        getView: () => currentView,
        onNavPage: (tab, changed, fromHistory, hashTab) => {
          // The tab bar is sticky, so its own rect cannot tell where it rests: measure from the header above it.
          const top = headerEl.getBoundingClientRect().bottom + window.scrollY;
          if (changed && window.scrollY > top) window.scrollTo(0, Math.max(0, Math.ceil(top)));
          if (changed && !fromHistory) writeNavHash(hashTab || tab, true);
          syncNavGroups(tab);
        },
      };
      navHost.appendChild(synthUi.navEl);
      navHost.appendChild(navMoreBtn);
      navHost.appendChild(groupBar);
      const startTab = readNavHash();
      if (startTab) {
        synthUi.setSubTab(startTab, true);
      } else {
        writeNavHash('osc', false);
      }
      window.addEventListener('popstate', () => {
        synthUi.setSubTab(readNavHash() || 'osc', true);
      });
      syncNavGroups(navPage(readNavHash() || 'osc'));
      const phoneLandscape = window.matchMedia('(max-width: 1099.98px) and (max-height: 520px) and (orientation: landscape)');
      const phonePortrait = window.matchMedia('(max-width: 599.98px) and (not ((max-height: 520px) and (orientation: landscape)))');
      const syncNavH = () => {
        let h = navHost.offsetHeight;
        if (phonePortrait.matches) h = groupBar.offsetHeight;
        else if (phoneLandscape.matches) h = 0;
        document.documentElement.style.setProperty('--nav-h', h + 'px');
      };
      const placeQuick = () => {
        if (phoneLandscape.matches) navHost.insertBefore(quickBar, navHost.firstChild);
        else headerEl.insertBefore(quickBar, modeTabs);
        syncNavH();
      };
      phoneLandscape.addEventListener('change', placeQuick);
      placeQuick();
      window.addEventListener('resize', syncNavH);
      if (typeof ResizeObserver === 'function') new ResizeObserver(syncNavH).observe(groupBar);
      synthUi.onViewChange(currentView);

      const renderLoop = () => {
        rafId = requestAnimationFrame(renderLoop);
        if (document.hidden) return;
        const telemetry = engine.getTelemetry();
        if (synthUi && currentView !== 'eq') synthUi.renderFrame(telemetry);
        if (eqUi && currentView !== 'synth') eqUi.renderFrame(telemetry);
        if (keyboardUi) keyboardUi.renderFrame(telemetry);
        if (telemetry && telemetry.length > TELE.meterOutR) {
          const peak = Math.max(Math.abs(telemetry[TELE.meterOutL] || 0), Math.abs(telemetry[TELE.meterOutR] || 0));
          const pct = Math.max(0, Math.min(100, peak * 100));
          meterFill.style.width = `${pct.toFixed(1)}%`;
        }
      };
      if (rafId) cancelAnimationFrame(rafId);
      rafId = requestAnimationFrame(renderLoop);
    })
    .catch((err) => {
      const msg = err && err.message ? err.message : String(err);
      const wasmErr = engine.getStatus().wasmError;
      const text = wasmErr ? `WebAssembly required: the audio engine failed to load (${wasmErr}).` : `Failed to start: ${msg}`;
      statusPill.textContent = wasmErr ? 'WEBASSEMBLY REQUIRED' : `INIT ERROR: ${msg.slice(0, 64)}`;
      statusPill.title = text;
      brandDot.style.background = '#d0564b';
      brandDot.style.boxShadow = '0 0 8px #d0564b';
      const box = document.createElement('div');
      box.id = 'engine-load-error';
      box.setAttribute('role', 'alert');
      box.style.cssText = 'margin:24px auto;max-width:560px;padding:16px 20px;border:1px solid #d0564b;border-radius:8px;color:#ff8a80;background:#1a1012;font:14px/1.5 system-ui,sans-serif;';
      box.textContent = text;
      workspaceEl.insertBefore(box, workspaceEl.firstChild);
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

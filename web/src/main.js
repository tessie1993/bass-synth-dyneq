// Application bootstrap: mounts the panels, unlocks audio on the first gesture and runs the frame loop.

import { UI_THEME } from './ui-theme.js';
import { PARAM_ID, TELE, NAV, NAV_PAGES, NAV_PAGE_SCREENS, NAV_SCREENS, NAV_GROUPS, NAV_GROUP_LABELS, VIEW_MODES, VIEW_MODE_LABELS, VIEW_MODE_SHORT, navGroupOf, navPress, meterCellCount, meterCells, bpmText } from './web-audio.js';
import { WebAudioHost, VIEW_WATCH } from './web-audio.js';
import { mountSynthUi } from './ui-synth.js';
import { mountDynamicEqUi } from './ui-eq.js';
import { mountKeyboardBar } from './ui-keyboard.js';
import { mountRefPresetImport } from './ref-preset-import.js';
import { openPresetBrowser, presetBrowserName, stepPreset, syncPresetBrowser } from './ui-preset-browser.js';
import { ASSET_TARGET, importAndReport, mountAssetImport, pickFiles, setAssetHandler } from './asset-import.js';
import { askPersistence, exportPatchFile, importPatchFile, onStoreNotice, openDeviceStore } from './device-store.js';
import { makeCollapsible, cardStore, openSheet, setGroupExclusive, decoratePhoneCards, mountCardsWhenPhone, refreshCardSummaries, scheduleCardSummaries, resetLayout } from './ui-shell.js';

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

  // View mode tabs (the Rust VIEW_MODES), filled once the tables are in; a phone keeps them on the GLOBAL page
  const modeTabs = document.createElement('div');
  modeTabs.className = 'mode-tabs';
  const tabButtons = {};
  function buildModeTabs() {
    VIEW_MODES.forEach((id, i) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'mode-tab';
      btn.dataset.view = id;
      btn.textContent = VIEW_MODE_LABELS[i];
      if (VIEW_MODE_SHORT[i] !== VIEW_MODE_LABELS[i]) btn.dataset.short = VIEW_MODE_SHORT[i];
      // On the GLOBAL page the EQ view is the FX group's DYN EQ page, so the bottom bar follows it
      btn.addEventListener('click', () => (id === 'eq' && synthUi && synthUi.viewSlot.contains(modeTabs) ? synthUi.setSubTab(id) : setView(id)));
      modeTabs.appendChild(btn);
      tabButtons[id] = btn;
    });
  }
  headerEl.appendChild(modeTabs);

  // Preset switch (< name >): the name opens the preset browser (ui-preset-browser.js)
  const presetBar = document.createElement('div');
  presetBar.className = 'preset-bar';
  const prevPresetBtn = document.createElement('button');
  prevPresetBtn.type = 'button';
  prevPresetBtn.className = 'hdr-btn';
  prevPresetBtn.textContent = '<';
  prevPresetBtn.title = 'Previous Preset';
  prevPresetBtn.setAttribute('aria-label', 'Previous Preset');

  const presetNameBtn = document.createElement('button');
  presetNameBtn.type = 'button';
  presetNameBtn.className = 'hdr-btn preset-name';
  presetNameBtn.setAttribute('aria-label', 'Open the preset browser');
  presetNameBtn.setAttribute('aria-haspopup', 'dialog');

  function presetError(err) {
    syncHeaderControls();
    const msg = err && err.message ? err.message : String(err);
    statusPill.textContent = msg.toUpperCase().slice(0, 64);
    statusPill.title = 'This preset could not be loaded (an older version may have saved it)';
  }

  const nextPresetBtn = document.createElement('button');
  nextPresetBtn.type = 'button';
  nextPresetBtn.className = 'hdr-btn';
  nextPresetBtn.textContent = '>';
  nextPresetBtn.title = 'Next Preset';
  nextPresetBtn.setAttribute('aria-label', 'Next Preset');

  presetBar.appendChild(prevPresetBtn);
  presetBar.appendChild(presetNameBtn);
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
    host.loadInitPatch();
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

  const layoutBtn = document.createElement('button');
  layoutBtn.type = 'button';
  layoutBtn.className = 'hdr-btn hdr-reset-layout';
  layoutBtn.textContent = 'RESET LAYOUT';
  layoutBtn.title = 'Put folded panels and resized areas back to their defaults on this device';
  layoutBtn.addEventListener('click', () => resetLayout());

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
  meterFill.hidden = true;
  const meterMask = document.createElement('canvas');
  meterMask.className = 'master-meter-mask';
  meterMask.height = 1;
  meterWrap.append(meterFill, meterMask);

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

  // Any user content: the Rust engine sorts out what each file is and where it goes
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
  [savePresetBtn, delPresetBtn, initPresetBtn, assetFilesBtn, assetFolderBtn, exportBtn, importBtn, layoutBtn, panicBtn].forEach((b) =>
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
    const u = host.undoDepth ? host.undoDepth() : 0;
    const r = host.redoDepth ? host.redoDepth() : 0;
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
  [hdrUndo, deskUndo].forEach((b) => b.addEventListener('click', () => host.undo()));
  [hdrRedo, deskRedo].forEach((b) => b.addEventListener('click', () => host.redo()));
  // Ctrl/Cmd+Z, Ctrl/Cmd+Shift+Z and Ctrl+Y: the Rust engine says which key is which; text fields keep their own undo
  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.repeat) return;
    const t = e.target;
    const inText = !!t && (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName));
    const mods = (e.ctrlKey ? 1 : 0) | (e.metaKey ? 2 : 0) | (e.shiftKey ? 4 : 0) | (e.altKey ? 8 : 0) | (inText ? 16 : 0);
    const act = host.historyKey ? host.historyKey(e.key, mods) : 0;
    if (!act) return;
    e.preventDefault();
    if (act === 1) host.undo();
    else host.redo();
  });
  holdTip(hdrUndo);
  holdTip(hdrRedo);
  presetSwitch.append(hdrUndo, hdrRedo);
  quickBar.append(hdrPlay, hdrBpm, presetSwitch);
  headerEl.insertBefore(quickBar, modeTabs);
  actionsBar.insertBefore(deskBpm, audioBtn);

  let presetImport = null;
  function openBrowser() {
    openPresetBrowser({
      host,
      onError: presetError,
      onSave: () => savePresetBtn.click(),
      onImportFiles: () => presetImport && presetImport.pickFiles(),
      onImportFolder: () => presetImport && presetImport.pickFolder(),
    });
  }

  // Create the host and wire UI
  const host = new WebAudioHost();
  host.on('history', () => {
    syncHist();
    syncPresetLabel();
  });
  host.on('refresh', syncHist);
  host.on('preset', syncHist);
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

  // Bottom-bar groups: which group holds a screen and what a press opens are the Rust engine's (phone_nav.rs)
  const groupBar = document.createElement('nav');
  groupBar.className = 'nav-groups';
  groupBar.setAttribute('aria-label', 'Sections');
  const groupBtns = [];
  const lastScreen = [];
  let activeGroup = -1;
  const screenIndex = (screen) => NAV_SCREENS.indexOf(screen) >>> 0;
  function buildNavGroups() {
    NAV_GROUPS.forEach((key, g) => {
      lastScreen[g] = navPress(g, false, screenIndex(''));
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'nav-group-btn';
      b.dataset.group = key;
      b.textContent = NAV_GROUP_LABELS[g];
      b.addEventListener('click', () => {
        if (synthUi) synthUi.setSubTab(NAV_SCREENS[navPress(g, g === activeGroup, lastScreen[g])]);
      });
      groupBar.appendChild(b);
      groupBtns.push(b);
    });
  }
  function syncNavGroups(screen) {
    const s = screenIndex(screen);
    const g = navGroupOf(s);
    activeGroup = g;
    lastScreen[g] = s;
    navHost.dataset.group = NAV_GROUPS[g];
    navHost.dataset.multi = NAV_SCREENS.filter((_, i) => navGroupOf(i) === g).length > 1 ? 'true' : 'false';
    groupBtns.forEach((b, o) => {
      b.classList.toggle('is-active', o === g);
      b.setAttribute('aria-pressed', o === g ? 'true' : 'false');
    });
    if (synthUi) {
      synthUi.navEl.querySelectorAll('[data-tab]').forEach((b) => {
        const bg = navGroupOf(screenIndex(b.dataset.tab));
        b.dataset.group = NAV_GROUPS[bg];
        b.classList.toggle('is-off-group', bg !== g);
      });
    }
  }

  // The open page lives in the URL hash: reload keeps it, and the browser Back button steps through pages.
  // A page's screen: ARP and CLIP are the sequencer screen; '#seq' is the screen itself.
  const navPage = (tab) => NAV_PAGE_SCREENS[NAV_PAGES.indexOf(tab)] || tab;
  function readNavHash() {
    const h = String(window.location.hash || '').replace(/^#/, '').toLowerCase();
    return NAV_PAGES.includes(h) || NAV_SCREENS.includes(h) ? h : '';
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


  // A storage notice holds the badge for a while; its whole text is the badge's tooltip.
  let noticeUntil = 0;
  let noticeTimer = 0;
  onStoreNotice((n) => {
    noticeUntil = Date.now() + 12000;
    statusPill.textContent = n.text.slice(0, 64);
    statusPill.title = n.detail || n.text;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => syncHeaderStatus(), 12100);
  });

  function syncHeaderStatus(status) {
    const st = status || host.getStatus();
    if (st.ready && Date.now() < noticeUntil) {
      statusPill.classList.toggle('is-active', !!st.running);
    } else if (!st.ready) {
      statusPill.textContent = 'INIT WASM...';
      statusPill.classList.remove('is-active');
    } else if (st.running) {
      statusPill.textContent = 'RUST WASM | AUDIO ON';
      statusPill.title = 'Pure Rust WebAssembly DSP running';
      statusPill.classList.add('is-active');
      brandDot.style.background = UI_THEME.sigGlint;
      brandDot.style.boxShadow = `0 0 8px ${UI_THEME.sig}`;
    } else {
      statusPill.textContent = 'RUST WASM READY';
      statusPill.title = 'Pure Rust WebAssembly DSP ready';
      statusPill.classList.remove('is-active');
      brandDot.style.background = UI_THEME.sig;
      brandDot.style.boxShadow = `0 0 8px ${UI_THEME.sig}`;
    }

    const playing = host.getParam(PARAM_ID.PATTERN_PLAY) >= 0.5;
    audioBtn.classList.toggle('is-running', st.running);
    const playingNow = st.running && playing;
    hdrPlay.textContent = playingNow ? '\u25A0' : '\u25B6';
    hdrPlay.setAttribute('aria-label', playingNow ? 'Stop' : 'Play');
    hdrPlay.classList.toggle('is-active', playingNow);
    const bv = host.getParam(PARAM_ID.BPM);
    hdrBpm.textContent = deskBpm.textContent = st.ready ? bpmText(bv) : '';
    if (!st.running) {
      audioBtn.textContent = '▶ START';
    } else {
      audioBtn.textContent = playing ? '■ STOP' : '▶ PLAY';
    }
  }

  // The loaded preset's name (the Rust preset browser), marked by the Rust engine once the sound was edited
  function syncPresetLabel() {
    if (!host.getStatus().ready) {
      presetNameBtn.textContent = hdrName.textContent = hdrName.title = '';
      return;
    }
    syncPresetBrowser(host);
    const label = host.presetLabel(presetBrowserName() || 'No preset');
    presetNameBtn.textContent = presetNameBtn.title = hdrName.textContent = hdrName.title = label;
  }

  function syncHeaderControls() {
    const st = host.getStatus();
    delPresetBtn.disabled = !host.getUserPresetName();
    syncPresetLabel();
    mainSlider.value = String(host.getParam(PARAM_ID.MASTER_GAIN));
    syncHeaderStatus(st);
  }

  // Header Event Wiring
  prevPresetBtn.addEventListener('click', () => {
    if (host.getStatus().ready) stepPreset(host, -1, presetError);
  });

  nextPresetBtn.addEventListener('click', () => {
    if (host.getStatus().ready) stepPreset(host, 1, presetError);
  });
  presetNameBtn.addEventListener('click', () => {
    if (host.getStatus().ready) openBrowser();
  });

  hdrPlay.addEventListener('click', () => audioBtn.click());
  hdrPrev.addEventListener('click', () => prevPresetBtn.click());
  hdrNext.addEventListener('click', () => nextPresetBtn.click());
  hdrName.addEventListener('click', () => presetNameBtn.click());
  [hdrBpm, deskBpm].forEach((b) =>
    b.addEventListener('click', () => {
      if (keyboardUi) keyboardUi.openTempo();
    })
  );

  presetImport = mountRefPresetImport({
    host,
    refresh: () => {
      syncHeaderControls();
      if (synthUi) synthUi.syncAll();
    },
  });

  savePresetBtn.addEventListener('click', async () => {
    if (!host.getStatus().ready) return;
    const current = host.getUserPresetName() || '';
    const name = window.prompt('Preset name', current || 'My Bass');
    if (name === null) return;
    const clean = name.trim();
    if (!clean) return;
    const exists = host.listUserPresets().some((p) => p.name === clean);
    if (exists && clean !== current && !window.confirm(`Overwrite "${clean}"?`)) return;
    askPersistence();
    if (!(await host.saveUserPreset(clean))) {
      statusPill.textContent = 'COULD NOT SAVE PRESET';
    }
    syncHeaderControls();
  });

  delPresetBtn.addEventListener('click', async () => {
    const name = host.getUserPresetName();
    if (!name || !window.confirm(`Delete user preset "${name}"?`)) return;
    if (!(await host.deleteUserPreset(name))) statusPill.textContent = 'COULD NOT DELETE PRESET';
    syncHeaderControls();
  });

  audioBtn.addEventListener('click', async () => {
    if (!host.getStatus().ready) return;
    const wasRunning = host.getStatus().running;
    try {
      await host.ensureRunning();
    } catch (err) {
      const msg = err && err.message ? err.message : String(err);
      statusPill.textContent = `AUDIO ERROR: ${msg.slice(0, 64)}`;
      statusPill.title = msg;
      console.error('[BassSynth Start Audio]', err);
      return;
    }
    const action = host.startAction(wasRunning);
    if (action === 1) host.setParam(PARAM_ID.PATTERN_PLAY, 1, true);
    else if (action === 2) host.setParam(PARAM_ID.PATTERN_PLAY, 0, true);
    syncHeaderStatus();
  });

  panicBtn.addEventListener('click', () => {
    host.allNotesOff();
    if (keyboardUi) keyboardUi.syncAll();
  });

  mainSlider.addEventListener('input', () => {
    host.setParam(PARAM_ID.MASTER_GAIN, Number(mainSlider.value), false);
  });

  exportBtn.addEventListener('click', async () => {
    const jsonText = await exportPatchFile(host);
    const blob = new Blob([jsonText], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    const label = host.getUserPresetName() || 'patch';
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
      await importPatchFile(host, text);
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
    const st = host.getStatus();
    if (!st.ready || st.running) return;
    host
      .ensureRunning()
      .then(() => {
        syncHeaderStatus();
        if (host.getStatus().running) {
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

  host
    .init(wasmSource)
    .then(() => openDeviceStore(host))
    .then(() => {
      buildModeTabs();
      buildNavGroups();
      synthUi = mountSynthUi(synthPane, host);
      eqUi = mountDynamicEqUi(eqPane, host, synthUi.modHooks);
      keyboardUi = mountKeyboardBar(keyboardDock, host, synthUi.modHooks);
      mountAssetImport({ host });
      setAssetHandler('refresh', () => {
        syncHeaderControls();
        if (synthUi) synthUi.syncAll();
      });
      const importAssets = (folder) =>
        pickFiles({ multiple: true, folder }).then((files) => {
          if (files.length) importAndReport(host, files, { target: ASSET_TARGET.PAGE });
        });
      assetFilesBtn.addEventListener('click', () => importAssets(false));
      assetFolderBtn.addEventListener('click', () => importAssets(true));

      setView(currentView);
      syncHeaderControls();
      mountCardsWhenPhone(() => decoratePhoneCards(synthPane));

      host.on('preset', () => {
        syncHeaderControls();
        refreshCardSummaries();
      });
      host.on('refresh', () => {
        syncHeaderControls();
        refreshCardSummaries();
      });
      host.on('status', (st) => {
        syncHeaderStatus(st);
      });
      host.on('param', (id) => {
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
        host,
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
      navHost.appendChild(synthUi.soundStripEl);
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
      // A phone has two tab levels: the view modes sit on the GLOBAL page (Rust NAV.VIEW_MODE_GROUP)
      const phone = window.matchMedia('(max-width: 599.98px), (max-width: 1099.98px) and (max-height: 520px) and (orientation: landscape)');
      const placeQuick = () => {
        if (phone.matches) synthUi.viewSlot.appendChild(modeTabs);
        else headerEl.insertBefore(modeTabs, presetBar.parentNode === headerEl ? presetBar : headerZoom);
        if (phoneLandscape.matches) navHost.insertBefore(quickBar, navHost.firstChild);
        else headerEl.insertBefore(quickBar, phone.matches ? headerZoom : modeTabs);
        synthUi.viewSlot.dataset.group = NAV_GROUPS[NAV.VIEW_MODE_GROUP];
        syncNavH();
      };
      phoneLandscape.addEventListener('change', placeQuick);
      phone.addEventListener('change', placeQuick);
      placeQuick();
      window.addEventListener('resize', syncNavH);
      if (typeof ResizeObserver === 'function') new ResizeObserver(syncNavH).observe(groupBar);
      synthUi.onViewChange(currentView);

      meterMask.width = meterCellCount();
      const meterCtx = meterMask.getContext('2d');
      const meterMaskColor = getComputedStyle(meterMask).color;
      let meterLevel = -1;
      // A frame is drawn when a telemetry message arrived: with nothing new the page asks for no frames at all
      const renderLoop = () => {
        rafId = 0;
        if (document.hidden) return;
        const telemetry = host.getTelemetry();
        if (synthUi && currentView !== 'eq') synthUi.renderFrame(telemetry);
        if (eqUi && currentView !== 'synth') eqUi.renderFrame(telemetry);
        if (keyboardUi) keyboardUi.renderFrame(telemetry);
        if (meterCtx && telemetry && telemetry.length > TELE.meterOutR) {
          const level = meterCells(telemetry[TELE.meterOutL], telemetry[TELE.meterOutR]);
          if (level !== meterLevel) {
            meterLevel = level;
            meterCtx.clearRect(0, 0, meterMask.width, 1);
            meterCtx.fillStyle = meterMaskColor;
            meterCtx.fillRect(level, 0, meterMask.width, 1);
            meterFill.hidden = false;
          }
        }
      };
      const frameSoon = () => {
        if (!rafId) rafId = requestAnimationFrame(renderLoop);
      };
      if (rafId) cancelAnimationFrame(rafId);
      rafId = 0;
      host.on('tick', frameSoon);
      // The header meter is on screen while the page is: its level drives the frames while sound plays
      const watchMeter = () => {
        const visible = !document.hidden;
        host.watchView('outMeter', VIEW_WATCH.TELEMETRY, TELE.meterOutL, visible);
        if (visible) frameSoon();
      };
      document.addEventListener('visibilitychange', watchMeter);
      watchMeter();
      frameSoon();
    })
    .catch((err) => {
      const msg = err && err.message ? err.message : String(err);
      const wasmErr = host.getStatus().wasmError;
      const text = wasmErr ? `WebAssembly required: the synth failed to load (${wasmErr}).` : `Failed to start: ${msg}`;
      statusPill.textContent = wasmErr ? 'WEBASSEMBLY REQUIRED' : `INIT ERROR: ${msg.slice(0, 64)}`;
      statusPill.title = text;
      brandDot.style.background = UI_THEME.alert;
      brandDot.style.boxShadow = `0 0 8px ${UI_THEME.alert}`;
      const box = document.createElement('div');
      box.id = 'load-error';
      box.setAttribute('role', 'alert');
      box.style.cssText = 'margin:24px auto;max-width:560px;padding:16px 20px;border:1px solid var(--ng-alert);border-radius:8px;color:var(--ng-alert-hi);background:var(--glass-solid);font:14px/1.5 system-ui,sans-serif;';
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

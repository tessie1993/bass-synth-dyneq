// CLIP module of the ARP / CLIP page: slot rail, piano roll with its toolbar and lanes, clip inspector.

import {
  SEQ_ID,
  SEQ_CLIP_MODE_NAMES,
  SEQ_CLIP_TIME_NAMES,
  SEQ_CLIP_RATE_NAMES,
  SEQ_KB_SPAN_NAMES,
  SEQ_CLIP_FEEL_NAMES,
  SEQ_QUANT_NAMES,
} from './seq-data.js';
import { SEQ_CLIP, seqEl, seqBtn } from './ui-seq.js';
import { TELE, PARAM_ID, NOTE_CLASS_NAMES, noteName, rustIds } from './web-audio.js';
import { setAssetHandler } from './asset-import.js';
import { uiBox } from './ui-theme.js';
import { attachResize } from './ui-resize.js';

// Record ops and what the page does after one (crates/dsp/src/clip_rec.rs)
const REC_OP = rustIds('CLIP_REC_OP');
const REC_FX = rustIds('CLIP_REC_FX');
// Display list layout and sizes of crates/dsp/src/roll.rs (VIEW_HEAD, READOUT_W / _H, TOUCH_TAB_W / _H)
const VIEW_HEAD = 26;
const READOUT_W = 132;
const READOUT_H = 24;
const TAB_W = 22;
const TAB_H = 16;

export function mountClipUi(ctx) {
  const {
    host, root, reg, gp, sq, sqText, sqState, sqSet, active, slotName, slotOp,
    save, say, pSel, withArrows, pCheck, pStep, field, pane, op, dropIns, slotRail,
    applySlot, bankAction, fillBankSel, showMode,
  } = ctx;
  // Name of the active clip, or "Clip N" for an unnamed slot.
  const clipTitle = () => sqText('roll_clip_title');

  const clipEl = seqEl('div', 'sq-clip');
  root.appendChild(clipEl);
  const accent = getComputedStyle(document.documentElement).getPropertyValue('--sq-clip').trim() || '#3ecfa0';

  // slot rail: bank, 12 clip slots, slot actions
  const clipBankSel = seqEl('select', 's2-select sq-sel sq-bank-sel');
  clipBankSel.setAttribute('aria-label', 'Clip bank');
  const rail = slotRail(SEQ_CLIP, 'Clip', clipBankSel);
  clipEl.appendChild(rail.el);
  rail.slots.forEach((sl, i) => {
    sl.prev = seqEl('canvas', 'sq-slot-prev');
    sl.prev.width = 96;
    sl.prev.height = 28;
    sl.prev.setAttribute('aria-hidden', 'true');
    sl.pick.appendChild(sl.prev);
    sl.pick.addEventListener('click', () => {
      if (i !== active(SEQ_CLIP)) pushClip(i, true);
    });
    sl.play.addEventListener('click', () => launchClip(i));
  });

  // stage: toolbar, piano roll, lanes
  const rollWrap = seqEl('div', 'sq-roll-wrap sq-stage');
  clipEl.appendChild(rollWrap);
  const rollBar = seqEl('div', 'sq-toolbar');
  rollBar.setAttribute('role', 'toolbar');
  rollBar.setAttribute('aria-label', 'Piano roll tools');
  rollWrap.appendChild(rollBar);
  const group = (cls, label) => {
    const g = seqEl('div', 'sq-tb-group ' + cls);
    g.setAttribute('role', 'group');
    g.setAttribute('aria-label', label);
    rollBar.appendChild(g);
    return g;
  };
  const toolSeg = group('sq-seg sq-tools', 'Edit tool');
  // in the order of the Rust engine's roll tools
  const toolBtns = [['draw', 'DRAW', 'Draw: tap to add a note, drag a note to move it, drag its end to resize'], ['select', 'SELECT', 'Select: drag a box around notes, then drag them to move or resize'], ['erase', 'ERASE', 'Erase: tap or swipe over notes to delete them']].map(([k, t, title], i) => {
    const b = seqBtn('sq-seg-btn sq-tool', t, title);
    b.dataset.tool = k;
    b.addEventListener('click', () => setTool(i));
    toolSeg.appendChild(b);
    return b;
  });
  const gridGrp = group('sq-tb-grid', 'Grid');
  const gridSel = seqEl('select', 's2-select sq-sel sq-grid-sel');
  gridSel.setAttribute('aria-label', 'Grid size');
  gridSel.title = 'Grid size: notes snap to it';
  sqText('roll_snaps').split('\n').forEach((t) => gridSel.appendChild(seqEl('option', '', t)));
  gridSel.selectedIndex = sq('roll_snap', -1);
  const gridStep = (text, title, dir) => {
    const b = seqBtn('s2-toggle sq-grid-step', text, title);
    b.addEventListener('click', () => {
      gridSel.selectedIndex = sq('roll_snap_step', dir);
      roll.draw();
    });
    return b;
  };
  gridGrp.appendChild(seqEl('span', 's2-micro-lbl sq-tb-lbl', 'GRID'));
  gridGrp.appendChild(gridStep('◀', 'Coarser grid', -1));
  gridGrp.appendChild(gridSel);
  gridGrp.appendChild(gridStep('▶', 'Finer grid', 1));
  const histGrp = group('sq-tb-hist', 'History');
  const undoBtn = seqBtn('s2-toggle sq-undo', 'UNDO', 'Undo the last note edit');
  const redoBtn = seqBtn('s2-toggle sq-redo', 'REDO', 'Redo the note edit');
  histGrp.appendChild(undoBtn);
  histGrp.appendChild(redoBtn);
  // Record into this clip: the Rust banks and engine decide, the buttons show seq_rec_view
  const recGrp = group('sq-tb-rec', 'Record');
  const recBtns = ['REC', 'MODE', 'METRO', 'COUNT_IN', 'KEEP', 'UNDO'].map((name) => {
    const b = seqBtn('s2-toggle is-green sq-rec-ctl', '', '');
    b.addEventListener('click', () => recOp(REC_OP[name]));
    recGrp.appendChild(b);
    return b;
  });
  recBtns[0].classList.add('sq-rec');
  const countLbl = seqEl('span', 'sq-count');
  countLbl.title = 'Notes in this clip';
  rollBar.appendChild(countLbl);
  const viewGrp = group('sq-tb-view', 'View');
  // [button, the Rust roll's zoom room bit it needs]
  const zoomBtns = [];
  const zoomBtn = (cls, text, title, fx, fy, bit) => {
    const b = seqBtn('s2-toggle sq-zoom ' + cls, text, title);
    b.addEventListener('click', () => roll.zoom(fx, fy));
    viewGrp.appendChild(b);
    zoomBtns.push([b, bit]);
  };
  zoomBtn('sq-zx-out', 'TIME −', 'Zoom out in time: more of the clip', 1 / 1.5, 1, 1);
  zoomBtn('sq-zx-in', 'TIME +', 'Zoom in in time', 1.5, 1, 2);
  zoomBtn('sq-zy-out', 'ROWS −', 'Smaller rows: more notes in view', 1, 1 / 1.25, 4);
  zoomBtn('sq-zy-in', 'ROWS +', 'Taller rows', 1, 1.25, 8);
  const fitBtn = seqBtn('s2-toggle sq-fit', 'FIT', 'Show the whole clip and its notes');
  viewGrp.appendChild(fitBtn);
  const foldBtn = seqBtn('s2-toggle is-green sq-fold', 'FOLD', 'Show only the notes in use');
  foldBtn.setAttribute('aria-pressed', 'false');
  viewGrp.appendChild(foldBtn);
  const bigBtn = seqBtn('s2-toggle is-green sq-big', 'BIG', 'A taller roll');
  bigBtn.setAttribute('aria-pressed', 'false');
  bigBtn.addEventListener('click', () => rollSize.toggleBig());
  group('sq-tb-size', 'Roll size').appendChild(bigBtn);
  // openers of the inspector where it is a drawer over the roll
  const panelGrp = group('sq-tb-panels', 'Panels');
  const setBtn = seqBtn('s2-toggle is-green sq-tb-panel sq-open-settings', 'CLIP', 'Clip settings');
  const toolsBtn = seqBtn('s2-toggle is-green sq-tb-panel sq-open-tools', 'TOOLS', 'MIDI tools: chords, patterns, randomisers, transforms');
  panelGrp.appendChild(setBtn);
  panelGrp.appendChild(toolsBtn);
  // Selection bar: edits of the selected notes without a keyboard (roll_key ops); shown while notes are selected
  const selGrp = group('sq-tb-sel', 'Selected notes');
  selGrp.hidden = true;
  const KEY = { all: 0, none: 1, earlier: 2, later: 3, up: 4, down: 5, octUp: 6, octDown: 7, shorter: 8, longer: 9, duplicate: 10, softer: 11, louder: 12 };
  const selOps = [
    ['none', '✕', 'Clear the selection'],
    ['earlier', '◀', 'Selected notes one grid step earlier'],
    ['later', '▶', 'Selected notes one grid step later'],
    ['up', '▲', 'Selected notes a semitone up'],
    ['down', '▼', 'Selected notes a semitone down'],
    ['octUp', 'OCT+', 'Selected notes an octave up'],
    ['octDown', 'OCT−', 'Selected notes an octave down'],
    ['shorter', 'LEN−', 'Selected notes one grid step shorter'],
    ['longer', 'LEN+', 'Selected notes one grid step longer'],
    ['softer', 'VEL−', 'Selected notes softer'],
    ['louder', 'VEL+', 'Selected notes louder'],
    ['duplicate', 'DUP', 'Copy the selected notes right after them'],
    ['all', 'ALL', 'Select every note'],
  ];
  selOps.forEach(([k, t, title]) => {
    const b = seqBtn('s2-toggle sq-sel-op sq-sel-' + k, t, title);
    b.addEventListener('click', () => keyEdit(KEY[k]));
    selGrp.appendChild(b);
  });
  const delBtn = seqBtn('s2-toggle sq-del', 'DEL', 'Delete the selected notes');
  selGrp.appendChild(delBtn);

  const canvasBox = seqEl('div', 'sq-roll-box');
  rollWrap.appendChild(canvasBox);
  // Roll height: a drag handle under it, and BIG as one of its sizes (ui-resize.js)
  const rollSize = attachResize({
    host,
    area: 'roll',
    label: 'piano roll',
    target: canvasBox,
    place: (el) => rollWrap.appendChild(el),
    apply: (px, is) => {
      canvasBox.style.minHeight = px ? px + 'px' : '';
      canvasBox.toggleAttribute('data-sized', !!px);
      clipEl.dataset.roll = is.big ? 'big' : '';
      bigBtn.classList.toggle('is-active', is.big);
      bigBtn.setAttribute('aria-pressed', is.big ? 'true' : 'false');
    },
  });
  const canvas = seqEl('canvas', 'sq-roll');
  canvas.style.touchAction = 'none';
  canvas.tabIndex = 0;
  canvas.setAttribute('role', 'application');
  canvas.setAttribute('aria-label', 'Clip piano roll');
  canvas.setAttribute('aria-roledescription', 'piano roll');
  canvasBox.appendChild(canvas);
  const noteMenu = seqEl('div', 'sq-note-menu');
  noteMenu.setAttribute('role', 'dialog');
  noteMenu.setAttribute('aria-label', 'Note');
  noteMenu.hidden = true;
  canvasBox.appendChild(noteMenu);
  // Lane picker under the roll: the Rust engine lists the lanes it can paint below the notes.
  const lanesEl = seqEl('div', 'sq-lanes sq-clip-lanes');
  lanesEl.setAttribute('role', 'tablist');
  lanesEl.setAttribute('aria-label', 'Lane');
  rollWrap.appendChild(lanesEl);

  // inspector: clip settings and MIDI tools
  const insp = seqEl('aside', 'sq-insp');
  insp.setAttribute('aria-label', 'Clip inspector');
  clipEl.appendChild(insp);
  const inspTabs = seqEl('div', 'sq-insp-tabs');
  insp.appendChild(inspTabs);
  const editViewBtn = seqBtn('sq-insp-tab is-active', 'CLIP', 'Clip settings');
  const createViewBtn = seqBtn('sq-insp-tab', 'MIDI TOOLS', 'MIDI tools: chords, patterns, randomisers, transforms');
  const inspClose = seqBtn('s2-toggle sq-insp-close', '✕', 'Close the panel');
  inspTabs.appendChild(editViewBtn);
  inspTabs.appendChild(createViewBtn);
  inspTabs.appendChild(inspClose);
  const settingsEl = seqEl('div', 'sq-insp-page sq-settings');
  insp.appendChild(settingsEl);

  const cSet = pane('LIBRARY', 'sq-pane-cset');
  const clipSel = seqEl('select', 's2-select sq-sel sq-clip-sel');
  clipSel.setAttribute('aria-label', 'Clip: load, save or reset');
  cSet.body.appendChild(field('CLIP', withArrows(clipSel), 'sq-wide'));
  const clipEditAll = seqBtn('s2-toggle is-green sq-edit-all', 'EDIT ALL', 'Apply clip setting edits to all 12 clips');
  clipEditAll.addEventListener('click', () => {
    sqSet(SEQ_CLIP, 2, sqState(SEQ_CLIP, 2) ? 0 : 1);
    syncClipBank();
    save();
  });
  const fileRow = seqEl('div', 'sq-file-row');
  fileRow.appendChild(clipEditAll);
  const impBtn = seqBtn('s2-toggle sq-midi-in', 'IMPORT', 'Load a .mid file into this clip');
  const expBtn = seqBtn('s2-toggle sq-midi-out', 'EXPORT', 'Save this clip as a .mid file');
  const clearBtn = seqBtn('s2-toggle sq-clear', 'CLEAR', 'Erase all notes of this clip');
  fileRow.appendChild(impBtn);
  fileRow.appendChild(expBtn);
  fileRow.appendChild(clearBtn);
  cSet.body.appendChild(fileRow);
  settingsEl.appendChild(cSet.el);
  const midiFile = seqEl('input');
  midiFile.type = 'file';
  midiFile.accept = '.mid,.midi,audio/midi';
  midiFile.style.display = 'none';
  midiFile.className = 'sq-midi-file';
  midiFile.tabIndex = -1;
  midiFile.setAttribute('aria-hidden', 'true');
  rollWrap.appendChild(midiFile);

  const cTime = pane('TIMING', 'sq-pane-ctime');
  cTime.body.appendChild(field('LENGTH', pStep(SEQ_ID.CLIP_LENGTH, 'Clip length in 16ths')));
  cTime.body.appendChild(field('RATE', pSel(SEQ_ID.CLIP_RATE, SEQ_CLIP_RATE_NAMES, 'Clip rate')));
  cTime.body.appendChild(field('FEEL', pSel(SEQ_ID.CLIP_FEEL, SEQ_CLIP_FEEL_NAMES, 'Clip rate feel')));
  // the clip start and an older clip's loop end are marks on the ruler; the roll redraws when they change
  let redrawRoll = () => {};
  [SEQ_ID.CLIP_LOOP_START, SEQ_ID.CLIP_LOOP_END, SEQ_ID.CLIP_OFFSET].forEach((id) => reg(id, () => redrawRoll()));
  cTime.body.appendChild(field('OFFSET', pStep(SEQ_ID.CLIP_OFFSET, 'Start offset in 16ths')));
  settingsEl.appendChild(cTime.el);

  const cPlay = pane('PLAYBACK', 'sq-pane-cplay');
  cPlay.body.appendChild(field('MODE', pSel(SEQ_ID.CLIP_MODE, SEQ_CLIP_MODE_NAMES, 'Clip play mode')));
  const timeField = field('SLICE', pSel(SEQ_ID.CLIP_TIME, SEQ_CLIP_TIME_NAMES, 'Random slice time'));
  cPlay.body.appendChild(timeField);
  reg(SEQ_ID.CLIP_MODE, () => timeField.classList.toggle('is-off', !sq('seq_clip_time_used', gp(SEQ_ID.CLIP_MODE))));
  cPlay.body.appendChild(field('LAUNCH QUANT', pSel(SEQ_ID.CLIP_LAUNCH_QUANT, SEQ_QUANT_NAMES, 'Clip launch quantise')));
  cPlay.body.appendChild(pCheck(SEQ_ID.CLIP_RETRIG, 'RETRIG', 'is-green'));
  settingsEl.appendChild(cPlay.el);

  const cKeys = pane('KEYBOARD', 'sq-pane-ckeys', true);
  cKeys.body.appendChild(field('KB SPAN', pSel(SEQ_ID.CLIP_KB_SPAN, SEQ_KB_SPAN_NAMES, 'Keyboard span')));
  cKeys.body.appendChild(field('TRANSPOSE', pStep(SEQ_ID.CLIP_TRANS, 'Clip transpose')));
  cKeys.body.appendChild(pCheck(SEQ_ID.CLIP_VELO_TRIG, 'VELO TRIG', 'is-green'));
  cKeys.body.appendChild(pCheck(SEQ_ID.CLIP_NOTE_GATE, 'NOTE GATE', 'is-green'));
  settingsEl.appendChild(cKeys.el);

  // Rust engine parameters without a fixed place land in the pane their name points at.
  const cMore = pane('MORE', 'sq-pane-more', true);
  settingsEl.appendChild(cMore.el);
  dropIns('CLIP', [['CLIP_OFFSET', cTime], ['CLIP_TRIG', cPlay], ['CLIP_LAUNCH', cPlay], ['CLIP_KB', cKeys], ['CLIP_', cMore]], accent);

  const cHelp = pane('GESTURES', 'sq-pane-help', true);
  const helpList = seqEl('ul', 'sq-hint');
  [
    'DRAW: tap to add a note, drag a note to move it, drag its end to resize it. Touch: tap a note to remove it.',
    'SELECT: drag a box, then drag the notes. ERASE: tap or swipe over notes.',
    'Selected notes: the bar under the roll moves, transposes, lengthens, copies or deletes them.',
    'Touch: a short note moves from anywhere on it; after moving or drawing it, drag the tab under its end to resize it.',
    'Hold a note for its menu: velocity, length, mute, delete. Hold an edit near an edge to scroll.',
    'Two fingers: pinch to zoom, drag to scroll. Wheel: scroll, Shift across, Ctrl zoom.',
    'Drag the flags on the ruler for the clip start and end, the marker under them for where playback starts (hold it for Wrap Clip to Begin Here and Quantize); drag in the VEL lane for velocity.',
    'Keys: arrows move, Shift + arrows octave or length, Delete, Ctrl + A, Ctrl + D, Esc.',
  ].forEach((t) => helpList.appendChild(seqEl('li', '', t)));
  cHelp.body.appendChild(helpList);
  settingsEl.appendChild(cHelp.el);

  const coarse = () => (window.matchMedia && window.matchMedia('(pointer: coarse)').matches ? 1 : 0);
  // A piano-roll call (crates/wasm/src/roll.rs) with the canvas size and clip length up to date.
  const rc = (fn, ...args) => {
    const r = canvas.getBoundingClientRect();
    sq('roll_size', r.width, r.height, gp(SEQ_ID.CLIP_LENGTH));
    sq('roll_offset', gp(SEQ_ID.CLIP_OFFSET));
    sq('roll_loop', gp(SEQ_ID.CLIP_LOOP_START), gp(SEQ_ID.CLIP_LOOP_END));
    return sq(fn, ...args);
  };

  // The Rust engine's roll holds the notes being edited; this writes them to the slot and its note parameters.
  function writeClipNotes(undo) {
    if (undo) host.pushUndo();
    host.seqApply('seq_apply_notes', sq('roll_notes_out'));
    syncClipBank();
    save();
  }
  function showSlot() {
    sq('roll_load');
    rc('roll_fit', 0, coarse());
  }
  function pushClip(i, undo) {
    if (undo) host.pushUndo();
    sq('seq_select', SEQ_CLIP, i);
    applySlot(SEQ_CLIP);
    showSlot();
    syncClipBank();
    save();
  }
  function pullBanks() {
    if (host.seqPull()) {
      if (sq('roll_pulled') === 1) rc('roll_fit', 0, coarse());
      save();
    }
    if (ctx.syncArpBank) ctx.syncArpBank();
    syncClipBank();
  }
  const recPhase = () => {
    const t = host.getTelemetry();
    return t ? t[TELE.clipRec] : 0;
  };
  function drawRec() {
    const lines = sqText('seq_rec_view').split('\n');
    const st = host.seqNumsOut(sq('seq_result', 0));
    recBtns.forEach((b, i) => {
      const [label, title] = (lines[i] || '').split('\t');
      b.textContent = label || '';
      b.title = title || '';
      b.classList.toggle('is-active', !!st[2 * i]);
      b.setAttribute('aria-pressed', st[2 * i] ? 'true' : 'false');
      b.disabled = !st[2 * i + 1];
    });
  }
  // Effects of seq_rec_op in the order Rust gives them: undo point, engine command, notes, controls.
  function recEffects(fx) {
    const cmd = host.seqNumsOut(sq('seq_result', 0));
    if (fx & REC_FX.PUSH_UNDO) host.pushUndo();
    if (fx & REC_FX.ENGINE) host.clipRec(cmd);
    if (fx & REC_FX.NOTES) {
      host.seqApply('seq_apply_slot', SEQ_CLIP);
      sq('roll_load');
      syncClipBank();
    }
    if (fx & REC_FX.VIEW) drawRec();
  }
  function recOp(code) {
    host.ensureRunning().catch(() => {});
    recEffects(sq('seq_rec_op', code, recPhase()));
    save();
  }
  function commitEdit() {
    writeClipNotes(true);
    sq('roll_commit');
    syncMt();
  }
  function stepHistory(op) {
    if (!sq('roll_step', op)) return;
    writeClipNotes(false);
    syncMt();
  }
  // A selection edit (roll_key): notes that changed are one undo step
  function keyEdit(op) {
    const r = rc('roll_key', op);
    if (r > 1) commitEdit();
    roll.draw();
  }
  undoBtn.addEventListener('click', () => stepHistory(1));
  redoBtn.addEventListener('click', () => stepHistory(2));

  function setTool(i) {
    sq('roll_tool', i);
    toolBtns.forEach((b, k) => {
      b.classList.toggle('is-active', k === i);
      b.setAttribute('aria-pressed', k === i ? 'true' : 'false');
    });
    canvas.dataset.tool = toolBtns[i].dataset.tool;
  }

  // ----- piano roll canvas: the Rust engine keeps notes, view and gestures; this paints and forwards pointers -----
  const roll = (() => {
    // What a pointer call asks for (FX_* in crates/dsp/src/roll.rs).
    const FX = { COMMIT: 1, WRITE: 2, AUDITION: 4, KEY: 8, FULL: 16, MARKS: 32, MARKS_FIRST: 64, HOLD: 128, CLOSE_MENU: 256, SCROLL: 512 };
    const HOLD_MS = 500;
    // roll_hold: 1 a note's menu, 2 the start offset marker's menu
    const MENU_MARK = 2;
    // ruler mark kinds (MARK_* in crates/dsp/src/roll.rs): 1 is the start offset marker
    const MARK_OFFSET = 1;
    const held = new Set();
    let edgeRaf = 0;
    let playTick = -1;
    let holdTimer = 0;
    let menuGuard = null;
    noteMenu.addEventListener(
      'click',
      (e) => {
        if (menuGuard && performance.now() < menuGuard.until) {
          e.stopPropagation();
          e.preventDefault();
        }
      },
      true
    );

    // Roll colours come from the page theme (--sq-roll-* in app.css).
    let pal = null;
    const theme = () => {
      const cs = getComputedStyle(canvas);
      const col = (name, fallback) => cs.getPropertyValue('--sq-roll-' + name).trim() || fallback;
      pal = {
        bg: col('bg', '#18242c'),
        gap: col('gap', '#141d23'),
        off: col('row-off', '#151f26'),
        dark: col('row-dark', '#1b2a33'),
        row: col('row', '#22343e'),
        keyDark: col('key-dark', '#1a2229'),
        key: col('key', '#c3d5df'),
        keyText: col('key-text', '#9fb2bd'),
        bar: col('bar', '#131b21'),
        text: col('text', '#9fb6c2'),
        line: col('line', '210,235,245'),
        note: col('note', '#2fc7a3'),
        noteEdge: col('note-edge', '#8ff0d6'),
        noteText: col('note-text', '#0c1a17'),
        sel: col('sel', '#f2a33a'),
        selEdge: col('sel-edge', '#ffd9a0'),
        muted: col('muted', '#7f8e97'),
        end: col('end', '#3ecfa0'),
        play: col('play', '#eefdff'),
      };
    };

    function draw() {
      if (!canvas.isConnected || canvas.clientWidth === 0) return;
      if (!pal) theme();
      const v = host.seqNumsOut(rc('roll_view', playTick));
      if (v.length < VIEW_HEAD) return;
      countLbl.textContent = host.seqText(sq('seq_result', 0));
      const [w, h, keysW, rulerH, velH, rh, xEnd, playX, nRows, nLines, nLabels, nNotes, nVel, hasBox, bx, by, bw, bh, , nSel, rdKind, rdPitch, rdStart, rdVal, rdX, rdY] = v;
      delBtn.disabled = !nSel;
      if (selGrp.hidden === !!nSel) {
        selGrp.hidden = !nSel;
        rollWrap.dataset.sel = nSel ? '1' : '';
      }
      undoBtn.disabled = !sqState(SEQ_CLIP, 6);
      redoBtn.disabled = !sqState(SEQ_CLIP, 7);
      const room = sq('roll_zoom_room');
      zoomBtns.forEach(([b, bit]) => (b.disabled = !(room & bit)));
      const gw = w - keysW;
      const gridH = h - rulerH - velH;
      const dpr = Math.min(3, window.devicePixelRatio || 1);
      const bwPx = Math.round(w * dpr);
      const bhPx = Math.round(h * dpr);
      if (canvas.width !== bwPx || canvas.height !== bhPx) {
        canvas.width = bwPx;
        canvas.height = bhPx;
      }
      const c = canvas.getContext('2d');
      if (!c) return;
      c.setTransform(bwPx / w, 0, 0, bhPx / h, 0, 0);
      c.fillStyle = pal.bg;
      c.fillRect(0, 0, w, h);
      let o = VIEW_HEAD;
      // rows: [y, pitch, 1 black | 2 out of scale | 4 named]
      c.save();
      c.beginPath();
      c.rect(0, rulerH, w, gridH);
      c.clip();
      c.font = '10px sans-serif';
      c.textBaseline = 'middle';
      for (let i = 0; i < nRows; i++, o += 3) {
        const y = v[o];
        const p = v[o + 1];
        const f = v[o + 2];
        if (p < 0) {
          c.fillStyle = pal.gap;
          c.fillRect(0, y, w, rh);
          continue;
        }
        const black = f & 1;
        c.fillStyle = f & 2 ? pal.off : black ? pal.dark : pal.row;
        c.fillRect(keysW, y, gw, rh);
        c.fillStyle = 'rgba(0,0,0,0.28)';
        c.fillRect(keysW, y + rh - 1, gw, 1);
        c.fillStyle = black ? pal.keyDark : pal.key;
        c.fillRect(0, y, keysW - 1, rh - 1);
        if (f & 4) {
          c.fillStyle = black ? pal.keyText : pal.keyDark;
          c.fillText(noteName(p), 3, y + rh / 2 + 0.5);
        }
      }
      c.restore();
      // grid lines: [x, 0 snap / 1 beat / 2 bar]
      c.save();
      c.beginPath();
      c.rect(keysW, 0, gw, h);
      c.clip();
      for (let i = 0; i < nLines; i++, o += 2) {
        const kind = v[o + 1];
        c.strokeStyle = `rgba(${pal.line},${kind === 2 ? 0.4 : kind ? 0.22 : 0.08})`;
        c.beginPath();
        c.moveTo(v[o], kind ? 0 : rulerH);
        c.lineTo(v[o], h - velH);
        c.stroke();
      }
      if (xEnd < w) {
        c.fillStyle = 'rgba(0,0,0,0.45)';
        c.fillRect(xEnd, rulerH, w, gridH);
      }
      c.restore();
      // ruler labels: [x, bar, beat or 0]
      c.fillStyle = pal.bar;
      c.fillRect(0, 0, w, rulerH);
      c.fillStyle = pal.text;
      c.font = '10px sans-serif';
      c.textBaseline = 'alphabetic';
      for (let i = 0; i < nLabels; i++, o += 3) c.fillText(v[o + 2] ? `${v[o + 1]}.${v[o + 2]}` : String(v[o + 1]), v[o], 15);
      // ruler marks after a head [head size, item size, count]: [kind 0 end / 1 start offset / 2 start / 3 old loop end, held, line x, triangle x0 y0 x1 y1 x2 y2]
      const marks = host.seqNumsOut(rc('roll_ruler'));
      c.save();
      c.beginPath();
      c.rect(keysW, 0, gw, h);
      c.clip();
      const [markHead, markSize] = marks;
      for (let k = markHead; k < marks.length; k += markSize) {
        const [kind, held, lx, x0, y0, x1, y1, x2, y2] = marks.slice(k, k + markSize);
        c.strokeStyle = c.fillStyle = held ? pal.sel : kind === MARK_OFFSET ? pal.play : pal.end;
        c.beginPath();
        c.moveTo(lx, rulerH);
        c.lineTo(lx, h - velH);
        c.stroke();
        c.beginPath();
        c.moveTo(x0, y0);
        c.lineTo(x1, y1);
        c.lineTo(x2, y2);
        c.closePath();
        c.fill();
      }
      c.restore();
      // notes: [x, y, w, pitch, alpha, 1 selected | 2 muted | 4 named]
      c.beginPath();
      c.rect(keysW, rulerH, gw, gridH);
      c.save();
      c.clip();
      c.textBaseline = 'middle';
      for (let i = 0; i < nNotes; i++, o += 6) {
        const x = v[o];
        const y = v[o + 1];
        const wN = v[o + 2];
        const f = v[o + 5];
        const on = f & 1;
        const muted = f & 2;
        c.globalAlpha = v[o + 4];
        c.fillStyle = on ? pal.sel : pal.note;
        if (!muted) c.fillRect(x, y + 1, wN, rh - 2);
        c.globalAlpha = 1;
        c.strokeStyle = muted ? pal.muted : on ? pal.selEdge : pal.noteEdge;
        c.lineWidth = on ? 2 : 1;
        c.strokeRect(x + 0.5, y + 1.5, wN - 1, rh - 3);
        c.lineWidth = 1;
        if (on) {
          c.fillStyle = pal.selEdge;
          const hx = x + wN - 5;
          c.fillRect(hx, y + 4, 2, rh - 8);
          c.fillRect(hx + 3, y + 4, 2, rh - 8);
        }
        if (f & 4) {
          c.fillStyle = pal.noteText;
          c.fillText(noteName(v[o + 3]), x + 3, y + rh / 2 + 0.5);
        }
        // resize tab of a selected short note on a touch screen
        if (f & 8) {
          c.fillStyle = pal.selEdge;
          c.fillRect(x + wN - 4, y + rh, TAB_W, 4);
          c.fillRect(x + wN + TAB_W - 8, y + rh, 4, TAB_H);
        }
      }
      if (hasBox) {
        c.globalAlpha = 0.15;
        c.fillStyle = pal.sel;
        c.strokeStyle = pal.sel;
        c.fillRect(bx, by, bw, bh);
        c.globalAlpha = 1;
        c.strokeRect(bx + 0.5, by + 0.5, bw, bh);
      }
      c.restore();
      // velocity lane: [x, height, stem width, selected]
      const vy = h - velH;
      c.fillStyle = pal.bar;
      c.fillRect(0, vy, w, velH);
      c.fillStyle = pal.text;
      c.fillText('VEL', 6, vy + 14);
      c.strokeStyle = `rgba(${pal.line},0.2)`;
      c.beginPath();
      c.moveTo(0, vy + 0.5);
      c.lineTo(w, vy + 0.5);
      c.stroke();
      c.save();
      c.beginPath();
      c.rect(keysW, vy, gw, velH);
      c.clip();
      for (let i = 0; i < nVel; i++, o += 4) {
        const x = v[o];
        const top = h - 3 - v[o + 1];
        c.strokeStyle = v[o + 3] ? pal.sel : pal.note;
        c.fillStyle = c.strokeStyle;
        c.lineWidth = 2;
        c.beginPath();
        c.moveTo(x + 1, h - 3);
        c.lineTo(x + 1, top);
        c.lineTo(x + v[o + 2], top);
        c.stroke();
        c.beginPath();
        c.arc(x + 1, top, 3.5, 0, Math.PI * 2);
        c.fill();
      }
      c.lineWidth = 1;
      c.restore();
      if (playX >= 0) {
        c.strokeStyle = pal.play;
        c.beginPath();
        c.moveTo(playX, 0);
        c.lineTo(playX, h);
        c.stroke();
      }
      // readout of the note being edited, placed by the Rust engine away from the finger
      if (rdKind) {
        const pos = `${Math.floor(rdStart / 32) + 1}.${Math.floor((rdStart % 32) / 8) + 1}.${Math.floor((rdStart % 8) / 2) + 1}`;
        const text = rdKind === 2 ? `${noteName(rdPitch)}  VEL ${rdVal}` : `${noteName(rdPitch)}  ${pos}  ${rdVal}/32`;
        c.globalAlpha = 0.92;
        c.fillStyle = pal.bar;
        c.fillRect(rdX, rdY, READOUT_W, READOUT_H);
        c.globalAlpha = 1;
        c.strokeStyle = pal.sel;
        c.strokeRect(rdX + 0.5, rdY + 0.5, READOUT_W - 1, READOUT_H - 1);
        c.fillStyle = pal.selEdge;
        c.font = '12px sans-serif';
        c.textBaseline = 'middle';
        c.fillText(text, rdX + 8, rdY + READOUT_H / 2 + 0.5);
      }
    }

    function openMenu() {
      const info = () => host.seqNumsOut(rc('roll_menu_info'));
      const first = info();
      if (!first.length) return;
      noteMenu.innerHTML = '';
      const title = seqEl('div', 'sq-nm-title', noteName(first[0]));
      const close = seqBtn('s2-toggle sq-nm-close', '✕', 'Close');
      title.appendChild(close);
      noteMenu.appendChild(title);
      const step = (op) => () => {
        if (!sq('roll_menu_op', op)) return;
        writeClipNotes(false);
        render();
      };
      const row = (label, down, up) => {
        const r = seqEl('div', 'sq-nm-row');
        r.appendChild(seqEl('span', 'sq-nm-lbl', label));
        const m = seqBtn('s2-step-btn sq-nm-dec', '−', label + ' down');
        const val = seqEl('span', 'sq-nm-val');
        const pl = seqBtn('s2-step-btn sq-nm-inc', '+', label + ' up');
        m.addEventListener('click', step(down));
        pl.addEventListener('click', step(up));
        r.appendChild(m);
        r.appendChild(val);
        r.appendChild(pl);
        noteMenu.appendChild(r);
        return val;
      };
      const velVal = row('VEL', 0, 1);
      const lenVal = row('LEN', 2, 3);
      const acts = seqEl('div', 'sq-nm-row');
      const mute = seqBtn('s2-toggle sq-nm-mute', 'MUTE', 'Mute this note');
      const del = seqBtn('s2-toggle sq-nm-del', 'DELETE', 'Delete this note');
      acts.appendChild(mute);
      acts.appendChild(del);
      noteMenu.appendChild(acts);
      const render = () => {
        const m = info();
        if (!m.length) return;
        velVal.textContent = String(m[1]);
        lenVal.textContent = `${m[2]}/32`;
        mute.classList.toggle('is-active', !!m[3]);
      };
      mute.addEventListener('click', step(4));
      del.addEventListener('click', () => {
        sq('roll_menu_op', 5);
        closeMenu();
      });
      close.addEventListener('click', () => closeMenu());
      render();
      noteMenu.hidden = false;
      // place the menu above or below the note's row, inside the canvas
      const [, , , , ny, rh] = first;
      const g = canvas.getBoundingClientRect();
      const z = g.width / (canvas.clientWidth || g.width);
      const mh = noteMenu.offsetHeight * z;
      const above = ny - mh - 8;
      const below = ny + rh + 8;
      const preferAbove = g.top + ny > window.innerHeight / 2;
      let top = preferAbove ? (above >= 0 ? above : below) : below + mh <= g.height ? below : above;
      if (top < 0 || top + mh > g.height) top = Math.max(0, Math.min(g.height - mh, top));
      noteMenu.style.top = top / z + 'px';
      draw();
    }
    // The start offset marker's menu: lines from the Rust engine (roll_mark_menu) for its title, Wrap Clip to Begin
    // Here (with 1 when it would change anything) and the Quantize steps.
    function openMarkMenu() {
      const [title, wrapLine, quantLine] = sqText('roll_mark_menu').split('\n');
      const [wrapLabel, wrapOn] = wrapLine.split('\t');
      const [quantLabel, ...steps] = quantLine.split('\t');
      noteMenu.innerHTML = '';
      const head = seqEl('div', 'sq-nm-title', title);
      const close = seqBtn('s2-toggle sq-nm-close', '✕', 'Close');
      head.appendChild(close);
      noteMenu.appendChild(head);
      const wrap = seqBtn('s2-toggle sq-nm-wrap', wrapLabel.toUpperCase(), wrapLabel);
      wrap.disabled = wrapOn !== '1';
      noteMenu.appendChild(wrap);
      const quant = seqEl('select', 'sq-nm-quant');
      steps.forEach((t) => quant.appendChild(seqEl('option', '', t)));
      quant.selectedIndex = gp(SEQ_ID.CLIP_OFFSET_QUANT);
      quant.setAttribute('aria-label', quantLabel);
      noteMenu.appendChild(field(quantLabel.toUpperCase(), quant));
      wrap.addEventListener('click', () => {
        host.pushUndo();
        if (sq('roll_wrap')) {
          applySlot(SEQ_CLIP);
          syncClipBank();
          save();
          syncMt();
        }
        closeMenu();
      });
      quant.addEventListener('change', () => {
        host.pushUndo();
        host.setParam(SEQ_ID.CLIP_OFFSET_QUANT, quant.selectedIndex, false);
      });
      close.addEventListener('click', () => closeMenu());
      noteMenu.style.top = '0px';
      noteMenu.hidden = false;
      draw();
    }
    function closeMenu() {
      if (noteMenu.hidden) return;
      noteMenu.hidden = true;
      if (sq('roll_menu_close')) commitEdit();
      draw();
    }

    const audible = () => {
      const st = host.getStatus ? host.getStatus() : null;
      return !!sq('seq_clip_audible', gp(SEQ_ID.CLIP_PLAY), gp(SEQ_ID.CLIP_KB_SPAN), st && st.running ? 1 : 0);
    };
    // Carries out what the roll asks for after a pointer call.
    function act(fx, id) {
      const [pitch, value, vel, secs] = [0, 1, 2, 3].map((i) => sq('seq_result', i));
      if (fx & FX.WRITE) writeClipNotes(false);
      if (fx & FX.CLOSE_MENU) closeMenu();
      if (fx & FX.COMMIT) commitEdit();
      if (fx & FX.KEY || (fx & FX.AUDITION && audible())) host.audition(pitch, vel, secs);
      if (fx & FX.FULL) say(`A clip holds up to ${value} notes`);
      if (fx & FX.MARKS) {
        if (fx & FX.MARKS_FIRST) host.pushUndo();
        const m = host.seqNumsOut(sq('roll_marks_out'));
        for (let k = 0; k < m.length; k += 2) host.setParam(m[k], m[k + 1], false);
      }
      if (fx & FX.HOLD) {
        holdTimer = setTimeout(() => {
          const menu = sq('roll_hold', id);
          if (!menu) return;
          menuGuard = { id, until: Infinity };
          if (menu === MENU_MARK) openMarkMenu();
          else openMenu();
        }, HOLD_MS);
      }
      draw();
    }
    const posOf = (e) => {
      const r = canvas.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    // While a pointer is held, an edit held near a grid edge scrolls the view (roll_edge) once per frame
    function edgeTick() {
      edgeRaf = 0;
      if (!held.size) return;
      const fx = rc('roll_edge');
      if (fx) act(fx & ~FX.HOLD, held.values().next().value);
      edgeRaf = requestAnimationFrame(edgeTick);
    }
    canvas.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      e.preventDefault();
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      clearTimeout(holdTimer);
      held.add(e.pointerId);
      act(rc('roll_down', e.pointerId, ...posOf(e), noteMenu.hidden ? 0 : 1), e.pointerId);
      if (!edgeRaf) edgeRaf = requestAnimationFrame(edgeTick);
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!held.has(e.pointerId)) return;
      e.preventDefault();
      act(rc('roll_move', e.pointerId, ...posOf(e)), e.pointerId);
    });
    const end = (e) => {
      if (!held.delete(e.pointerId)) return;
      clearTimeout(holdTimer);
      if (!held.size && edgeRaf) {
        cancelAnimationFrame(edgeRaf);
        edgeRaf = 0;
      }
      if (menuGuard && menuGuard.id === e.pointerId) menuGuard.until = performance.now() + 150;
      act(rc('roll_up', e.pointerId, ...posOf(e), e.type === 'pointerup' ? 1 : 0), e.pointerId);
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
    canvas.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      if (rc('roll_mark_at', ...posOf(e))) openMarkMenu();
    });
    // Keys on the focused roll map to Rust edit operations (roll_key in crates/wasm/src/roll.rs).
    canvas.addEventListener('keydown', (e) => {
      const mod = e.ctrlKey || e.metaKey;
      const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      let op = -1;
      if (mod && k === 'z') stepHistory(e.shiftKey ? 2 : 1);
      else if (mod && k === 'y') stepHistory(2);
      else if (mod && k === 'a') op = KEY.all;
      else if (mod && k === 'd') op = KEY.duplicate;
      else if (mod || e.altKey) return;
      else if (k === 'Escape') {
        if (noteMenu.hidden) op = KEY.none;
        else closeMenu();
      } else if (k === 'Delete' || k === 'Backspace') {
        if (sq('roll_edit', 0)) commitEdit();
      } else if (k === 'ArrowLeft') op = e.shiftKey ? KEY.shorter : KEY.earlier;
      else if (k === 'ArrowRight') op = e.shiftKey ? KEY.longer : KEY.later;
      else if (k === 'ArrowUp') op = e.shiftKey ? KEY.octUp : KEY.up;
      else if (k === 'ArrowDown') op = e.shiftKey ? KEY.octDown : KEY.down;
      else if (k === '1' || k === '2' || k === '3') setTool(Number(k) - 1);
      else return;
      e.preventDefault();
      e.stopPropagation();
      if (op >= 0) {
        const r = rc('roll_key', op);
        if (r > 1) commitEdit();
      }
      draw();
    });
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        rc('roll_wheel', e.deltaY, e.ctrlKey ? 1 : 0, e.shiftKey ? 1 : 0);
        draw();
      },
      { passive: false }
    );

    return {
      draw,
      closeMenu,
      theme,
      fit: (full) => {
        rc('roll_fit', full ? 1 : 0, coarse());
        draw();
      },
      zoom: (fx, fy) => {
        rc('roll_zoom', fx, fy);
        draw();
      },
      setFold: (on) => {
        rc('roll_fold', on ? 1 : 0, coarse());
        draw();
      },
      setPlayTick: (t) => {
        if (t === playTick) return;
        playTick = t;
        draw();
      },
    };
  })();

  gridSel.addEventListener('change', () => {
    sq('roll_snap', gridSel.selectedIndex);
    roll.draw();
  });
  foldBtn.addEventListener('click', () => {
    const on = !foldBtn.classList.contains('is-active');
    foldBtn.classList.toggle('is-active', on);
    foldBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    roll.setFold(on);
  });
  fitBtn.addEventListener('click', () => roll.fit(true));
  delBtn.addEventListener('click', () => {
    if (sq('roll_edit', 0)) commitEdit();
  });
  clearBtn.addEventListener('click', () => {
    if (sq('roll_edit', 1)) commitEdit();
  });

  // ----- CREATE: MIDI tools, listed and run by the Rust engine (crates/dsp/src/tool_table.rs) -----
  const createEl = seqEl('div', 'sq-create');
  createEl.className = 'sq-insp-page sq-create';
  createEl.hidden = true;
  insp.appendChild(createEl);
  const mtRow1 = seqEl('div', 'sq-mt-row');
  createEl.appendChild(mtRow1);
  const optionList = (sel, names) =>
    names.forEach((n, i) => {
      const o = seqEl('option', '', n);
      o.value = String(i);
      sel.appendChild(o);
    });
  // The one KEY / SCALE: the keyboard's, shared by the keys, the clip and the arp
  mtRow1.appendChild(field('KEY', pSel(SEQ_ID.KB_KEY, NOTE_CLASS_NAMES, 'Key', 'sq-mt-key')));
  mtRow1.appendChild(field('SCALE', pSel(SEQ_ID.KB_SCALE, host.scaleList().map((s) => s.name), 'Scale', 'sq-mt-scale')));
  const toolSel = seqEl('select', 's2-select sq-sel sq-mt-tool');
  toolSel.setAttribute('aria-label', 'MIDI tool');
  let og = null;
  sqText('mt_tools').split('\n').forEach((line) => {
    const [id, group, name] = line.split('\t');
    if (!og || og.label !== group) {
      og = seqEl('optgroup');
      og.label = group;
      toolSel.appendChild(og);
    }
    const o = seqEl('option', '', name);
    o.value = id;
    og.appendChild(o);
  });
  const mtRow2 = seqEl('div', 'sq-mt-row');
  createEl.appendChild(mtRow2);
  mtRow2.appendChild(field('TOOL', toolSel, 'sq-wide'));
  const mtParams = seqEl('div', 'sq-mt-params');
  createEl.appendChild(mtParams);
  const mtRow3 = seqEl('div', 'sq-mt-row sq-mt-actions');
  createEl.appendChild(mtRow3);
  const seedBtn = seqBtn('s2-toggle sq-mt-seed', '', 'Seed: tap to type one');
  const applyBtn = seqBtn('s2-toggle is-green sq-mt-apply', 'APPLY', 'Run the tool');
  const rerollBtn = seqBtn('s2-toggle sq-mt-reroll', 'RE-ROLL', 'Run again with a new seed');
  const keepBtn = seqBtn('s2-toggle is-green sq-mt-keep', 'KEEP', 'Keep the result');
  const revertBtn = seqBtn('s2-toggle sq-mt-revert', 'REVERT', 'Go back to the notes before the tool ran');
  [seedBtn, applyBtn, rerollBtn, keepBtn, revertBtn].forEach((b) => mtRow3.appendChild(b));
  const mtTarget = seqEl('div', 'sq-mt-target');
  createEl.appendChild(mtTarget);

  // Runs the tool as a preview; with `refresh`, only when a preview is already showing.
  function mtRun(refresh) {
    const r = rc('mt_run', refresh ? 1 : 0);
    if (!r) return false;
    const limit = sq('seq_result', 0);
    writeClipNotes(false);
    if (r > 1) say(`Limited to ${limit} notes`);
    syncMt();
    return true;
  }
  function mtKeep() {
    if (!sq('mt_keep')) return;
    syncMt();
    roll.draw();
  }
  function mtRevert() {
    if (!sq('mt_revert')) return;
    writeClipNotes(false);
    syncMt();
  }
  function buildParams() {
    mtParams.innerHTML = '';
    sqText('mt_params').split('\n').filter(Boolean).forEach((line, i) => {
      const [name, ...opts] = line.split('\t');
      let ctl;
      if (opts.length) {
        ctl = seqEl('select', 's2-select sq-sel sq-mt-opt');
        ctl.setAttribute('aria-label', name);
        optionList(ctl, opts);
        ctl.value = String(sq('mt_value', i));
        ctl.addEventListener('change', () => {
          sq('mt_set', i, Number(ctl.value));
          mtRun();
        });
      } else {
        ctl = seqEl('div', 's2-stepper sq-step sq-mt-num');
        const dec = seqBtn('s2-step-btn', '−', `${name} down`);
        const val = seqEl('span', 'sq-step-val sq-mt-val');
        const inc = seqBtn('s2-step-btn', '+', `${name} up`);
        const bump = (d) => (val.textContent = sqText('mt_bump', i, d));
        dec.addEventListener('click', () => (bump(-1), mtRun()));
        inc.addEventListener('click', () => (bump(1), mtRun()));
        ctl.appendChild(dec);
        ctl.appendChild(val);
        ctl.appendChild(inc);
        bump(0);
      }
      mtParams.appendChild(field(name.toUpperCase(), ctl));
    });
  }
  function syncMt() {
    toolSel.value = String(sq('mt_tool', -1));
    seedBtn.textContent = 'SEED ' + sq('mt_seed', 0, 0);
    mtTarget.textContent = sqText('mt_status');
    const preview = !!sq('seq_result', 0);
    keepBtn.disabled = !preview;
    revertBtn.disabled = !preview;
  }
  toolSel.addEventListener('change', () => {
    sq('mt_tool', Number(toolSel.value));
    buildParams();
    if (!mtRun(true)) syncMt();
  });
  seedBtn.addEventListener('click', () => {
    const txt = window.prompt('Seed', String(sq('mt_seed', 0, 0)));
    if (txt != null && sq('mt_seed', 1, host.seqTextIn(txt)) >= 0) mtRun();
  });
  applyBtn.addEventListener('click', () => mtRun());
  rerollBtn.addEventListener('click', () => {
    sq('mt_seed', 2, Math.random());
    mtRun();
  });
  keepBtn.addEventListener('click', mtKeep);
  revertBtn.addEventListener('click', mtRevert);
  function setView(v) {
    const create = v === 'create';
    rollWrap.dataset.view = create ? 'create' : 'edit';
    insp.dataset.page = create ? 'tools' : 'settings';
    createEl.hidden = !create;
    settingsEl.hidden = create;
    [[editViewBtn, !create], [createViewBtn, create]].forEach(([b, on]) => {
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-selected', on ? 'true' : 'false');
    });
    syncDrawer();
    if (!create) mtKeep();
    syncMt();
    roll.closeMenu();
    roll.draw();
  }
  // Where the inspector is a drawer over the roll, the toolbar opens it and Escape or its ✕ closes it.
  let drawer = false;
  function syncDrawer() {
    const page = rollWrap.dataset.view === 'create' ? 'tools' : 'settings';
    clipEl.dataset.insp = drawer ? page : '';
    [[setBtn, 'settings'], [toolsBtn, 'tools']].forEach(([b, k]) => {
      const on = drawer && page === k;
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-expanded', on ? 'true' : 'false');
    });
  }
  function openDrawer(page) {
    const want = page === 'tools' ? 'create' : 'edit';
    const same = drawer && rollWrap.dataset.view === want;
    drawer = !same;
    setView(drawer ? want : 'edit');
    if (drawer) (page === 'tools' ? createViewBtn : editViewBtn).focus({ preventScroll: true });
    requestAnimationFrame(() => roll.draw());
  }
  const closeDrawer = () => {
    if (!drawer) return;
    const back = rollWrap.dataset.view === 'create' ? toolsBtn : setBtn;
    drawer = false;
    setView('edit');
    back.focus({ preventScroll: true });
  };
  setBtn.addEventListener('click', () => openDrawer('settings'));
  toolsBtn.addEventListener('click', () => openDrawer('tools'));
  inspClose.addEventListener('click', closeDrawer);
  insp.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !drawer) return;
    e.stopPropagation();
    closeDrawer();
  });
  inspTabs.setAttribute('role', 'tablist');
  editViewBtn.setAttribute('role', 'tab');
  createViewBtn.setAttribute('role', 'tab');
  editViewBtn.addEventListener('click', () => setView('edit'));
  createViewBtn.addEventListener('click', () => setView('create'));
  rollWrap.dataset.view = 'edit';
  insp.dataset.page = 'settings';
  syncDrawer();

  // Lanes the Rust engine can paint under the notes ("id<TAB>name" per line); the picker stays away while there is one.
  function fillLanes() {
    const lanes = sqText('roll_lanes').split('\n').filter(Boolean).map((l) => l.split('\t'));
    lanesEl.innerHTML = '';
    lanesEl.hidden = lanes.length < 2;
    const cur = sq('roll_lane', -1);
    lanes.forEach(([id, name]) => {
      const b = seqBtn('sq-lane-tab', name.toUpperCase(), `${name} lane`);
      const on = Number(id) === cur;
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', on ? 'true' : 'false');
      b.classList.toggle('is-active', on);
      b.addEventListener('click', () => {
        sq('roll_lane', Number(id));
        fillLanes();
        roll.draw();
      });
      lanesEl.appendChild(b);
    });
  }
  fillLanes();
  sq('mt_seed', 2, Math.random());
  buildParams();
  setTool(sq('roll_tool', -1));
  syncMt();
  // The roll's scale rows and the MIDI tools follow the one KEY / SCALE (the keyboard's).
  const followKey = () => {
    sqSet(SEQ_CLIP, 4, gp(SEQ_ID.KB_KEY));
    sqSet(SEQ_CLIP, 5, gp(SEQ_ID.KB_SCALE));
    mtRun(true);
    roll.draw();
  };
  reg(SEQ_ID.KB_KEY, followKey);
  reg(SEQ_ID.KB_SCALE, followKey);

  function exportMidi() {
    const n = sq('seq_clip_export_midi', gp(PARAM_ID.BPM));
    if (!n) {
      say('The clip is empty');
      return false;
    }
    const count = sq('seq_result', 0);
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([host.seqBytesOut(n)], { type: 'audio/midi' }));
    a.download = sqText('roll_clip_file');
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
    say(`Exported ${count} notes as ${a.download}`);
    return true;
  }
  function importMidi(arrayBuffer, name) {
    const file = new Uint8Array(arrayBuffer);
    const label = new TextEncoder().encode(name || '');
    const both = new Uint8Array(file.length + label.length);
    both.set(file);
    both.set(label, file.length);
    host.seqBytesIn(both);
    const n = sq('seq_clip_import_midi', file.length, label.length);
    if (n < 0) throw new Error(sqText('seq_import_error', n));
    const dropped = sq('seq_result', 2);
    host.pushUndo();
    applySlot(SEQ_CLIP);
    showSlot();
    syncClipBank();
    save();
    say(`Imported ${n} notes` + (dropped ? `, ${dropped} beyond ${SEQ_ID.CLIP_MAX_BARS} bars / ${SEQ_ID.CLIP_NOTES} notes left out` : ''));
  }
  // A MIDI file dropped on the page or picked with the other imports lands in the selected clip
  setAssetHandler('midi', (bytes, name) => importMidi(bytes.buffer, name));
  expBtn.addEventListener('click', exportMidi);
  impBtn.addEventListener('click', () => midiFile.click());
  midiFile.addEventListener('change', () => {
    const f = midiFile.files && midiFile.files[0];
    if (!f) return;
    f.arrayBuffer()
      .then((buf) => importMidi(buf, f.name))
      .catch((err) => say('Could not import: ' + (err && err.message ? err.message : err)));
    midiFile.value = '';
  });

  function launchClip(i) {
    host.ensureRunning().catch(() => {});
    host.clipSlotPlay(i);
  }
  const clipOps = rail.ops;
  op(clipOps, 'RENAME', 'Rename this clip', () => {
    const txt = window.prompt('Clip name', clipTitle());
    if (txt == null) return;
    slotOp(SEQ_CLIP, 0, txt);
    syncClipBank();
    save();
  });
  op(clipOps, 'COPY', 'Copy this clip', () => {
    slotOp(SEQ_CLIP, 1);
    say('Clip copied');
  });
  op(clipOps, 'PASTE', 'Paste the copied clip into this slot', () => {
    if (!slotOp(SEQ_CLIP, 2)) return say('Copy a clip first');
    pushClip(active(SEQ_CLIP), true);
  });
  op(clipOps, 'ERASE', 'Erase this clip', () => {
    slotOp(SEQ_CLIP, 3);
    pushClip(active(SEQ_CLIP), true);
  });

  let libCache = null;
  const clipLibrary = () => {
    if (!libCache) {
      libCache = [];
      const n = sq('seq_clip_lib_count');
      for (let i = 0; i < n; i++) {
        const [group, label] = sqText('seq_clip_lib_entry', i).split('\n');
        libCache.push({ key: 'l:' + i, i, group, label });
      }
    }
    return libCache;
  };
  function fillClipSel() {
    clipSel.innerHTML = '';
    const head0 = seqEl('option', '', clipTitle());
    head0.value = '';
    clipSel.appendChild(head0);
    let group = null;
    let og = null;
    clipLibrary().forEach((it) => {
      if (it.group !== group) {
        group = it.group;
        og = seqEl('optgroup');
        og.label = group === 'User' ? 'User' : `Factory: ${group}`;
        clipSel.appendChild(og);
      }
      const o = seqEl('option', '', it.label);
      o.value = it.key;
      og.appendChild(o);
    });
    const ag = seqEl('optgroup');
    ag.label = 'Clip';
    [['save', 'Save Clip…'], ['delete', 'Delete User Clip…'], ['init', 'Init']].forEach(([v, t]) => {
      const o = seqEl('option', '', t);
      o.value = 'a:' + v;
      ag.appendChild(o);
    });
    clipSel.appendChild(ag);
    clipSel.value = '';
  }
  clipSel.addEventListener('change', () => {
    const v = clipSel.value;
    if (!v) return;
    if (v === 'a:save') {
      const n = window.prompt('Clip name', clipTitle());
      if (n && n.trim() && slotOp(SEQ_CLIP, 4, n.trim())) {
        libCache = null;
        say(`Clip "${clipTitle()}" saved`);
      }
    } else if (v === 'a:delete') {
      if (slotOp(SEQ_CLIP, 5)) {
        libCache = null;
        say('User clip deleted');
      } else {
        say('Load one of your own clips first');
      }
    } else if (v === 'a:init') {
      slotOp(SEQ_CLIP, 3);
      pushClip(active(SEQ_CLIP), true);
    } else {
      const it = clipLibrary().find((x) => x.key === v);
      if (it && sq('seq_clip_lib_load', it.i)) {
        const bpm = sq('seq_result', 0);
        pushClip(active(SEQ_CLIP), true);
        syncMt();
        say(`Loaded ${it.label}` + (bpm ? ` (written at ${bpm} BPM)` : ''));
      }
    }
    syncClipBank();
    save();
  });
  clipBankSel.addEventListener('change', () => {
    bankAction(clipBankSel, SEQ_CLIP, 'Clip');
    syncClipBank();
  });

  // Paints a slot's thumbnail; returns its note count
  const slotColorCache = new WeakMap();
  function drawSlotPreview(cv, slot) {
    const n = sq('roll_preview', slot, cv.width, cv.height);
    const c = cv.getContext('2d');
    if (!c) return n;
    c.clearRect(0, 0, cv.width, cv.height);
    const bars = host.seqNumsOut(3 * n);
    let col = slotColorCache.get(cv);
    if (!col) {
      col = getComputedStyle(cv).color;
      slotColorCache.set(cv, col);
    }
    c.fillStyle = col;
    for (let o = 0; o < bars.length; o += 3) c.fillRect(bars[o], bars[o + 1], bars[o + 2], 3);
    return n;
  }
  function syncClipBank() {
    fillBankSel(clipBankSel, SEQ_CLIP, 'Save Clip Bank…');
    fillClipSel();
    const all = !!sqState(SEQ_CLIP, 2);
    clipEditAll.classList.toggle('is-active', all);
    clipEditAll.setAttribute('aria-pressed', all ? 'true' : 'false');
    const playing = gp(SEQ_ID.CLIP_PLAY) >= 0.5;
    const a = active(SEQ_CLIP);
    const tele = host.getTelemetry();
    slotMask = tele ? tele[TELE.clipSlots] : 0;
    const runs = host.seqNumsOut(sq('seq_rail_playing', SEQ_CLIP, playing ? 1 : 0, slotMask));
    rail.slots.forEach((sl, i) => {
      const name = slotName(SEQ_CLIP, i);
      sl.name.textContent = name || `Clip ${i + 1}`;
      sl.el.classList.toggle('is-unnamed', !name);
      const empty = !drawSlotPreview(sl.prev, i);
      sl.el.classList.toggle('is-empty', empty);
      sl.el.dataset.state = runs[i] > 0 ? 'playing' : empty ? 'empty' : 'loaded';
    });
    rail.mark(a, runs);
    drawRec();
    roll.draw();
  }
  let slotMask = 0;
  reg(SEQ_ID.CLIP_PLAY, syncClipBank);
  reg(SEQ_ID.CLIP_LENGTH, () => roll.draw());
  redrawRoll = () => roll.draw();
  function renderFrame(t) {
    if (!t || t.length <= TELE.clipPos) return;
    const pos = t[TELE.clipPos];
    if (t[TELE.clipSlots] !== slotMask) syncClipBank();
    recEffects(sq('seq_rec_op', REC_OP.SYNC, t[TELE.clipRec]));
    if (root.dataset.mode === 'clip' && uiBox(root).width) {
      roll.setPlayTick(pos >= 0 ? pos : -1);
      // launched and waiting for its quantise point
      const queued = gp(SEQ_ID.CLIP_PLAY) >= 0.5 && !(pos >= 0);
      const sl = rail.slots[active(SEQ_CLIP)];
      if (sl && sl.el.classList.contains('is-queued') !== queued) {
        rail.slots.forEach((x) => x.el.classList.remove('is-queued'));
        sl.el.classList.toggle('is-queued', queued);
        if (queued) sl.el.dataset.state = 'queued';
        else syncClipBank();
      }
    }
  }

  const applyDensity = () => {
    sq('roll_density', coarse());
    roll.theme();
    roll.draw();
  };
  window.addEventListener('resize', applyDensity);
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => roll.draw()).observe(canvas);

  ctx.pushClip = pushClip;
  ctx.syncClipBank = syncClipBank;
  ctx.pullBanks = pullBanks;
  ctx.drawRoll = () => roll.draw();
  ctx.clipRenderFrame = renderFrame;
  ctx.exportMidi = exportMidi;
  ctx.initClip = () => {
    sq('roll_load');
    pullBanks();
    showMode('clip');
    applyDensity();
    roll.fit();
  };
  ctx.onStoreLoaded = () => {
    libCache = null;
    sq('roll_load');
    pullBanks();
    syncMt();
    roll.fit();
  };
}

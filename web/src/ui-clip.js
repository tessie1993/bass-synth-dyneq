// CLIP module of the ARP / CLIP page: clip settings, piano roll, velocity lane and 12 clip slots.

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
import { TELE, PARAM_ID, NOTE_CLASS_NAMES, noteName } from './params.js';

export function mountClipUi(ctx) {
  const {
    engine, root, reg, gp, sq, sqText, sqState, sqSet, active, slotName, slotOp,
    save, say, pSel, withArrows, pCheck, pStep, field, pane, op,
    applySlot, bankAction, fillBankSel, showMode,
  } = ctx;
  // Name of the active clip, or "Clip N" for an unnamed slot.
  const clipTitle = () => sqText('roll_clip_title');

  const clipEl = seqEl('div', 'sq-clip');
  root.appendChild(clipEl);
  const clipMain = seqEl('div', 'sq-clip-main');
  clipEl.appendChild(clipMain);
  const clipSide = seqEl('div', 'sq-clip-side');
  clipMain.appendChild(clipSide);

  const cGlobal = pane('GLOBAL', 'sq-pane-cglobal');
  const clipBankSel = seqEl('select', 's2-select sq-sel sq-bank-sel');
  clipBankSel.setAttribute('aria-label', 'Clip bank');
  cGlobal.body.appendChild(field('BANK', withArrows(clipBankSel), 'sq-wide'));
  const clipEditAll = seqBtn('s2-toggle is-green sq-edit-all', 'EDIT ALL', 'Apply clip setting edits to all 12 clips');
  clipEditAll.addEventListener('click', () => {
    sqSet(SEQ_CLIP, 2, sqState(SEQ_CLIP, 2) ? 0 : 1);
    syncClipBank();
    save();
  });
  cGlobal.body.appendChild(field('EDIT ALL', clipEditAll));
  clipSide.appendChild(cGlobal.el);

  const cSet = pane('CLIP SETTINGS', 'sq-pane-cset');
  const clipSel = seqEl('select', 's2-select sq-sel sq-clip-sel');
  clipSel.setAttribute('aria-label', 'Clip');
  cSet.body.appendChild(field('CLIP', withArrows(clipSel), 'sq-wide'));
  cSet.body.appendChild(field('LENGTH', pStep(SEQ_ID.CLIP_LENGTH, 'Clip length in 16ths')));
  cSet.body.appendChild(field('KB SPAN', pSel(SEQ_ID.CLIP_KB_SPAN, SEQ_KB_SPAN_NAMES, 'Keyboard span')));
  cSet.body.appendChild(field('TRANS', pStep(SEQ_ID.CLIP_TRANS, 'Clip transpose')));
  cSet.body.appendChild(field('MODE', pSel(SEQ_ID.CLIP_MODE, SEQ_CLIP_MODE_NAMES, 'Clip play mode')));
  const timeField = field('TIME', pSel(SEQ_ID.CLIP_TIME, SEQ_CLIP_TIME_NAMES, 'Random slice time'));
  cSet.body.appendChild(timeField);
  reg(SEQ_ID.CLIP_MODE, () => timeField.classList.toggle('is-off', !sq('seq_clip_time_used', gp(SEQ_ID.CLIP_MODE))));
  cSet.body.appendChild(field('RATE', pSel(SEQ_ID.CLIP_RATE, SEQ_CLIP_RATE_NAMES, 'Clip rate')));
  cSet.body.appendChild(field('FEEL', pSel(SEQ_ID.CLIP_FEEL, SEQ_CLIP_FEEL_NAMES, 'Clip rate feel')));
  cSet.body.appendChild(field('LOOP START', pStep(SEQ_ID.CLIP_LOOP_START, 'Loop start in 16ths')));
  cSet.body.appendChild(field('LOOP END', pStep(SEQ_ID.CLIP_LOOP_END, 'Loop end in 16ths')));
  cSet.body.appendChild(field('OFFSET', pStep(SEQ_ID.CLIP_OFFSET, 'Start offset in 16ths')));
  cSet.body.appendChild(field('LAUNCH QUANT', pSel(SEQ_ID.CLIP_LAUNCH_QUANT, SEQ_QUANT_NAMES, 'Clip launch quantise')));
  const cChecks = seqEl('div', 'sq-checks');
  cChecks.appendChild(pCheck(SEQ_ID.CLIP_RETRIG, 'RETRIG', 'is-green'));
  cChecks.appendChild(pCheck(SEQ_ID.CLIP_VELO_TRIG, 'VELO TRIG', 'is-green'));
  cChecks.appendChild(pCheck(SEQ_ID.CLIP_NOTE_GATE, 'NOTE GATE', 'is-green'));
  cSet.body.appendChild(cChecks);
  clipSide.appendChild(cSet.el);

  // piano roll
  const rollWrap = seqEl('div', 'sq-roll-wrap');
  clipMain.appendChild(rollWrap);
  const viewBar = seqEl('div', 'sq-rview');
  rollWrap.appendChild(viewBar);
  const editViewBtn = seqBtn('sq-rview-btn is-active', 'EDIT', 'Note editor');
  const createViewBtn = seqBtn('sq-rview-btn', 'CREATE', 'MIDI tools: chords, patterns, randomisers, transforms');
  viewBar.appendChild(editViewBtn);
  viewBar.appendChild(createViewBtn);
  const undoBtn = seqBtn('s2-toggle sq-undo', 'UNDO', 'Undo the last note edit');
  const redoBtn = seqBtn('s2-toggle sq-redo', 'REDO', 'Redo');
  viewBar.appendChild(undoBtn);
  viewBar.appendChild(redoBtn);
  const countLbl = seqEl('span', 'sq-count');
  viewBar.appendChild(countLbl);

  const rollBar = seqEl('div', 'sq-roll-bar sq-edit-only');
  rollWrap.appendChild(rollBar);
  const toolSeg = seqEl('div', 'sq-seg sq-tools');
  // in the order of the engine's roll tools
  const toolBtns = [['draw', 'DRAW', 'Tap to add a note, drag a note to move it, drag its end to resize'], ['select', 'SELECT', 'Drag a box to select notes, then drag them to move or resize'], ['erase', 'ERASE', 'Tap or swipe over notes to delete them']].map(([k, t, title], i) => {
    const b = seqBtn('sq-seg-btn sq-tool', t, title);
    b.dataset.tool = k;
    b.addEventListener('click', () => setTool(i));
    toolSeg.appendChild(b);
    return b;
  });
  rollBar.appendChild(toolSeg);
  const gridSel = seqEl('select', 's2-select sq-sel sq-grid-sel');
  gridSel.setAttribute('aria-label', 'Snap');
  sqText('roll_snaps').split('\n').forEach((t) => gridSel.appendChild(seqEl('option', '', t)));
  gridSel.selectedIndex = sq('roll_snap', -1);
  rollBar.appendChild(gridSel);
  const delBtn = seqBtn('s2-toggle sq-del', 'DEL', 'Delete the selected notes');
  rollBar.appendChild(delBtn);

  const rollBar2 = seqEl('div', 'sq-roll-bar sq-roll-nav');
  rollWrap.appendChild(rollBar2);
  const zoomBtn = (cls, text, title, fn) => {
    const b = seqBtn('s2-step-btn sq-zoom ' + cls, text, title);
    b.addEventListener('click', fn);
    rollBar2.appendChild(b);
    return b;
  };
  zoomBtn('sq-zx-out', 'H−', 'Zoom out in time', () => roll.zoom(1 / 1.5, 1));
  zoomBtn('sq-zx-in', 'H+', 'Zoom in in time', () => roll.zoom(1.5, 1));
  zoomBtn('sq-zy-out', 'V−', 'Smaller rows', () => roll.zoom(1, 1 / 1.25));
  zoomBtn('sq-zy-in', 'V+', 'Taller rows', () => roll.zoom(1, 1.25));
  const fitBtn = seqBtn('s2-toggle sq-fit', 'FIT', 'Show the whole clip and its notes');
  rollBar2.appendChild(fitBtn);
  const foldBtn = seqBtn('s2-toggle is-green sq-fold', 'FOLD', 'Show only the notes in use');
  rollBar2.appendChild(foldBtn);
  const clearBtn = seqBtn('s2-toggle sq-clear', 'CLEAR', 'Erase all notes of this clip');
  rollBar2.appendChild(clearBtn);
  const impBtn = seqBtn('s2-toggle sq-midi-in', 'IMPORT MIDI', 'Load a .mid file into this clip');
  const expBtn = seqBtn('s2-toggle sq-midi-out', 'EXPORT MIDI', 'Save this clip as a .mid file');
  rollBar2.appendChild(impBtn);
  rollBar2.appendChild(expBtn);
  const midiFile = seqEl('input');
  midiFile.type = 'file';
  midiFile.accept = '.mid,.midi,audio/midi';
  midiFile.style.display = 'none';
  midiFile.className = 'sq-midi-file';
  rollWrap.appendChild(midiFile);
  const canvasBox = seqEl('div', 'sq-roll-box');
  rollWrap.appendChild(canvasBox);
  const canvas = seqEl('canvas', 'sq-roll');
  canvas.style.touchAction = 'none';
  canvas.setAttribute('role', 'application');
  canvas.setAttribute('aria-label', 'Clip piano roll');
  canvasBox.appendChild(canvas);
  const noteMenu = seqEl('div', 'sq-note-menu');
  noteMenu.hidden = true;
  canvasBox.appendChild(noteMenu);

  const coarse = () => (window.matchMedia && window.matchMedia('(pointer: coarse)').matches ? 1 : 0);
  // A piano-roll call (crates/wasm/src/roll.rs) with the canvas size and clip length up to date.
  const rc = (fn, ...args) => {
    const r = canvas.getBoundingClientRect();
    sq('roll_size', r.width, r.height, gp(SEQ_ID.CLIP_LENGTH));
    return sq(fn, ...args);
  };

  // The engine's roll holds the notes being edited; this writes them to the slot and its note parameters.
  function writeClipNotes(undo) {
    if (undo) engine.pushUndo();
    engine.seqApply('seq_apply_notes', sq('roll_notes_out'));
    syncClipBank();
    save();
  }
  function showSlot() {
    sq('roll_load');
    rc('roll_fit', 0, coarse());
  }
  function pushClip(i, undo) {
    if (undo) engine.pushUndo();
    sq('seq_select', SEQ_CLIP, i);
    applySlot(SEQ_CLIP);
    showSlot();
    syncClipBank();
    save();
  }
  function pullBanks() {
    if (engine.seqPull()) {
      if (sq('roll_pulled')) rc('roll_fit', 0, coarse());
      save();
    }
    if (ctx.syncArpBank) ctx.syncArpBank();
    syncClipBank();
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

  // ----- piano roll canvas: the engine keeps notes, view and gestures; this paints and forwards pointers -----
  const roll = (() => {
    // What a pointer call asks for (FX_* in crates/dsp/src/roll.rs).
    const FX = { COMMIT: 1, WRITE: 2, AUDITION: 4, KEY: 8, FULL: 16, LEN: 32, LEN_FIRST: 64, HOLD: 128, CLOSE_MENU: 256 };
    const HOLD_MS = 500;
    const held = new Set();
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

    function draw() {
      if (!canvas.isConnected || canvas.clientWidth === 0) return;
      const v = engine.seqNumsOut(rc('roll_view', playTick));
      if (v.length < 20) return;
      countLbl.textContent = engine.seqText(sq('seq_result', 0));
      const [w, h, keysW, rulerH, velH, rh, xEnd, playX, nRows, nLines, nLabels, nNotes, nVel, hasBox, bx, by, bw, bh, , nSel] = v;
      delBtn.disabled = !nSel;
      undoBtn.disabled = !sqState(SEQ_CLIP, 6);
      redoBtn.disabled = !sqState(SEQ_CLIP, 7);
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
      c.fillStyle = '#18242c';
      c.fillRect(0, 0, w, h);
      let o = 20;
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
          c.fillStyle = '#141d23';
          c.fillRect(0, y, w, rh);
          continue;
        }
        const black = f & 1;
        c.fillStyle = f & 2 ? '#151f26' : black ? '#1b2a33' : '#22343e';
        c.fillRect(keysW, y, gw, rh);
        c.fillStyle = 'rgba(0,0,0,0.28)';
        c.fillRect(keysW, y + rh - 1, gw, 1);
        c.fillStyle = black ? '#1a2229' : '#c3d5df';
        c.fillRect(0, y, keysW - 1, rh - 1);
        if (f & 4) {
          c.fillStyle = black ? '#9fb2bd' : '#1a2229';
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
        c.strokeStyle = kind === 2 ? 'rgba(210,235,245,0.4)' : kind ? 'rgba(210,235,245,0.22)' : 'rgba(210,235,245,0.08)';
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
      c.fillStyle = '#131b21';
      c.fillRect(0, 0, w, rulerH);
      c.fillStyle = '#9fb6c2';
      c.font = '10px sans-serif';
      c.textBaseline = 'alphabetic';
      for (let i = 0; i < nLabels; i++, o += 3) c.fillText(v[o + 2] ? `${v[o + 1]}.${v[o + 2]}` : String(v[o + 1]), v[o], 15);
      c.fillStyle = '#3ecfa0';
      c.beginPath();
      c.moveTo(xEnd, 3);
      c.lineTo(xEnd - 10, 3);
      c.lineTo(xEnd, 16);
      c.closePath();
      c.fill();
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
        c.fillStyle = on ? '#f2a33a' : '#2fc7a3';
        if (!muted) c.fillRect(x, y + 1, wN, rh - 2);
        c.globalAlpha = 1;
        c.strokeStyle = muted ? '#7f8e97' : on ? '#ffd9a0' : '#8ff0d6';
        c.lineWidth = on ? 2 : 1;
        c.strokeRect(x + 0.5, y + 1.5, wN - 1, rh - 3);
        c.lineWidth = 1;
        if (on) {
          c.fillStyle = '#ffd9a0';
          const hx = x + wN - 5;
          c.fillRect(hx, y + 4, 2, rh - 8);
          c.fillRect(hx + 3, y + 4, 2, rh - 8);
        }
        if (f & 4) {
          c.fillStyle = '#0c1a17';
          c.fillText(noteName(v[o + 3]), x + 3, y + rh / 2 + 0.5);
        }
      }
      if (hasBox) {
        c.fillStyle = 'rgba(242,163,58,0.15)';
        c.strokeStyle = '#f2a33a';
        c.fillRect(bx, by, bw, bh);
        c.strokeRect(bx + 0.5, by + 0.5, bw, bh);
      }
      c.restore();
      // velocity lane: [x, height, stem width, selected]
      const vy = h - velH;
      c.fillStyle = '#131b21';
      c.fillRect(0, vy, w, velH);
      c.fillStyle = '#9fb6c2';
      c.fillText('VEL', 6, vy + 14);
      c.strokeStyle = 'rgba(210,235,245,0.2)';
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
        c.strokeStyle = v[o + 3] ? '#f2a33a' : '#2fc7a3';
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
        c.strokeStyle = '#eefdff';
        c.beginPath();
        c.moveTo(playX, 0);
        c.lineTo(playX, h);
        c.stroke();
      }
    }

    function openMenu() {
      const info = () => engine.seqNumsOut(rc('roll_menu_info'));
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
    function closeMenu() {
      if (noteMenu.hidden) return;
      noteMenu.hidden = true;
      if (sq('roll_menu_close')) commitEdit();
      draw();
    }

    const audible = () => {
      const st = engine.getStatus ? engine.getStatus() : null;
      return gp(SEQ_ID.CLIP_PLAY) < 0.5 && gp(SEQ_ID.CLIP_KB_SPAN) < 0.5 && !!(st && st.running);
    };
    // Carries out what the roll asks for after a pointer call.
    function act(fx, id) {
      const [pitch, value, vel, secs] = [0, 1, 2, 3].map((i) => sq('seq_result', i));
      if (fx & FX.WRITE) writeClipNotes(false);
      if (fx & FX.CLOSE_MENU) closeMenu();
      if (fx & FX.COMMIT) commitEdit();
      if (fx & FX.KEY || (fx & FX.AUDITION && audible())) engine.audition(pitch, vel, secs);
      if (fx & FX.FULL) say(`A clip holds up to ${value} notes`);
      if (fx & FX.LEN) {
        if (fx & FX.LEN_FIRST) engine.pushUndo();
        engine.setParam(SEQ_ID.CLIP_LENGTH, value, false);
      }
      if (fx & FX.HOLD) {
        holdTimer = setTimeout(() => {
          if (!sq('roll_hold', id)) return;
          menuGuard = { id, until: Infinity };
          openMenu();
        }, HOLD_MS);
      }
      draw();
    }
    const posOf = (e) => {
      const r = canvas.getBoundingClientRect();
      return [e.clientX - r.left, e.clientY - r.top];
    };
    canvas.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      e.preventDefault();
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      clearTimeout(holdTimer);
      held.add(e.pointerId);
      act(rc('roll_down', e.pointerId, ...posOf(e), noteMenu.hidden ? 0 : 1), e.pointerId);
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!held.has(e.pointerId)) return;
      e.preventDefault();
      act(rc('roll_move', e.pointerId, ...posOf(e)), e.pointerId);
    });
    const end = (e) => {
      if (!held.delete(e.pointerId)) return;
      clearTimeout(holdTimer);
      if (menuGuard && menuGuard.id === e.pointerId) menuGuard.until = performance.now() + 150;
      act(rc('roll_up', e.pointerId, ...posOf(e), e.type === 'pointerup' ? 1 : 0), e.pointerId);
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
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

  // ----- CREATE: MIDI tools, listed and run by the engine (crates/dsp/src/tool_table.rs) -----
  const createEl = seqEl('div', 'sq-create');
  createEl.hidden = true;
  rollWrap.insertBefore(createEl, rollBar);
  const mtRow1 = seqEl('div', 'sq-mt-row');
  createEl.appendChild(mtRow1);
  const optionList = (sel, names) =>
    names.forEach((n, i) => {
      const o = seqEl('option', '', n);
      o.value = String(i);
      sel.appendChild(o);
    });
  const keySel = seqEl('select', 's2-select sq-sel sq-mt-key');
  keySel.setAttribute('aria-label', 'Key');
  optionList(keySel, NOTE_CLASS_NAMES);
  const scaleSel = seqEl('select', 's2-select sq-sel sq-mt-scale');
  scaleSel.setAttribute('aria-label', 'Scale');
  optionList(scaleSel, engine.scaleList().map((s) => s.name));
  mtRow1.appendChild(field('KEY', keySel));
  mtRow1.appendChild(field('SCALE', scaleSel));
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
    keySel.value = String(sqState(SEQ_CLIP, 4));
    scaleSel.value = String(sqState(SEQ_CLIP, 5));
    toolSel.value = String(sq('mt_tool', -1));
    seedBtn.textContent = 'SEED ' + sq('mt_seed', 0, 0);
    mtTarget.textContent = sqText('mt_status');
    const preview = !!sq('seq_result', 0);
    keepBtn.disabled = !preview;
    revertBtn.disabled = !preview;
  }
  const setKey = (which, sel) => () => {
    sqSet(SEQ_CLIP, which, Number(sel.value));
    save();
    mtRun(true);
    roll.draw();
  };
  keySel.addEventListener('change', setKey(4, keySel));
  scaleSel.addEventListener('change', setKey(5, scaleSel));
  toolSel.addEventListener('change', () => {
    sq('mt_tool', Number(toolSel.value));
    buildParams();
    if (!mtRun(true)) syncMt();
  });
  seedBtn.addEventListener('click', () => {
    const txt = window.prompt('Seed', String(sq('mt_seed', 0, 0)));
    if (txt != null && sq('mt_seed', 1, engine.seqTextIn(txt)) >= 0) mtRun();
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
    createEl.hidden = !create;
    rollBar.hidden = create;
    editViewBtn.classList.toggle('is-active', !create);
    createViewBtn.classList.toggle('is-active', create);
    if (!create) mtKeep();
    syncMt();
    roll.closeMenu();
    roll.draw();
  }
  editViewBtn.addEventListener('click', () => setView('edit'));
  createViewBtn.addEventListener('click', () => setView('create'));
  sq('mt_seed', 2, Math.random());
  buildParams();
  setTool(sq('roll_tool', -1));
  syncMt();

  function exportMidi() {
    const n = sq('seq_clip_export_midi', gp(PARAM_ID.BPM));
    if (!n) {
      say('The clip is empty');
      return false;
    }
    const count = sq('seq_result', 0);
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([engine.seqBytesOut(n)], { type: 'audio/midi' }));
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
    engine.seqBytesIn(both);
    const n = sq('seq_clip_import_midi', file.length, label.length);
    if (n < 0) throw new Error(sqText('seq_import_error', n));
    const dropped = sq('seq_result', 2);
    engine.pushUndo();
    applySlot(SEQ_CLIP);
    showSlot();
    syncClipBank();
    save();
    say(`Imported ${n} notes` + (dropped ? `, ${dropped} beyond 4 bars / ${SEQ_ID.CLIP_NOTES} notes left out` : ''));
  }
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

  // clip slots
  const clipSlotsEl = seqEl('div', 'sq-slots sq-clip-slots');
  clipEl.appendChild(clipSlotsEl);
  const clipSlotEls = [];
  for (let i = 0; i < SEQ_ID.SLOTS; i++) {
    const s = seqEl('div', 'sq-slot');
    const pick = seqBtn('sq-slot-main', '', `Clip slot ${i + 1}`);
    const name = seqEl('span', 'sq-slot-name');
    const prev = seqEl('canvas', 'sq-slot-prev');
    prev.width = 96;
    prev.height = 28;
    pick.appendChild(name);
    pick.appendChild(prev);
    const play = seqBtn('sq-slot-play', '▶', `Play clip slot ${i + 1}`);
    pick.addEventListener('click', () => {
      if (i !== active(SEQ_CLIP)) pushClip(i, true);
    });
    play.addEventListener('click', () => launchClip(i));
    s.appendChild(pick);
    s.appendChild(play);
    clipSlotsEl.appendChild(s);
    clipSlotEls.push({ el: s, name, prev, play });
  }
  function launchClip(i) {
    engine.ensureRunning().catch(() => {});
    const playing = gp(SEQ_ID.CLIP_PLAY) >= 0.5;
    if (playing && i === active(SEQ_CLIP)) {
      engine.setParam(SEQ_ID.CLIP_PLAY, 0, true);
      return;
    }
    if (i !== active(SEQ_CLIP)) pushClip(i, true);
    if (gp(SEQ_ID.CLIP_ON) < 0.5) engine.setParam(SEQ_ID.CLIP_ON, 1, false);
    if (!playing) engine.setParam(SEQ_ID.CLIP_PLAY, 1, false);
  }
  const clipOps = seqEl('div', 'sq-ops');
  clipEl.appendChild(clipOps);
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
  clipOps.appendChild(seqEl('span', 'sq-hint', 'DRAW: tap to add, drag a note to move, drag its end to resize, hold a note for its menu. SELECT: drag a box. Two fingers: pinch to zoom, drag to scroll. Drag the ruler to set the length.'));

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

  function drawSlotPreview(cv, slot) {
    const c = cv.getContext('2d');
    if (!c) return;
    c.clearRect(0, 0, cv.width, cv.height);
    const bars = engine.seqNumsOut(3 * sq('roll_preview', slot, cv.width, cv.height));
    c.fillStyle = '#2fc7a3';
    for (let o = 0; o < bars.length; o += 3) c.fillRect(bars[o], bars[o + 1], bars[o + 2], 3);
  }
  function syncClipBank() {
    fillBankSel(clipBankSel, SEQ_CLIP, 'Save Clip Bank…');
    fillClipSel();
    const all = !!sqState(SEQ_CLIP, 2);
    clipEditAll.classList.toggle('is-active', all);
    clipEditAll.setAttribute('aria-pressed', all ? 'true' : 'false');
    const playing = gp(SEQ_ID.CLIP_PLAY) >= 0.5;
    const a = active(SEQ_CLIP);
    clipSlotEls.forEach((el, i) => {
      el.name.textContent = slotName(SEQ_CLIP, i) || String(i + 1);
      el.el.classList.toggle('is-active', i === a);
      el.el.classList.toggle('is-playing', playing && i === a);
      el.play.textContent = playing && i === a ? '■' : '▶';
      drawSlotPreview(el.prev, i);
    });
    roll.draw();
  }
  reg(SEQ_ID.CLIP_PLAY, syncClipBank);
  reg(SEQ_ID.CLIP_LENGTH, () => roll.draw());
  function renderFrame(t) {
    if (!t || t.length <= TELE.clipPos) return;
    const pos = t[TELE.clipPos];
    if (root.dataset.mode === 'clip' && root.offsetParent !== null) {
      roll.setPlayTick(pos >= 0 ? pos : -1);
    }
  }

  const applyDensity = () => {
    sq('roll_density', coarse());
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

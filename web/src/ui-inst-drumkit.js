// DRUM KIT device view: pad grid with banks, pad editor, kit page with returns and macros.
import { mountWarpPanel } from './ui-warp.js';
import { openSheet } from './ui-shell.js';
import { openDawLibrarySheet } from './daw-library.js';
import {
  INST_PAD,
  INST_LAYER,
  INST_KIT,
  INST_HOLD_INF,
  INST_PAD_FLT,
  INST_PAD_FX,
  INST_PAD_MOD,
  INST_PAD_COLORS,
  INST_KIT_LAYERS,
  INST_KIT_BANK_FIELD,
  INST_KIT_PAD_FIELD,
  INST_MACRO_TARGETS,
  instMacroSpec,
  instNewPad,
  instNewLayer,
  instPadUsed,
  instPadName,
  instUsedPads,
  instNoteName,
  instState,
  instApplyMacros,
} from './daw-inst.js';
import { icEl, icBtn, icToggle, icSeg, icSelect, icSlider, icMenu, icFmt, icFitCanvas, icWaveColumns, icDrawWave, icEnvGraph } from './ui-inst-common.js';

const _IKIT_WAVE_H = 96;
const _IKIT_XY_H = 150;

// ctx: { engine, lib, E, track, dirty(), say(text), reopen(opts), loadKit(track, item), saveKit(track, name), refresh() }
export function openInstDrumKitSheet(ctx, opts = {}) {
  const { engine, lib, E, track } = ctx;
  const kit = track.inst.kit;
  const eid = track.eid;
  let alive = true;
  let page = opts.page || 'pads';
  let layerSel = 0;
  let tapMode = 0;
  let pending = null;
  let mapping = -1;
  const wake = () => {
    if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
  };
  const bankBase = () => kit.bank * 16;
  const padOf = (note, make) => {
    if (!kit.pads[note] && make) kit.pads[note] = instNewPad(note);
    return kit.pads[note] || null;
  };
  const layerOf = (pad) => (pad && pad.layers[Math.min(layerSel, pad.layers.length - 1)]) || null;

  const root = icEl('div', 'inst-root inst-kit');
  root.dataset.track = String(eid);
  const banner = icEl('div', 'inst-banner');
  banner.hidden = true;
  const bannerTxt = icEl('span');
  banner.append(bannerTxt, icBtn('DONE', 'ikit-banner-done', () => {
    pending = null;
    mapping = -1;
    paintBanner();
    renderPage();
  }));
  const banks = icEl('div', 'ikit-banks');
  banks.setAttribute('role', 'radiogroup');
  banks.setAttribute('aria-label', 'Pad bank');
  const modeRow = icEl('div', 'inst-row');
  const tapSeg = icSeg(['PLAY', 'MUTE', 'SOLO'], 0, (v) => (tapMode = v), 'ikit-tapmode', 'What a pad tap does');
  modeRow.append(icEl('span', 'inst-lbl', 'TAP'), tapSeg, icBtn('DUP PAD', 'ikit-dup', () => dupPad(kit.sel), 'Duplicate the selected pad onto the next empty pad'));
  const grid = icEl('div', 'ikit-grid');
  const pageSeg = icSeg(['PADS', 'PAD', 'KIT'], ['pads', 'pad', 'kit'].indexOf(page), (v) => {
    page = ['pads', 'pad', 'kit'][v];
    renderPage();
  }, 'ikit-page', 'Kit page');
  const body = icEl('div', 'ikit-body');
  root.append(banner, banks, modeRow, grid, pageSeg, body);

  function paintBanner() {
    banner.hidden = !pending && mapping < 0;
    if (pending) bannerTxt.textContent = (pending.op === 'copy' ? 'COPY ' : 'SWAP ') + instNoteName(pending.from) + ': tap the other pad';
    else if (mapping >= 0) bannerTxt.textContent = 'MAP ' + kit.macros[mapping].name + ': tap a parameter name on the PAD or KIT page';
    root.classList.toggle('is-mapping', mapping >= 0);
  }

  // ---------- model + engine edits ----------
  const setPad = (note, key, v) => {
    padOf(note, true)[key] = v;
    E.padSet(eid, note, key, v);
    ctx.dirty();
  };
  const setLayer = (note, li, key, v) => {
    const pad = padOf(note, true);
    if (!pad.layers[li]) return;
    pad.layers[li][key] = v;
    E.layerSet(eid, note, li, key, v);
  };

  async function assign(note, li, it) {
    const pad = padOf(note, true);
    li = Math.min(li, pad.layers.length, INST_KIT_LAYERS - 1);
    const id = await lib.poolId(it.ref).catch(() => -1);
    if (id < 0) return ctx.say('That sample could not be loaded.');
    if (!pad.layers[li]) pad.layers[li] = instNewLayer(it.ref, it.name);
    else Object.assign(pad.layers[li], { ref: it.ref, name: it.name });
    if (li === 0 && !pad.userNamed) pad.name = it.name;
    await E.layerSample(eid, note, li, id);
    E.padName(eid, note, pad.name);
    E.padColor(eid, note, pad.color);
    waveCache.delete(it.ref);
    ctx.dirty();
  }

  function pickSample(note, li) {
    alive = false;
    handle.close();
    openDawLibrarySheet(lib, {
      tab: 'sample',
      only: ['sample'],
      pickLabel: 'ASSIGN',
      pick: async (it) => {
        await assign(note, li, it);
        kit.sel = note;
        ctx.reopen({ page: 'pad' });
      },
    });
  }

  function fillFrom(note) {
    alive = false;
    handle.close();
    openDawLibrarySheet(lib, {
      tab: 'sample',
      only: ['sample'],
      multi: true,
      pickLabel: 'FILL PADS',
      pickMany: async (items) => {
        const fit = items.slice(0, 128 - note);
        const ids = [];
        for (const it of fit) ids.push(await lib.poolId(it.ref).catch(() => -1));
        await E.padFill(eid, note, ids);
        fit.forEach((it, i) => {
          const pad = instNewPad(note + i);
          pad.name = it.name;
          pad.layers = [instNewLayer(it.ref, it.name)];
          kit.pads[note + i] = pad;
          E.padName(eid, note + i, pad.name);
          E.padColor(eid, note + i, pad.color);
        });
        ctx.dirty();
        ctx.say(fit.length + ' pads filled from ' + instNoteName(note) + '.');
        ctx.reopen({ page: 'pads' });
      },
    });
  }

  function clearPad(note) {
    delete kit.pads[note];
    E.padClear(eid, note);
    ctx.dirty();
    renderAll();
  }

  function finishPending(note) {
    const { op, from } = pending;
    pending = null;
    paintBanner();
    if (note === from) return;
    if (op === 'copy') {
      if (kit.pads[from]) kit.pads[note] = JSON.parse(JSON.stringify(kit.pads[from]));
      else delete kit.pads[note];
      E.padCopy(eid, from, note);
    } else {
      const a = kit.pads[from];
      const b = kit.pads[note];
      if (b) kit.pads[from] = b;
      else delete kit.pads[from];
      if (a) kit.pads[note] = a;
      else delete kit.pads[note];
      E.padSwap(eid, from, note);
    }
    kit.sel = note;
    ctx.dirty();
    renderAll();
  }

  // Copies a pad onto the next empty pad above it and selects the copy.
  function dupPad(from) {
    if (!instPadUsed(kit.pads[from])) return ctx.say('The pad is empty.');
    let to = -1;
    for (let k = 1; k < 128 && to < 0; k++) {
      const n = (from + k) % 128;
      if (!instPadUsed(kit.pads[n])) to = n;
    }
    if (to < 0) return ctx.say('Every pad is in use.');
    kit.pads[to] = JSON.parse(JSON.stringify(kit.pads[from]));
    E.padCopy(eid, from, to);
    kit.sel = to;
    kit.bank = Math.floor(to / 16) % 8;
    E.kitSetRaw(eid, INST_KIT_PAD_FIELD, to);
    E.kitSetRaw(eid, INST_KIT_BANK_FIELD, kit.bank);
    ctx.dirty();
    ctx.say('Pad copied to ' + instNoteName(to) + '.');
    renderAll();
  }

  function padMenu(note) {
    const pad = padOf(note, false);
    const used = instPadUsed(pad);
    const extra = icEl('div', 'ikit-menu-extra');
    const sw = icEl('div', 'inst-swatches');
    INST_PAD_COLORS.forEach((c) => {
      const b = icBtn('', 'inst-swatch' + (pad && pad.color === c ? ' is-active' : ''), () => {
        padOf(note, true).color = c;
        E.padColor(eid, note, c);
        ctx.dirty();
        [...sw.children].forEach((x) => x.classList.toggle('is-active', x === b));
        renderGrid();
      }, 'Colour ' + c);
      b.style.background = c;
      sw.appendChild(b);
    });
    const chokeSel = icSelect(Array.from({ length: 17 }, (_, g) => [g ? 'CHOKE GROUP ' + g : 'NO CHOKE GROUP', g]), pad ? pad.choke : 0, (v) => setPad(note, 'choke', v), 'ikit-choke', 'Choke group');
    const playSel = icSelect(Array.from({ length: 128 }, (_, n) => ['PLAYS ' + instNoteName(n) + (n === 60 ? ' (original)' : ''), n]), pad ? pad.playNote : 60, (v) => setPad(note, 'playNote', v), 'ikit-playnote', 'Play note');
    extra.append(sw, chokeSel, playSel);
    icMenu(
      root,
      'PAD ' + instNoteName(note) + (used ? ' · ' + instPadName(kit, note) : ' · empty'),
      [
        ['ASSIGN SAMPLE…', 'ikit-m-assign', () => pickSample(note, 0)],
        used && pad.layers.length < INST_KIT_LAYERS ? ['ADD LAYER…', 'ikit-m-layer', () => pickSample(note, pad.layers.length)] : null,
        ['FILL PADS FROM HERE…', 'ikit-m-fill', () => fillFrom(note)],
        used
          ? ['RENAME', 'ikit-m-rename', () => {
              const nm = window.prompt('Pad name', instPadName(kit, note));
              if (!nm) return;
              pad.name = nm.trim();
              pad.userNamed = true;
              E.padName(eid, note, pad.name);
              ctx.dirty();
              renderAll();
            }]
          : null,
        used ? ['DUPLICATE', 'ikit-m-dup', () => dupPad(note)] : null,
        used ? ['COPY TO…', 'ikit-m-copy', () => ((pending = { op: 'copy', from: note }), paintBanner())] : null,
        ['SWAP WITH…', 'ikit-m-swap', () => ((pending = { op: 'swap', from: note }), paintBanner())],
        used ? ['EDIT', 'ikit-m-edit', () => selectPad(note, 'pad')] : null,
        used ? ['CLEAR', 'ikit-m-clear', () => clearPad(note), true] : null,
      ],
      extra
    );
  }

  function selectPad(note, toPage) {
    kit.sel = note;
    layerSel = 0;
    E.kitSetRaw(eid, INST_KIT_PAD_FIELD, note);
    if (toPage) {
      page = toPage;
      pageSeg.setValue(['pads', 'pad', 'kit'].indexOf(page));
    }
    renderGrid();
    renderPage();
  }

  // ---------- banks + grid ----------
  function renderBanks() {
    banks.innerHTML = '';
    for (let b = 0; b < 8; b++) {
      const cell = icBtn('', 'ikit-bank' + (b === kit.bank ? ' is-active' : ''), () => {
        kit.bank = b;
        E.kitSetRaw(eid, INST_KIT_BANK_FIELD, b);
        ctx.dirty();
        renderBanks();
        renderGrid();
      }, 'Bank ' + instNoteName(b * 16) + ' to ' + instNoteName(b * 16 + 15));
      cell.dataset.bank = String(b);
      cell.setAttribute('role', 'radio');
      cell.setAttribute('aria-checked', String(b === kit.bank));
      const dots = icEl('span', 'ikit-bank-dots');
      for (let row = 3; row >= 0; row--) {
        for (let col = 0; col < 4; col++) {
          const n = b * 16 + row * 4 + col;
          const d = icEl('i');
          if (instPadUsed(kit.pads[n])) {
            d.className = 'is-used';
            d.style.background = kit.pads[n].color;
          }
          dots.appendChild(d);
        }
      }
      cell.append(dots, icEl('span', 'ikit-bank-name', instNoteName(b * 16)));
      banks.appendChild(cell);
    }
  }

  const padEls = new Map();
  function renderGrid() {
    grid.innerHTML = '';
    padEls.clear();
    const anySolo = Object.values(kit.pads).some((p) => p && p.solo);
    for (let row = 3; row >= 0; row--) {
      for (let col = 0; col < 4; col++) {
        const note = bankBase() + row * 4 + col;
        const pad = kit.pads[note];
        const used = instPadUsed(pad);
        const b = icEl('button', 'ikit-pad' + (used ? ' has-sample' : '') + (note === kit.sel ? ' is-selected' : '') + (pad && pad.mute ? ' is-muted' : '') + (pad && pad.solo ? ' is-solo' : '') + (anySolo && !(pad && pad.solo) ? ' is-dimmed' : ''));
        b.type = 'button';
        b.dataset.note = String(note);
        b.style.touchAction = 'none';
        if (used) b.style.setProperty('--pad', pad.color);
        b.setAttribute('aria-label', 'Pad ' + instNoteName(note) + (used ? ' ' + instPadName(kit, note) : ' empty'));
        const flags = (pad && pad.mute ? 'M ' : '') + (pad && pad.solo ? 'S ' : '') + (pad && pad.choke ? '⛓' + pad.choke : '');
        b.append(icEl('span', 'ikit-pad-note', instNoteName(note)), icEl('span', 'ikit-pad-flags', flags), icEl('span', 'ikit-pad-name', used ? instPadName(kit, note) : ''), icEl('i', 'ikit-pad-light'));
        bindPad(b, note);
        padEls.set(note, b);
        grid.appendChild(b);
      }
    }
  }

  function bindPad(b, note) {
    let timer = 0;
    let st = null;
    b.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      try {
        b.setPointerCapture(e.pointerId);
      } catch (_) {}
      st = { long: false, played: false, id: e.pointerId };
      if (pending) return;
      if (tapMode === 0) {
        const r = b.getBoundingClientRect();
        const vel = Math.max(0.15, Math.min(1, 1 - (e.clientY - r.top) / Math.max(1, r.height) * 0.85));
        wake();
        E.inputNoteTrack(eid, note, vel);
        st.played = true;
        b.classList.add('is-hit');
        kick();
      }
      clearTimeout(timer);
      timer = setTimeout(() => {
        if (!st) return;
        st.long = true;
        if (navigator.vibrate) navigator.vibrate(10);
        padMenu(note);
      }, 520);
    });
    const end = (e) => {
      if (!st || e.pointerId !== st.id) return;
      clearTimeout(timer);
      const s0 = st;
      st = null;
      b.classList.remove('is-hit');
      if (s0.played) E.inputNoteTrack(eid, note, 0);
      if (s0.long || e.type !== 'pointerup') return;
      if (pending) return finishPending(note);
      if (tapMode === 1 || tapMode === 2) {
        const key = tapMode === 1 ? 'mute' : 'solo';
        const pad = padOf(note, false);
        if (!pad) return;
        setPad(note, key, pad[key] ? 0 : 1);
        renderGrid();
        if (page === 'pad') renderPage();
        return;
      }
      if (note !== kit.sel) selectPad(note);
    };
    b.addEventListener('pointerup', end);
    b.addEventListener('pointercancel', end);
    b.addEventListener('contextmenu', (e) => e.preventDefault());
  }

  // ---------- pad lights ----------
  let raf = 0;
  let idle = 0;
  let busy = false;
  async function frame() {
    raf = 0;
    if (!alive || !root.isConnected) return;
    if (!busy) {
      busy = true;
      const st = await E.state(eid).catch(() => null);
      busy = false;
      let any = false;
      if (st && alive) {
        padEls.forEach((el, note) => {
          const v = instState.padLevel(st, note);
          if (v > 0.001) any = true;
          el.style.setProperty('--lvl', String(Math.min(1, v)));
        });
        banks.querySelectorAll('.ikit-bank').forEach((c, bi) => {
          let on = false;
          for (let n = bi * 16; n < bi * 16 + 16 && !on; n++) on = instState.padLevel(st, n) > 0.02;
          c.classList.toggle('is-sounding', on);
        });
      }
      idle = any ? 0 : idle + 1;
    }
    if (idle < 60) run();
  }
  function run() {
    if (!raf && alive) raf = requestAnimationFrame(frame);
  }
  function kick() {
    idle = 0;
    run();
  }
  const poll = setInterval(() => {
    if (idle < 60) return;
    idle = 59;
    run();
  }, 400);

  // ---------- pad editor ----------
  const waveCache = new Map();
  const mapRow = (row, scope, key) => {
    if (!INST_MACRO_TARGETS.some((t) => t[0] === scope && t[1] === key)) return row;
    row.classList.add('is-mappable');
    row.querySelector('.inst-field-name').addEventListener('click', (e) => {
      if (mapping < 0) return;
      e.preventDefault();
      const sp = instMacroSpec(scope, key);
      const m = { scope, pad: kit.sel, layer: layerSel, key, min: sp.min, max: sp.max };
      kit.macros[mapping].maps.push(m);
      E.macroMap(eid, mapping, m);
      ctx.dirty();
      ctx.say(INST_MACRO_TARGETS.find((t) => t[0] === scope && t[1] === key)[2] + ' mapped to ' + kit.macros[mapping].name + '.');
      row.classList.add('is-mapped');
    });
    return row;
  };

  function renderPad(host) {
    const note = kit.sel;
    const pad = padOf(note, false);
    const used = instPadUsed(pad);
    const head = icEl('div', 'inst-row');
    head.append(
      icEl('span', 'inst-title ikit-pad-title', 'PAD ' + instNoteName(note) + (used ? ' · ' + instPadName(kit, note) : ' · empty')),
      icBtn('SAMPLE…', 'ikit-assign', () => pickSample(note, Math.min(layerSel, pad ? pad.layers.length : 0)), 'Assign a sample'),
      icBtn('⋯', 'ikit-pad-more', () => padMenu(note), 'Pad menu')
    );
    host.appendChild(head);
    if (!used) {
      host.appendChild(icEl('div', 'inst-hint', 'This pad is empty. Assign a sample, or hold a pad for its menu.'));
      return;
    }
    layerSel = Math.min(layerSel, pad.layers.length - 1);
    const L = pad.layers[layerSel];
    const lrow = icEl('div', 'inst-row');
    lrow.append(
      icEl('span', 'inst-lbl', 'LAYER'),
      icSeg(pad.layers.map((_, i) => String(i + 1)), layerSel, (v) => {
        layerSel = v;
        renderPage();
      }, 'ikit-layer-sel', 'Layer')
    );
    if (pad.layers.length < INST_KIT_LAYERS) lrow.appendChild(icBtn('+ LAYER', 'ikit-layer-add', () => pickSample(note, pad.layers.length), 'Add a layer'));
    if (pad.layers.length > 1)
      lrow.appendChild(icBtn('− LAYER', 'ikit-layer-del is-danger', () => {
        pad.layers.splice(layerSel, 1);
        E.layerRemove(eid, note, layerSel);
        layerSel = 0;
        ctx.dirty();
        renderAll();
      }, 'Remove this layer'));
    host.appendChild(lrow);
    host.appendChild(icEl('div', 'inst-readout', L.name || ''));
    const ls = (key, label, o = {}) => {
      const sp = INST_LAYER[key];
      const row = icSlider({
        label,
        key,
        min: o.min ?? sp.min,
        max: o.max ?? sp.max,
        step: o.step,
        value: L[key],
        fmt: o.fmt,
        curve: o.curve,
        onInput: (v) => {
          setLayer(note, layerSel, key, v);
          if (o.after) o.after(v);
        },
        onChange: () => ctx.dirty(),
      });
      host.appendChild(mapRow(row, 0, key));
      return row;
    };
    const ps = (key, label, o = {}) => {
      const sp = INST_PAD[key];
      const row = icSlider({ label, key, min: sp.min, max: sp.max, step: o.step, value: pad[key], fmt: o.fmt, onInput: (v) => (pad[key] = v, E.padSet(eid, note, key, v)), onChange: () => ctx.dirty() });
      host.appendChild(mapRow(row, 1, key));
      return row;
    };
    const rowOf = (...els) => {
      const r = icEl('div', 'inst-row');
      r.append(...els);
      host.appendChild(r);
      return r;
    };
    const sect = (t) => host.appendChild(icEl('div', 'inst-sect', t));
    const ltog = (key, label, after) =>
      icToggle(label, 'ikit-' + key.toLowerCase(), L[key], (on) => {
        setLayer(note, layerSel, key, on ? 1 : 0);
        ctx.dirty();
        if (after) after();
      });

    // waveform with start and length
    const wave = icEl('canvas', 'ikit-wave');
    wave.style.touchAction = 'none';
    wave.setAttribute('role', 'img');
    wave.setAttribute('aria-label', 'Pad sample start and length');
    host.appendChild(wave);
    let pcm = waveCache.get(L.ref) || null;
    const endFrac = () => L.start + L.length * (1 - L.start);
    const drawWave = () => {
      if (!wave.isConnected) return;
      const [g, w] = icFitCanvas(wave, _IKIT_WAVE_H);
      if (!g) return;
      g.fillStyle = '#10161b';
      g.fillRect(0, 0, w, _IKIT_WAVE_H);
      if (!pcm) return;
      const cols = icWaveColumns(pcm, 0, 1, Math.max(8, Math.round(w)));
      icDrawWave(g, cols, 0, 0, w, _IKIT_WAVE_H, '#5d7786');
      const xs = L.start * w;
      const xe = endFrac() * w;
      g.save();
      g.beginPath();
      g.rect(xs, 0, xe - xs, _IKIT_WAVE_H);
      g.clip();
      g.fillStyle = 'rgba(43,166,225,0.12)';
      g.fillRect(0, 0, w, _IKIT_WAVE_H);
      icDrawWave(g, cols, 0, 0, w, _IKIT_WAVE_H, pad.color);
      g.restore();
      g.fillStyle = '#eefdff';
      g.fillRect(Math.round(xs) - 1, 0, 2, _IKIT_WAVE_H);
      g.fillRect(Math.round(xe) - 1, 0, 2, _IKIT_WAVE_H);
      g.beginPath();
      g.arc(xs, 12, 8, 0, Math.PI * 2);
      g.arc(xe, _IKIT_WAVE_H - 12, 8, 0, Math.PI * 2);
      g.fill();
    };
    if (!pcm)
      lib.loadSample(L.ref)
        .then((s) => {
          pcm = s.chans[0];
          waveCache.set(L.ref, pcm);
          drawWave();
        })
        .catch(() => {});
    let wd = null;
    const wpos = (e) => {
      const r = wave.getBoundingClientRect();
      return Math.max(0, Math.min(1, (e.clientX - r.left) / Math.max(1, r.width)));
    };
    wave.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      const f = wpos(e);
      wd = Math.abs(f - L.start) <= Math.abs(f - endFrac()) ? 'start' : 'end';
      try {
        wave.setPointerCapture(e.pointerId);
      } catch (_) {}
    });
    wave.addEventListener('pointermove', (e) => {
      if (!wd) return;
      const f = wpos(e);
      if (wd === 'start') {
        const end = endFrac();
        const st = Math.min(f, end - 0.002);
        setLayer(note, layerSel, 'start', Math.max(0, st));
        setLayer(note, layerSel, 'length', L.start < 1 ? Math.max(0, Math.min(1, (end - L.start) / (1 - L.start))) : 1);
      } else {
        setLayer(note, layerSel, 'length', L.start < 1 ? Math.max(0.001, Math.min(1, (f - L.start) / (1 - L.start))) : 1);
      }
      drawWave();
    });
    const wEnd = () => {
      if (!wd) return;
      wd = null;
      ctx.dirty();
      startRow.setValue(L.start);
      lenRow.setValue(L.length);
    };
    wave.addEventListener('pointerup', wEnd);
    wave.addEventListener('pointercancel', wEnd);
    const startRow = ls('start', 'START', { fmt: icFmt.pct, step: 0.001, after: drawWave });
    const lenRow = ls('length', 'LENGTH', { fmt: icFmt.pct, step: 0.001, after: drawWave });
    rowOf(ltog('reverse', 'REVERSE'), icBtn('▶ PLAY', 'ikit-audition', () => {
      wake();
      E.padNote(eid, note, 0.9);
      setTimeout(() => E.padNote(eid, note, 0), 250);
      kick();
    }, 'Play this pad'));
    requestAnimationFrame(drawWave);

    sect('ENVELOPE');
    const envRead = icEl('div', 'inst-readout');
    const envTxt = () => (envRead.textContent = `A ${icFmt.time(L.attack)} · H ${L.envMode ? 'gate' : L.hold >= INST_HOLD_INF ? '∞' : icFmt.time(L.hold)} · D ${icFmt.time(L.decay)}`);
    const env = icEnvGraph({
      kind: 'ahd',
      color: pad.color,
      cls: 'ikit-env',
      aria: 'Pad envelope',
      max: 10,
      get: () => ({ a: L.attack, h: L.hold, d: L.decay, hInf: L.hold >= INST_HOLD_INF || !!L.envMode }),
      set: (k, v) => {
        const key = k === 'a' ? 'attack' : k === 'h' ? 'hold' : 'decay';
        if (key === 'hold' && L.envMode) return;
        const sp = INST_LAYER[key];
        setLayer(note, layerSel, key, Math.max(sp.min, Math.min(key === 'hold' ? 10 : sp.max, v)));
        envTxt();
      },
      done: () => {
        ctx.dirty();
        holdInf.classList.toggle('is-active', L.hold >= INST_HOLD_INF);
      },
    });
    const holdInf = icToggle('HOLD ∞', 'ikit-hold-inf', L.hold >= INST_HOLD_INF, (on) => {
      setLayer(note, layerSel, 'hold', on ? INST_HOLD_INF : 0.2);
      ctx.dirty();
      envTxt();
      env.draw();
    }, 'Hold until the sample ends');
    envTxt();
    host.append(env, envRead);
    rowOf(icSeg(['TRIGGER', 'GATE'], L.envMode, (v) => {
      setLayer(note, layerSel, 'envMode', v);
      ctx.dirty();
      envTxt();
      env.draw();
    }, 'ikit-envmode', 'Envelope mode'), holdInf);

    sect('TUNE');
    ls('transpose', 'TRANSPOSE', { fmt: icFmt.st, step: 1 });
    ls('detune', 'DETUNE', { fmt: icFmt.ct, step: 1 });
    ls('gain', 'GAIN', { fmt: icFmt.db, step: 0.1 });
    ls('velVol', 'VEL → VOL', { fmt: icFmt.pct });
    ls('pan', 'LAYER PAN', { fmt: icFmt.pan, step: 0.01 });

    sect('WARP');
    mountWarpPanel(host, { call: E.call, target: { kind: 'pad', track: eid, note, layer: layerSel }, model: L, onChange: () => ctx.dirty() });

    sect('FILTER');
    rowOf(ltog('fltOn', 'FILTER'), icSeg(INST_PAD_FLT, L.fltType, (v) => {
      setLayer(note, layerSel, 'fltType', v);
      ctx.dirty();
      renderPage();
    }, 'ikit-flt-type', 'Filter type'));
    ls('fltFreq', 'FREQ', { fmt: icFmt.hz, curve: 'log' });
    if (L.fltType === 3) ls('fltGain', 'GAIN', { fmt: icFmt.db, step: 0.1 });
    else ls('fltRes', 'RES', { fmt: icFmt.pct });

    sect('PLAYBACK EFFECT');
    const fxRead = icEl('div', 'inst-readout ikit-fx-read');
    const xy = icEl('canvas', 'ikit-xy');
    xy.style.touchAction = 'none';
    xy.setAttribute('role', 'img');
    xy.setAttribute('aria-label', 'Effect parameters X and Y');
    const fxTxt = async () => {
      const def = INST_PAD_FX[L.fx] || INST_PAD_FX[0];
      if (!L.fx) return (fxRead.textContent = 'No playback effect.');
      const [a, b] = await Promise.all([E.fxDisplay(eid, note, layerSel, 0), E.fxDisplay(eid, note, layerSel, 1)]);
      const f = (v) => (Number.isFinite(v) && v >= 0 ? (Math.abs(v) >= 100 ? Math.round(v) : v.toFixed(2)) : '');
      fxRead.textContent = `X ${def[1]} ${a >= 0 ? f(a) : Math.round(L.fx1 * 100) + ' %'} · Y ${def[2]} ${b >= 0 ? f(b) : Math.round(L.fx2 * 100) + ' %'}`;
    };
    const drawXy = () => {
      if (!xy.isConnected) return;
      const [g, w] = icFitCanvas(xy, _IKIT_XY_H);
      if (!g) return;
      const def = INST_PAD_FX[L.fx] || INST_PAD_FX[0];
      g.fillStyle = '#10161b';
      g.fillRect(0, 0, w, _IKIT_XY_H);
      g.strokeStyle = 'rgba(139,202,243,0.14)';
      g.beginPath();
      for (let i = 1; i < 4; i++) {
        g.moveTo((w * i) / 4 + 0.5, 0);
        g.lineTo((w * i) / 4 + 0.5, _IKIT_XY_H);
        g.moveTo(0, (_IKIT_XY_H * i) / 4 + 0.5);
        g.lineTo(w, (_IKIT_XY_H * i) / 4 + 0.5);
      }
      g.stroke();
      g.fillStyle = '#8fa3af';
      g.font = '10px sans-serif';
      g.fillText(def[1] ? def[1] + ' →' : '', 6, _IKIT_XY_H - 6);
      g.fillText(def[2] ? '↑ ' + def[2] : '', 6, 12);
      if (!L.fx) return;
      const x = L.fx1 * w;
      const y = (1 - L.fx2) * _IKIT_XY_H;
      g.strokeStyle = pad.color;
      g.beginPath();
      g.moveTo(x, 0);
      g.lineTo(x, _IKIT_XY_H);
      g.moveTo(0, y);
      g.lineTo(w, y);
      g.stroke();
      g.beginPath();
      g.arc(x, y, 10, 0, Math.PI * 2);
      g.fillStyle = '#eefdff';
      g.fill();
    };
    let xyDown = false;
    const xySet = (e) => {
      const r = xy.getBoundingClientRect();
      setLayer(note, layerSel, 'fx1', Math.max(0, Math.min(1, (e.clientX - r.left) / Math.max(1, r.width))));
      setLayer(note, layerSel, 'fx2', Math.max(0, Math.min(1, 1 - (e.clientY - r.top) / Math.max(1, r.height))));
      drawXy();
    };
    xy.addEventListener('pointerdown', (e) => {
      if (!L.fx) return;
      e.preventDefault();
      xyDown = true;
      try {
        xy.setPointerCapture(e.pointerId);
      } catch (_) {}
      xySet(e);
    });
    xy.addEventListener('pointermove', (e) => xyDown && xySet(e));
    const xyEnd = () => {
      if (!xyDown) return;
      xyDown = false;
      ctx.dirty();
      fxTxt();
    };
    xy.addEventListener('pointerup', xyEnd);
    xy.addEventListener('pointercancel', xyEnd);
    rowOf(icSelect(INST_PAD_FX.map((f) => f[0]), L.fx, (v) => {
      setLayer(note, layerSel, 'fx', v);
      ctx.dirty();
      drawXy();
      fxTxt();
    }, 'ikit-fx', 'Playback effect'));
    host.append(xy, fxRead);
    requestAnimationFrame(drawXy);
    fxTxt();

    sect('MODULATION');
    rowOf(icEl('span', 'inst-lbl', 'VELOCITY →'), icSelect(INST_PAD_MOD, L.modDest, (v) => (setLayer(note, layerSel, 'modDest', v), ctx.dirty()), 'ikit-mod-dest', 'Velocity modulation destination'));
    ls('modAmt', 'AMOUNT', { fmt: (v) => (v > 0 ? '+' : '') + Math.round(v * 100) + ' %', step: 0.01 });

    sect('PAD MIX');
    rowOf(
      icToggle('MUTE', 'ikit-mute', pad.mute, (on) => (setPad(note, 'mute', on ? 1 : 0), renderGrid())),
      icToggle('SOLO', 'ikit-solo', pad.solo, (on) => (setPad(note, 'solo', on ? 1 : 0), renderGrid())),
      icSelect(Array.from({ length: 17 }, (_, g) => [g ? 'CHOKE ' + g : 'NO CHOKE', g]), pad.choke, (v) => (setPad(note, 'choke', v), renderGrid()), 'ikit-choke', 'Choke group')
    );
    ps('volume', 'VOLUME', { fmt: icFmt.db, step: 0.1 });
    ps('pan', 'PAN', { fmt: icFmt.pan, step: 0.01 });
    ps('sendA', 'SEND A', { fmt: icFmt.pct });
    ps('sendB', 'SEND B', { fmt: icFmt.pct });
    ps('playNote', 'PLAY NOTE', { fmt: instNoteName, step: 1 });
  }

  // ---------- kit page ----------
  function renderKit(host) {
    const rowOf = (...els) => {
      const r = icEl('div', 'inst-row');
      r.append(...els);
      host.appendChild(r);
      return r;
    };
    rowOf(
      icEl('span', 'inst-title ikit-kit-name', kit.name || 'Unnamed kit'),
      icBtn('LOAD KIT', 'ikit-load', () => {
        alive = false;
        handle.close();
        openDawLibrarySheet(lib, {
          tab: 'kit',
          only: ['kit'],
          pickLabel: 'LOAD',
          pick: async (it) => {
            await ctx.loadKit(track, it);
            ctx.reopen({ page: 'pads' });
          },
        });
      }),
      icBtn('SAVE KIT', 'ikit-save', async () => {
        const name = window.prompt('Kit name', kit.name || track.name + ' kit');
        if (!name) return;
        kit.name = name.trim();
        await ctx.saveKit(track, kit.name);
        renderPage();
      })
    );
    rowOf(icBtn('FILL PADS FROM ' + instNoteName(kit.sel) + '…', 'ikit-fill', () => fillFrom(kit.sel), 'Choose several samples to fill pads upward'));
    const ks = (key, label) => {
      const sp = INST_KIT[key];
      const row = icSlider({ label, key, min: sp.min, max: sp.max, step: 0.1, value: kit[key] ?? sp.def, fmt: icFmt.db, onInput: (v) => (kit[key] = v, E.kitSet(eid, key, v)), onChange: () => ctx.dirty() });
      host.appendChild(mapRow(row, 2, key));
    };
    ks('volume', 'KIT VOLUME');
    host.appendChild(icEl('div', 'inst-sect', 'RETURNS'));
    ks('returnA', 'RETURN A');
    ks('returnB', 'RETURN B');
    host.appendChild(icEl('div', 'inst-hint', 'Pads feed the returns with SEND A and SEND B on the PAD page.'));
    host.appendChild(icEl('div', 'inst-sect', 'MACROS'));
    kit.macros.forEach((m, mi) => {
      const card = icEl('div', 'ikit-macro' + (mapping === mi ? ' is-mapping' : ''));
      card.dataset.macro = String(mi);
      const row = icSlider({
        label: m.name,
        key: 'macro' + mi,
        min: 0,
        max: 1,
        step: 0.005,
        value: m.value,
        fmt: icFmt.pct,
        onInput: (v) => {
          m.value = v;
          E.macroSet(eid, mi, v);
          m.maps.forEach((map) => applyMapLocal(map, v));
        },
        onChange: () => ctx.dirty(),
      });
      const btns = icEl('div', 'inst-row');
      btns.append(
        icBtn(mapping === mi ? 'MAPPING…' : 'MAP', 'ikit-macro-map' + (mapping === mi ? ' is-active' : ''), () => {
          mapping = mapping === mi ? -1 : mi;
          pending = null;
          paintBanner();
          renderPage();
        }, 'Map ' + m.name + ' to a parameter'),
        icBtn('NAME', 'ikit-macro-name', () => {
          const nm = window.prompt('Macro name', m.name);
          if (!nm) return;
          m.name = nm.trim().slice(0, 24);
          E.macroName(eid, mi, m.name);
          ctx.dirty();
          renderPage();
        }),
        icEl('span', 'inst-readout', m.maps.length + (m.maps.length === 1 ? ' target' : ' targets'))
      );
      card.append(row, btns);
      m.maps.forEach((map, k) => {
        const sp = instMacroSpec(map.scope, map.key);
        const tl = (INST_MACRO_TARGETS.find((t) => t[0] === map.scope && t[1] === map.key) || [0, 0, map.key])[2];
        const mrow = icEl('div', 'ikit-map');
        mrow.appendChild(icEl('div', 'ikit-map-name', tl + (map.scope === 2 ? '' : ' · ' + instNoteName(map.pad) + (map.scope === 0 ? ' L' + (map.layer + 1) : ''))));
        const rng = (which) =>
          icSlider({
            label: which.toUpperCase(),
            key: which,
            min: sp.min,
            max: sp.max,
            value: map[which],
            fmt: icFmt.num,
            curve: sp.min > 0 && sp.max / sp.min > 100 ? 'log' : undefined,
            onInput: (v) => (map[which] = v),
            onChange: () => {
              instApplyMacros(E, eid, kit);
              ctx.dirty();
            },
          });
        mrow.append(rng('min'), rng('max'), icBtn('REMOVE', 'ikit-map-del is-danger', () => {
          m.maps.splice(k, 1);
          instApplyMacros(E, eid, kit);
          ctx.dirty();
          renderPage();
        }));
        card.appendChild(mrow);
      });
      host.appendChild(card);
    });
  }

  // Mirrors a macro move in the model so the editors show the driven values.
  function applyMapLocal(map, v) {
    const val = map.min + (map.max - map.min) * v;
    if (map.scope === 2) kit[map.key] = val;
    else {
      const pad = kit.pads[map.pad];
      if (!pad) return;
      if (map.scope === 1) pad[map.key] = val;
      else if (pad.layers[map.layer]) pad.layers[map.layer][map.key] = val;
    }
  }

  function renderPage() {
    body.innerHTML = '';
    body.dataset.page = page;
    if (page === 'pad') renderPad(body);
    else if (page === 'kit') renderKit(body);
    else {
      const used = instUsedPads(kit);
      body.appendChild(icEl('div', 'inst-readout ikit-summary', (kit.name ? kit.name + ' · ' : '') + used.length + ' pads in use'));
      body.appendChild(icEl('div', 'inst-hint', 'Tap a pad to play it: higher on the pad is louder. Hold a pad for its menu. PAD edits the selected pad, KIT holds returns and macros.'));
    }
  }

  function renderAll() {
    renderBanks();
    renderGrid();
    renderPage();
  }

  const handle = openSheet({
    title: 'DRUM KIT · ' + track.name,
    content: root,
    onClose: () => {
      alive = false;
      clearInterval(poll);
      E.inputAllOff();
      if (ctx.refresh) ctx.refresh();
    },
  });
  paintBanner();
  renderAll();
  kick();
  return handle;
}

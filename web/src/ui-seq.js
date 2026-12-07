// Shared core for the ARP and CLIP modules: bank access, the saved bank store, parameter-bound controls and the page frame.
// The ARP module lives in ui-arp.js and the CLIP module in ui-clip.js; both mount into this context.

import { PARAM_META } from './params.js';
import { SEQ_ID, SEQ_CLIP_NOTES } from './seq-data.js';
import { dawReadBytes, dawWriteBytes } from './daw-store.js';

const SEQ_STORE_FILE = 'seq-banks.bin';
export const SEQ_ARP = 0;
export const SEQ_CLIP = 1;

export const seqClone = (x) => JSON.parse(JSON.stringify(x));
export const seqEl = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
export const seqBtn = (cls, text, title) => {
  const b = seqEl('button', cls, text);
  b.type = 'button';
  if (title) {
    b.title = title;
    b.setAttribute('aria-label', title);
  }
  return b;
};
export const seqSortNotes = (notes) => notes.slice().sort((a, b) => a.s - b.s || a.p - b.p);
export const seqSameNotes = (a, b) => {
  if (a.length !== b.length) return false;
  const x = seqSortNotes(a);
  const y = seqSortNotes(b);
  for (let i = 0; i < x.length; i++) {
    if (x[i].s !== y[i].s || x[i].l !== y[i].l || x[i].p !== y[i].p || x[i].v !== y[i].v) return false;
  }
  return true;
};

export function createSeqContext(parent, engine, kit) {
  const syncers = new Map();
  const reg = (id, fn) => {
    if (!syncers.has(id)) syncers.set(id, []);
    syncers.get(id).push(fn);
    fn();
  };
  const gp = (id) => engine.getParam(id);

  // ---------- banks: held by the engine (crates/dsp/src/seqbank.rs), stored as its blob ----------
  const sq = (fn, ...a) => engine.seqCall(fn, ...a);
  const sqText = (fn, ...a) => engine.seqText(sq(fn, ...a));
  const sqState = (k, f) => sq('seq_state', k, f);
  const sqSet = (k, f, v) => sq('seq_set_state', k, f, v);
  const active = (k) => sqState(k, 1);
  const slotName = (k, i) => sqText('seq_slot_text', k, i, 0);
  const slotVal = (k, i, id) => sq('seq_slot_value', k, i, id);
  const slotOp = (k, op, name) => sq('seq_slot_op', k, op, name == null ? 0 : engine.seqTextIn(name));
  const readNotes = (n) => {
    const v = engine.seqNumsOut(n * 5);
    const out = [];
    for (let i = 0; i < n; i++) out.push({ s: v[i * 5], l: v[i * 5 + 1], p: v[i * 5 + 2], v: v[i * 5 + 3], m: v[i * 5 + 4] >= 0.5 });
    return out;
  };
  const slotNotes = (i) => readNotes(sq('seq_slot_notes', i));
  let saveTimer = 0;
  let storeReady = false;
  const save = () => {
    if (!storeReady) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => dawWriteBytes(SEQ_STORE_FILE, engine.seqBlobSave()).catch(() => {}), 300);
  };

  // ---------- small parameter-bound controls ----------
  const pSel = (id, names, aria, cls) => {
    const s = seqEl('select', 's2-select sq-sel' + (cls ? ' ' + cls : ''));
    s.setAttribute('aria-label', aria);
    names.forEach((n, i) => {
      const o = seqEl('option', '', n);
      o.value = String(i);
      s.appendChild(o);
    });
    s.addEventListener('change', () => engine.setParam(id, Number(s.value), true));
    reg(id, () => (s.value = String(Math.round(gp(id)))));
    return s;
  };
  const withArrows = (sel) => {
    const w = seqEl('div', 'sq-arrow-sel');
    const step = (d) => {
      const opts = Array.from(sel.options);
      const ok = (o) => !o.disabled && o.value !== '' && !o.value.startsWith('a:');
      const n = opts.length;
      let i = sel.selectedIndex;
      // a bank select rests on its title row: start from the bank that title names
      if (sel.value === '') {
        const title = opts[0].textContent.replace(/ \*$/, '');
        const at = opts.findIndex((o) => ok(o) && o.textContent === title);
        if (at >= 0) i = at;
      }
      for (let k = 0; k < n; k++) {
        i = (i + d + n) % n;
        if (ok(opts[i])) break;
      }
      if (!ok(opts[i])) return;
      sel.selectedIndex = i;
      sel.dispatchEvent(new Event('change'));
    };
    const prev = seqBtn('s2-step-btn sq-arrow', '<', 'Previous');
    const next = seqBtn('s2-step-btn sq-arrow', '>', 'Next');
    prev.addEventListener('click', () => step(-1));
    next.addEventListener('click', () => step(1));
    w.appendChild(sel);
    w.appendChild(prev);
    w.appendChild(next);
    return w;
  };
  const pCheck = (id, label, cls) => {
    const b = seqBtn('sq-check' + (cls ? ' ' + cls : ''), '', label);
    b.appendChild(seqEl('span', 'sq-check-box'));
    b.appendChild(seqEl('span', 'sq-check-lbl', label));
    b.addEventListener('click', () => engine.setParam(id, gp(id) >= 0.5 ? 0 : 1, true));
    reg(id, () => {
      const on = gp(id) >= 0.5;
      b.classList.toggle('is-on', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    return b;
  };
  const pStep = (id, fmt, aria) => {
    const meta = PARAM_META[id];
    const w = seqEl('div', 's2-stepper sq-step');
    const dec = seqBtn('s2-step-btn', '-', `${aria} down`);
    const val = seqBtn('s2-step-val sq-step-val', '', aria);
    const inc = seqBtn('s2-step-btn', '+', `${aria} up`);
    const bump = (d) => engine.setParam(id, Math.max(meta.min, Math.min(meta.max, Math.round(gp(id)) + d)), true);
    dec.addEventListener('click', () => bump(-1));
    inc.addEventListener('click', () => bump(1));
    val.addEventListener('click', () => {
      const txt = window.prompt(meta.name, String(Math.round(gp(id))));
      const v = txt == null ? NaN : Number(txt);
      if (Number.isFinite(v)) engine.setParam(id, Math.max(meta.min, Math.min(meta.max, Math.round(v))), true);
    });
    w.appendChild(dec);
    w.appendChild(val);
    w.appendChild(inc);
    reg(id, () => (val.textContent = fmt ? fmt(Math.round(gp(id))) : String(Math.round(gp(id)))));
    return w;
  };
  const field = (label, control, cls) => {
    const f = seqEl('div', 'sq-field' + (cls ? ' ' + cls : ''));
    f.appendChild(seqEl('span', 's2-micro-lbl sq-field-lbl', label));
    f.appendChild(control);
    return f;
  };
  const pane = (title, cls) => {
    const p = seqEl('div', 'sq-pane ' + cls);
    p.appendChild(seqEl('div', 'sq-pane-title', title));
    const body = seqEl('div', 'sq-pane-body');
    p.appendChild(body);
    return { el: p, body };
  };

  // ---------- frame ----------
  const root = seqEl('section', 's2-panel sq-root');
  root.dataset.section = 'seq';
  root.dataset.mode = 'clip';
  const head = seqEl('div', 's2-panel-head sq-head');
  const tabBtns = {};
  const mkTab = (mode, label, onId) => {
    const w = seqEl('div', 'sq-tab sq-tab-' + mode);
    const led = seqBtn('s2-led-btn sq-led', '', `Enable ${label}`);
    led.addEventListener('click', () => engine.setParam(onId, gp(onId) >= 0.5 ? 0 : 1, true));
    reg(onId, () => {
      const on = gp(onId) >= 0.5;
      led.classList.toggle('is-on', on);
      led.setAttribute('aria-pressed', on ? 'true' : 'false');
      w.classList.toggle('is-enabled', on);
    });
    const b = seqBtn('sq-tab-btn', label);
    b.addEventListener('click', () => showMode(mode));
    w.appendChild(led);
    w.appendChild(b);
    head.appendChild(w);
    tabBtns[mode] = w;
  };
  mkTab('clip', 'CLIP', SEQ_ID.CLIP_ON);
  mkTab('arp', 'ARP', SEQ_ID.ARP_ON);
  const status = seqEl('span', 'sq-status');
  status.setAttribute('role', 'status');
  head.appendChild(status);
  root.appendChild(head);
  let statusTimer = 0;
  const say = (text) => {
    status.textContent = text;
    clearTimeout(statusTimer);
    statusTimer = setTimeout(() => (status.textContent = ''), 4000);
  };

  function showMode(mode) {
    root.dataset.mode = mode === 'arp' ? 'arp' : 'clip';
    Object.keys(tabBtns).forEach((k) => tabBtns[k].classList.toggle('is-active', k === root.dataset.mode));
    if (root.dataset.mode === 'clip' && ctx.drawRoll) ctx.drawRoll();
    if (ctx.onModeChange) ctx.onModeChange(root.dataset.mode);
  }

  // ---------- shared bank helpers ----------
  const op = (parentEl, label, title, fn) => {
    const b = seqBtn('s2-toggle sq-op', label, title);
    b.addEventListener('click', fn);
    parentEl.appendChild(b);
    return b;
  };
  function applySlot(k) {
    const n = sq('seq_slot_pairs', k);
    const v = engine.seqNumsOut(n * 2);
    ctx.arpWriting = k === SEQ_ARP;
    ctx.clipWriting = k === SEQ_CLIP;
    for (let j = 0; j < n; j++) if (gp(v[j * 2]) !== v[j * 2 + 1]) engine.setParam(v[j * 2], v[j * 2 + 1], false);
    ctx.arpWriting = false;
    ctx.clipWriting = false;
  }
  const bankNames = (k, src) => {
    const n = src ? sq('seq_user_bank_count', k) : sq('seq_bank_count', k);
    return Array.from({ length: n }, (_, i) => sqText('seq_bank_name', k, src, i));
  };
  function fillBankSel(sel, k, saveLabel) {
    sel.innerHTML = '';
    const cur = seqEl('option', '', sqText('seq_bank_title', k) + (sqState(k, 0) ? ' *' : ''));
    cur.value = '';
    sel.appendChild(cur);
    [['Factory', 'f:', bankNames(k, 0)], ['User', 'u:', bankNames(k, 1)]].forEach(([label, pre, names]) => {
      if (!names.length) return;
      const g = seqEl('optgroup');
      g.label = label;
      names.forEach((n, i) => {
        const o = seqEl('option', '', n);
        o.value = pre + i;
        g.appendChild(o);
      });
      sel.appendChild(g);
    });
    const ag = seqEl('optgroup');
    ag.label = 'Bank';
    [['init', 'Init'], ['save', saveLabel], ['delete', 'Delete User Bank…']].forEach(([v, t]) => {
      const o = seqEl('option', '', t);
      o.value = 'a:' + v;
      ag.appendChild(o);
    });
    sel.appendChild(ag);
    sel.value = '';
  }
  function bankAction(sel, k, what) {
    const v = sel.value;
    if (!v) return;
    const title = () => sqText('seq_bank_title', k);
    if (v.startsWith('f:') || v.startsWith('u:') || v === 'a:init') {
      const src = v === 'a:init' ? 2 : v[0] === 'f' ? 0 : 1;
      if (!sq('seq_bank_load', k, src, src === 2 ? 0 : Number(v.slice(2)))) return;
      (k === SEQ_ARP ? ctx.pushArp : ctx.pushClip)(0, true);
      if (src !== 2) say(`${what} bank "${title()}" loaded`);
    } else if (v === 'a:save') {
      const n = window.prompt(`${what} bank name`, sqState(k, 0) && !bankNames(k, 0).includes(title()) ? title() : 'My ' + what + ' Bank');
      if (n && n.trim() && sq('seq_bank_save', k, engine.seqTextIn(n.trim()))) say(`${what} bank "${n.trim()}" saved`);
    } else if (v === 'a:delete') {
      if (!bankNames(k, 1).includes(title())) say('Load one of your own banks first');
      else if (window.confirm(`Delete the ${what.toLowerCase()} bank \"${title()}\"?`)) say(sq('seq_bank_delete', k) ? 'User bank deleted' : 'Load one of your own banks first');
    }
    save();
  }

  // ---------- engine events ----------
  let pullQueued = false;
  let bankDirty = 0;
  let bankSyncQueued = false;
  function syncAll() {
    syncers.forEach((fns) => fns.forEach((fn) => fn()));
    if (ctx.pullBanks) ctx.pullBanks();
  }
  function renderFrame(t) {
    if (ctx.clipRenderFrame) ctx.clipRenderFrame(t);
  }

  function start() {
    parent.appendChild(root);
    engine.on('param', (id, val) => {
      const fns = syncers.get(id);
      if (fns) for (let i = 0; i < fns.length; i++) fns[i]();
      if (ctx.arpWriting || ctx.clipWriting) return;
      if (id >= SEQ_ID.CLIP_NOTE_BASE && id < SEQ_ID.CLIP_NOTE_BASE + SEQ_CLIP_NOTES) {
        if (pullQueued) return;
        pullQueued = true;
        Promise.resolve().then(() => {
          pullQueued = false;
          if (ctx.pullBanks) ctx.pullBanks();
        });
        return;
      }
      const k = sq('seq_edit', id, val);
      if (!k) return;
      bankDirty |= k;
      save();
      if (bankSyncQueued) return;
      bankSyncQueued = true;
      requestAnimationFrame(() => {
        bankSyncQueued = false;
        const d = bankDirty;
        bankDirty = 0;
        if (d & 1 && ctx.syncArpBank) ctx.syncArpBank();
        if (d & 2 && ctx.syncClipBank) ctx.syncClipBank();
      });
    });
    engine.on('refresh', syncAll);
    engine.on('preset', syncAll);
    if (ctx.initClip) ctx.initClip();
    dawReadBytes(SEQ_STORE_FILE)
      .then((buf) => {
        if (buf) {
          if (!engine.seqBlobLoad(new Uint8Array(buf))) throw new Error('unreadable bank store');
          if (ctx.onStoreLoaded) ctx.onStoreLoaded();
        }
        storeReady = true;
        save();
      })
      .catch(() => say('Saved banks could not be read: changes will not be stored this session'));
  }

  const ctx = {
    engine,
    kit,
    parent,
    root,
    el: root,
    reg,
    gp,
    sq,
    sqText,
    sqState,
    sqSet,
    active,
    slotName,
    slotVal,
    slotOp,
    readNotes,
    slotNotes,
    save,
    say,
    pSel,
    withArrows,
    pCheck,
    pStep,
    field,
    pane,
    op,
    applySlot,
    bankNames,
    fillBankSel,
    bankAction,
    showMode,
    syncAll,
    renderFrame,
    start,
    mode: () => root.dataset.mode,
    renameSlot: (kind, name) => {
      slotOp(kind === 'arp' ? SEQ_ARP : SEQ_CLIP, 0, name);
      syncAll();
      save();
    },
  };
  return ctx;
}

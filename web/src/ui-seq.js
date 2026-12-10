// Shared core for the ARP and CLIP modules: bank access, the saved bank store, parameter-bound controls and the page frame.
// The ARP module lives in ui-arp.js and the CLIP module in ui-clip.js; both mount into this context.

import { PARAM_META, paramEditText, paramParseText } from './web-audio.js';
import { SEQ_ID } from './seq-data.js';
import { storeReadBytes, storeWriteBytes } from './file-store.js';

const SEQ_STORE_FILE = 'seq-banks.bin';
export const SEQ_ARP = 0;
export const SEQ_CLIP = 1;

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
export function createSeqContext(parent, host, kit) {
  const syncers = new Map();
  const placed = new Set();
  const narrow = window.matchMedia('(max-width: 759.98px), (max-height: 520px)');
  const reg = (id, fn) => {
    placed.add(id);
    if (!syncers.has(id)) syncers.set(id, []);
    syncers.get(id).push(fn);
    fn();
  };
  const gp = (id) => host.getParam(id);

  // ---------- banks: held by the Rust engine (crates/dsp/src/seqbank.rs), stored as its blob ----------
  const sq = (fn, ...a) => host.seqCall(fn, ...a);
  const sqText = (fn, ...a) => host.seqText(sq(fn, ...a));
  const sqState = (k, f) => sq('seq_state', k, f);
  const sqSet = (k, f, v) => sq('seq_set_state', k, f, v);
  const active = (k) => sqState(k, 1);
  const slotName = (k, i) => sqText('seq_slot_text', k, i, 0);
  const slotOp = (k, op, name) => sq('seq_slot_op', k, op, name == null ? 0 : host.seqTextIn(name));
  let saveTimer = 0;
  let storeReady = false;
  const save = () => {
    host.seqRackSync();
    if (!storeReady) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => storeWriteBytes(SEQ_STORE_FILE, host.seqBlobSave()).catch(() => {}), 300);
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
    s.addEventListener('change', () => host.setParam(id, Number(s.value), true));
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
    b.addEventListener('click', () => host.setParam(id, gp(id) >= 0.5 ? 0 : 1, true));
    reg(id, () => {
      const on = gp(id) >= 0.5;
      b.classList.toggle('is-on', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    return b;
  };
  const ptext = (id, v) => sqText('seq_param_text', id, v);
  const pStep = (id, aria) => {
    const meta = PARAM_META[id];
    const w = seqEl('div', 's2-stepper sq-step');
    const dec = seqBtn('s2-step-btn', '-', `${aria} down`);
    const val = seqBtn('s2-step-val sq-step-val', '', aria);
    const inc = seqBtn('s2-step-btn', '+', `${aria} up`);
    const bump = (d) => host.setParam(id, sq('seq_param_step', id, gp(id), d), true);
    dec.addEventListener('click', () => bump(-1));
    inc.addEventListener('click', () => bump(1));
    val.addEventListener('click', () => {
      const txt = window.prompt(meta.name, paramEditText(id, gp(id)));
      const v = txt == null ? null : paramParseText(id, txt);
      if (v != null) host.setParam(id, v, true);
    });
    w.appendChild(dec);
    w.appendChild(val);
    w.appendChild(inc);
    reg(id, () => {
      val.textContent = ptext(id, gp(id));
      val.setAttribute('aria-label', `${aria}: ${val.textContent}`);
    });
    return w;
  };
  const field = (label, control, cls) => {
    const f = seqEl('div', 'sq-field' + (cls ? ' ' + cls : ''));
    f.appendChild(seqEl('span', 's2-micro-lbl sq-field-lbl', label));
    f.appendChild(control);
    return f;
  };
  // A titled group of controls. Its title folds it; `shut` starts it folded on small screens.
  const pane = (title, cls, shut) => {
    const p = seqEl('section', 'sq-pane ' + cls);
    const head = seqBtn('sq-pane-title', title);
    const body = seqEl('div', 'sq-pane-body');
    const set = (open) => {
      p.classList.toggle('is-shut', !open);
      head.setAttribute('aria-expanded', open ? 'true' : 'false');
    };
    head.addEventListener('click', () => set(p.classList.contains('is-shut')));
    set(!(shut && narrow.matches));
    p.appendChild(head);
    p.appendChild(body);
    return { el: p, body, set };
  };
  const knob = (el, id, label, size, color) => {
    placed.add(id);
    return kit.mountParamKnob(el, id, { label, size, color, format: (v) => ptext(id, v) });
  };
  // A control for parameter `id` picked from its Rust metadata: switch, menu, stepper or knob.
  const auto = (id, label, color) => {
    const meta = PARAM_META[id];
    if (!meta) return null;
    if (meta.type === 'bool') return pCheck(id, label);
    if (meta.type === 'enum') {
      const names = Array.from({ length: Math.round(meta.max) + 1 }, (_, v) => ptext(id, v));
      return field(label, pSel(id, names, meta.name));
    }
    if (meta.type === 'int') return field(label, pStep(id, meta.name));
    const cell = seqEl('div', 'sq-auto-knob');
    knob(cell, id, label, 40, color);
    return cell;
  };
  // Gives every Rust parameter named `prefix`... that the page has not placed yet a control in the pane
  // whose key prefix matches first (`routes`: [key prefix, pane]); panes left empty stay hidden.
  // `paneOf(id)`, when given, picks the pane instead of the key prefixes.
  const dropIns = (prefix, routes, color, paneOf) => {
    Object.keys(SEQ_ID).forEach((key) => {
      const id = SEQ_ID[key];
      const meta = PARAM_META[id];
      if (!key.startsWith(prefix + '_') || /_(ON|SLOT|PLAY|BASE|NOTES)$/.test(key) || placed.has(id) || !meta) return;
      const word = prefix[0] + prefix.slice(1).toLowerCase() + ' ';
      if (!meta.name.startsWith(word)) return;
      const route = paneOf ? [key, paneOf(id)] : routes.find(([p]) => key.startsWith(p));
      const ctl = route && route[1] && auto(id, meta.name.slice(word.length).toUpperCase(), color);
      if (!ctl) return;
      ctl.dataset.param = String(id);
      route[1].body.appendChild(ctl);
    });
    routes.forEach(([, p]) => (p.el.hidden = !p.body.children.length));
  };

  // The slot rail of a module: bank menu, 12 slots with their launch buttons, slot actions.
  const slotRail = (kind, what, bankSel) => {
    const lower = what.toLowerCase();
    const el = seqEl('aside', `sq-rail sq-rail-${lower}`);
    el.setAttribute('aria-label', `${what} slots`);
    const list = seqEl('div', `sq-slots sq-${lower}-slots`);
    list.setAttribute('role', 'list');
    const more = seqBtn('sq-rail-more', 'BANK', `${what} bank and slot actions`);
    const extra = seqEl('div', 'sq-rail-extra');
    const head = seqEl('div', 'sq-rail-head');
    head.appendChild(field('BANK', withArrows(bankSel), 'sq-wide'));
    const ops = seqEl('div', 'sq-ops');
    extra.appendChild(head);
    extra.appendChild(ops);
    const open = (on) => {
      el.classList.toggle('is-open', on);
      more.setAttribute('aria-expanded', on ? 'true' : 'false');
    };
    more.addEventListener('click', () => open(!el.classList.contains('is-open')));
    open(false);
    el.appendChild(list);
    el.appendChild(more);
    el.appendChild(extra);
    const slots = [];
    for (let i = 0; i < SEQ_ID.SLOTS; i++) {
      const s = seqEl('div', 'sq-slot');
      s.setAttribute('role', 'listitem');
      const pick = seqBtn('sq-slot-main', '', `${what} slot ${i + 1}`);
      pick.appendChild(seqEl('span', 'sq-slot-num', String(i + 1)));
      const name = seqEl('span', 'sq-slot-name');
      pick.appendChild(name);
      const play = seqBtn('sq-slot-play', '', `Play ${lower} slot ${i + 1}`);
      s.appendChild(pick);
      s.appendChild(play);
      list.appendChild(s);
      slots.push({ el: s, pick, name, play });
    }
    // Marks the selected and the sounding slot and keeps the selected one in view.
    // `runs`: per slot, 1 when it plays (seq_rail_playing).
    const mark = (activeSlot, runs) => {
      slots.forEach((sl, i) => {
        const on = i === activeSlot;
        const run = runs[i] > 0;
        const was = sl.el.classList.contains('is-active');
        sl.el.classList.toggle('is-active', on);
        sl.el.classList.toggle('is-playing', run);
        sl.pick.setAttribute('aria-current', on ? 'true' : 'false');
        sl.play.textContent = run ? '■' : '▶';
        sl.play.setAttribute('aria-label', `${run ? 'Stop' : 'Play'} ${lower} slot ${i + 1}`);
        sl.play.title = sl.play.getAttribute('aria-label');
        if (on && !was && list.scrollWidth > list.clientWidth) list.scrollTo({ left: sl.el.offsetLeft - (list.clientWidth - sl.el.offsetWidth) / 2 });
      });
    };
    return { el, list, ops, slots, mark, kind };
  };

  // ---------- frame ----------
  const root = seqEl('section', 's2-panel sq-root');
  root.dataset.section = 'seq';
  root.dataset.mode = 'clip';
  root.setAttribute('aria-label', 'Clip and arpeggiator');
  const head = seqEl('div', 's2-panel-head sq-head');
  // The page names the module it shows with its enable LED; the nav tabs pick the module (one entry each).
  const tabBtns = {};
  const mkTab = (mode, label, onId) => {
    const w = seqEl('div', 'sq-tab sq-tab-' + mode);
    const led = seqBtn('s2-led-btn sq-led', '', `Enable ${label}`);
    led.addEventListener('click', () => host.setParam(onId, gp(onId) >= 0.5 ? 0 : 1, true));
    reg(onId, () => {
      const on = gp(onId) >= 0.5;
      led.classList.toggle('is-on', on);
      led.setAttribute('aria-pressed', on ? 'true' : 'false');
      w.classList.toggle('is-enabled', on);
    });
    const b = seqEl('span', 'sq-tab-btn', label);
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
  const modsBtn = seqBtn('s2-toggle sq-mods', 'ENV / LFO', 'Show the macros, envelopes and LFOs under this page');
  head.appendChild(modsBtn);
  root.appendChild(head);
  let statusTimer = 0;
  const say = (text) => {
    status.textContent = text;
    clearTimeout(statusTimer);
    statusTimer = setTimeout(() => (status.textContent = ''), 4000);
  };

  // Wide screens: the modulator row under the page gives its height to the clip editor unless asked for.
  const modsOn = { clip: false, arp: true };
  const syncMods = () => {
    const on = modsOn[root.dataset.mode];
    modsBtn.classList.toggle('is-active', on);
    modsBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    const rack = root.closest('.synth-rack');
    if (!rack) return;
    rack.toggleAttribute('data-seq-mods', on);
    rack.setAttribute('data-seq-mode', root.dataset.mode);
  };
  modsBtn.addEventListener('click', () => {
    modsOn[root.dataset.mode] = !modsOn[root.dataset.mode];
    syncMods();
    fitStage();
  });

  // Small screens: the clip editor takes the height between the page top and the keyboard, so the
  // roll and its toolbar are in reach without scrolling the page.
  function fitStage() {
    if (!root.isConnected || root.offsetParent === null) return;
    const zoom = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ui-zoom')) || 1;
    let floor = window.innerHeight;
    document.querySelectorAll('.keyboard-dock, .kb-play-area, .nav-groups, .mod-tray.is-open').forEach((el) => {
      const pos = getComputedStyle(el).position;
      const r = el.getBoundingClientRect();
      if ((pos === 'fixed' || pos === 'sticky') && r.height > 0) floor = Math.min(floor, r.top);
    });
    const top = root.getBoundingClientRect().top + window.scrollY;
    root.style.setProperty('--sq-h', Math.max(220, Math.round((floor - top - 6) / zoom)) + 'px');
    if (ctx.drawRoll) ctx.drawRoll();
  }

  function showMode(mode) {
    root.dataset.mode = mode === 'arp' ? 'arp' : 'clip';
    Object.keys(tabBtns).forEach((k) => {
      const on = k === root.dataset.mode;
      tabBtns[k].classList.toggle('is-active', on);
      tabBtns[k].hidden = !on;
    });
    syncMods();
    fitStage();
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
  const applySlot = (k) => host.seqApply('seq_apply_slot', k);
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
      const n = window.prompt(`${what} bank name`, sqText('seq_bank_save_name', k));
      if (n && n.trim() && sq('seq_bank_save', k, host.seqTextIn(n.trim()))) say(`${what} bank "${n.trim()}" saved`);
    } else if (v === 'a:delete') {
      if (!sq('seq_bank_is_user', k)) say('Load one of your own banks first');
      else if (window.confirm(`Delete the ${what.toLowerCase()} bank \"${title()}\"?`)) say(sq('seq_bank_delete', k) ? 'User bank deleted' : 'Load one of your own banks first');
    }
    save();
  }

  // ---------- host events ----------
  let pullQueued = false;
  let bankDirty = 0;
  let bankSyncQueued = false;
  function syncAll() {
    syncers.forEach((fns) => fns.forEach((fn) => fn()));
    if (ctx.pullBanks) ctx.pullBanks();
  }
  function renderFrame(t) {
    if (ctx.clipRenderFrame) ctx.clipRenderFrame(t);
    if (ctx.arpRenderFrame) ctx.arpRenderFrame(t);
  }

  function start() {
    parent.appendChild(root);
    host.on('param', (id, val) => {
      const fns = syncers.get(id);
      if (fns) for (let i = 0; i < fns.length; i++) fns[i]();
      const k = host.seqWriting ? 0 : sq('seq_edit', id, val);
      if (!k) return;
      if (k === 3) {
        if (pullQueued) return;
        pullQueued = true;
        Promise.resolve().then(() => {
          pullQueued = false;
          if (ctx.pullBanks) ctx.pullBanks();
        });
        return;
      }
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
    host.on('refresh', syncAll);
    host.on('preset', syncAll);
    if (ctx.initClip) ctx.initClip();
    window.addEventListener('resize', fitStage);
    window.addEventListener('load', fitStage);
    if (typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(fitStage);
      document.querySelectorAll('.keyboard-dock, .kb-play-area, .app-header, .app-nav, .nav-groups, .mod-tray').forEach((el) => ro.observe(el));
    }
    requestAnimationFrame(fitStage);
    storeReadBytes(SEQ_STORE_FILE)
      .then((buf) => {
        if (buf) {
          if (!host.seqBlobLoad(new Uint8Array(buf))) throw new Error('unreadable bank store');
          if (ctx.onStoreLoaded) ctx.onStoreLoaded();
        }
        storeReady = true;
        save();
      })
      .catch(() => say('Saved banks could not be read: changes will not be stored this session'));
  }

  const ctx = {
    host,
    kit,
    parent,
    root,
    el: root,
    reg,
    gp,
    sq,
    sqText,
    ptext,
    sqState,
    sqSet,
    active,
    slotName,
    slotOp,
    save,
    say,
    pSel,
    withArrows,
    pCheck,
    pStep,
    field,
    pane,
    knob,
    dropIns,
    slotRail,
    narrow,
    fitStage,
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

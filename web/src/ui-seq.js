// ARP and CLIP modules laid out like the reference synth: arp panes + 12 arp slots, clip settings + piano roll + 12 clip slots.

import { PARAM_META } from './params.js';
import {
  SEQ_ID,
  SEQ_CLIP_NOTES,
  SEQ_SLOTS,
  SEQ_SHAPE_NAMES,
  SEQ_RANGE_SHAPE_NAMES,
  SEQ_RATE_NAMES,
  SEQ_QUANT_NAMES,
  SEQ_CLIP_MODE_NAMES,
  SEQ_CLIP_TIME_NAMES,
  SEQ_CLIP_RATE_NAMES,
  SEQ_KB_SPAN_NAMES,
  SEQ_ARP_SLOT_DEFAULTS,
  SEQ_ARP_SLOT_IDS,
  SEQ_CLIP_SETTING_DEFAULTS,
  SEQ_CLIP_SETTING_IDS,
  SEQ_ARP_BANKS,
  SEQ_CLIP_BANKS,
  seqPackNote,
  seqUnpackNote,
  seqEncodeMidi,
  seqDecodeMidi,
} from './seq-data.js';

const SEQ_STORE_KEY = 'bass-synth-seq-v1';
const SEQ_NOTE_NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
const SEQ_IS_BLACK = [false, true, false, true, false, false, true, false, true, false, true, false];
const seqNoteName = (n) => SEQ_NOTE_NAMES[n % 12] + (Math.floor(n / 12) - 1);
const seqClone = (x) => JSON.parse(JSON.stringify(x));
const seqEl = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
const seqBtn = (cls, text, title) => {
  const b = seqEl('button', cls, text);
  b.type = 'button';
  if (title) {
    b.title = title;
    b.setAttribute('aria-label', title);
  }
  return b;
};
const seqClipFromFactory = (c) => ({
  name: c.name,
  genre: c.genre || '',
  bpm: c.bpm || 0,
  notes: seqClone(c.notes),
  set: { ...SEQ_CLIP_SETTING_DEFAULTS, 1930: c.len },
});
const seqEmptyClip = () => ({ name: '', genre: '', bpm: 0, notes: [], set: { ...SEQ_CLIP_SETTING_DEFAULTS } });
const seqEmptyArp = () => ({ name: '', params: { ...SEQ_ARP_SLOT_DEFAULTS } });
const seqFill = (slots, make) => {
  const out = slots.slice(0, SEQ_SLOTS);
  while (out.length < SEQ_SLOTS) out.push(make());
  return out;
};
const seqSortNotes = (notes) => notes.slice().sort((a, b) => a.s - b.s || a.p - b.p);
const seqSameNotes = (a, b) => {
  if (a.length !== b.length) return false;
  const x = seqSortNotes(a);
  const y = seqSortNotes(b);
  for (let i = 0; i < x.length; i++) {
    if (x[i].s !== y[i].s || x[i].l !== y[i].l || x[i].p !== y[i].p || x[i].v !== y[i].v) return false;
  }
  return true;
};

export function mountSeqUi(parent, engine, kit) {
  const syncers = new Map();
  const reg = (id, fn) => {
    if (!syncers.has(id)) syncers.set(id, []);
    syncers.get(id).push(fn);
    fn();
  };
  const gp = (id) => engine.getParam(id);

  // ---------- persistent bank state ----------
  let store = {};
  try {
    store = JSON.parse(localStorage.getItem(SEQ_STORE_KEY) || '{}') || {};
  } catch (_) {
    store = {};
  }
  const arp = store.arp && Array.isArray(store.arp.slots)
    ? store.arp
    : { bank: SEQ_ARP_BANKS[0].name, mod: false, active: 0, editAll: false, slots: seqClone(SEQ_ARP_BANKS[0].slots) };
  const clip = store.clip && Array.isArray(store.clip.slots)
    ? store.clip
    : { bank: SEQ_CLIP_BANKS[0].name, mod: false, active: 0, editAll: false, slots: SEQ_CLIP_BANKS[0].slots.map(seqClipFromFactory) };
  arp.slots = seqFill(arp.slots, seqEmptyArp);
  clip.slots = seqFill(clip.slots, seqEmptyClip);
  arp.active = Math.max(0, Math.min(SEQ_SLOTS - 1, arp.active | 0));
  clip.active = Math.max(0, Math.min(SEQ_SLOTS - 1, clip.active | 0));
  const user = store.user || {};
  user.arpBanks = user.arpBanks || {};
  user.clipBanks = user.clipBanks || {};
  user.clips = user.clips || {};
  let saveTimer = 0;
  const save = () => {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      try {
        localStorage.setItem(SEQ_STORE_KEY, JSON.stringify({ arp, clip, user }));
      } catch (_) {}
    }, 300);
  };

  // ---------- small bound controls ----------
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
      const n = sel.options.length;
      let i = sel.selectedIndex;
      for (let k = 0; k < n; k++) {
        i = (i + d + n) % n;
        if (!sel.options[i].disabled && sel.options[i].value !== '') break;
      }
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
    if (root.dataset.mode === 'clip') roll.draw();
  }

  // =====================================================================
  // ARP
  // =====================================================================
  const arpEl = seqEl('div', 'sq-arp');
  root.appendChild(arpEl);
  const arpPanes = seqEl('div', 'sq-arp-panes');
  arpEl.appendChild(arpPanes);

  const rateText = (ids) => {
    const [mode, idx, hz, trip, dot] = ids;
    if (gp(mode) >= 0.5) return gp(hz).toFixed(gp(hz) < 10 ? 2 : 1) + ' Hz';
    return SEQ_RATE_NAMES[Math.round(gp(idx))] + (gp(trip) >= 0.5 ? 'T' : '') + (gp(dot) >= 0.5 ? '.' : '');
  };
  const arpSlotLabel = (s) => {
    const p = s.params;
    const rate = p[1901] >= 0.5 ? Number(p[1903]).toFixed(1) + ' Hz' : SEQ_RATE_NAMES[p[1902] | 0] + (p[1904] >= 0.5 ? 'T' : '') + (p[1905] >= 0.5 ? '.' : '');
    return { name: s.name || SEQ_SHAPE_NAMES[p[1900] | 0] || 'Up', rate };
  };

  // GLOBAL
  const aGlobal = pane('GLOBAL', 'sq-pane-global');
  const arpBankSel = seqEl('select', 's2-select sq-sel sq-bank-sel');
  arpBankSel.setAttribute('aria-label', 'Arp bank');
  aGlobal.body.appendChild(field('BANK', withArrows(arpBankSel), 'sq-wide'));
  aGlobal.body.appendChild(field('LAUNCH QUANT', pSel(SEQ_ID.ARP_LAUNCH_QUANT, SEQ_QUANT_NAMES, 'Arp launch quantise')));
  const arpEditAll = seqBtn('s2-toggle is-purple sq-edit-all', 'EDIT ALL', 'Apply arp edits to all 12 slots');
  arpEditAll.addEventListener('click', () => {
    arp.editAll = !arp.editAll;
    syncArpBank();
    save();
  });
  aGlobal.body.appendChild(field('EDIT ALL', arpEditAll));
  arpPanes.appendChild(aGlobal.el);

  // PATTERN
  const aPattern = pane('PATTERN', 'sq-pane-pattern');
  aPattern.body.appendChild(field('SHAPE', withArrows(pSel(SEQ_ID.ARP_SHAPE, SEQ_SHAPE_NAMES, 'Arp shape')), 'sq-wide'));
  const rateRow = seqEl('div', 'sq-rate-row');
  const rateMode = seqEl('div', 'sq-seg');
  const bpmBtn = seqBtn('sq-seg-btn', 'BPM', 'Rate synced to tempo');
  const hzBtn = seqBtn('sq-seg-btn', 'HZ', 'Rate in Hertz');
  bpmBtn.addEventListener('click', () => engine.setParam(SEQ_ID.ARP_RATE_HZ_MODE, 0, true));
  hzBtn.addEventListener('click', () => engine.setParam(SEQ_ID.ARP_RATE_HZ_MODE, 1, true));
  rateMode.appendChild(bpmBtn);
  rateMode.appendChild(hzBtn);
  rateRow.appendChild(rateMode);
  const rateKnobs = seqEl('div', 'sq-rate-knobs');
  const syncKnob = kit.mountParamKnob(rateKnobs, SEQ_ID.ARP_RATE, { label: 'RATE', size: 40, color: '#b25efc', format: (v) => SEQ_RATE_NAMES[Math.round(v)] });
  const hzKnob = kit.mountParamKnob(rateKnobs, SEQ_ID.ARP_RATE_HZ, { label: 'RATE', size: 40, color: '#b25efc', format: (v) => v.toFixed(v < 10 ? 2 : 1) + ' Hz' });
  rateRow.appendChild(rateKnobs);
  const rateVal = seqEl('span', 'sq-value sq-rate-val');
  rateRow.appendChild(rateVal);
  const tripBtn = seqBtn('s2-toggle is-purple sq-trip', 'TRIP', 'Triplet rate');
  const dotBtn = seqBtn('s2-toggle is-purple sq-dot', 'DOT', 'Dotted rate');
  // TRIP and DOT exclude each other, as on a note-value selector
  tripBtn.addEventListener('click', () => {
    const on = gp(SEQ_ID.ARP_TRIP) >= 0.5;
    engine.pushUndo();
    if (!on) engine.setParam(SEQ_ID.ARP_DOT, 0, false);
    engine.setParam(SEQ_ID.ARP_TRIP, on ? 0 : 1, false);
  });
  dotBtn.addEventListener('click', () => {
    const on = gp(SEQ_ID.ARP_DOT) >= 0.5;
    engine.pushUndo();
    if (!on) engine.setParam(SEQ_ID.ARP_TRIP, 0, false);
    engine.setParam(SEQ_ID.ARP_DOT, on ? 0 : 1, false);
  });
  rateRow.appendChild(tripBtn);
  rateRow.appendChild(dotBtn);
  aPattern.body.appendChild(rateRow);
  const syncRate = () => {
    const hz = gp(SEQ_ID.ARP_RATE_HZ_MODE) >= 0.5;
    bpmBtn.classList.toggle('is-active', !hz);
    hzBtn.classList.toggle('is-active', hz);
    syncKnob.el.style.display = hz ? 'none' : '';
    hzKnob.el.style.display = hz ? '' : 'none';
    tripBtn.classList.toggle('is-active', gp(SEQ_ID.ARP_TRIP) >= 0.5);
    dotBtn.classList.toggle('is-active', gp(SEQ_ID.ARP_DOT) >= 0.5);
    tripBtn.disabled = hz;
    dotBtn.disabled = hz;
    rateVal.textContent = rateText([1901, 1902, 1903, 1904, 1905]);
  };
  [1901, 1902, 1903, 1904, 1905].forEach((id) => reg(id, syncRate));
  arpPanes.appendChild(aPattern.el);

  // TRANSPOSE
  const aTrans = pane('TRANSPOSE', 'sq-pane-trans');
  aTrans.body.appendChild(field('RANGE SHAPE', withArrows(pSel(SEQ_ID.ARP_RANGE_SHAPE, SEQ_RANGE_SHAPE_NAMES, 'Transpose range shape')), 'sq-wide'));
  aTrans.body.appendChild(field('SHIFT', pStep(SEQ_ID.ARP_SHIFT, (v) => (v > 0 ? '+' : '') + v, 'Transpose shift')));
  aTrans.body.appendChild(field('RANGE', pStep(SEQ_ID.ARP_RANGE, null, 'Transpose range')));
  arpPanes.appendChild(aTrans.el);

  // PLAYBACK
  const aPlay = pane('PLAYBACK', 'sq-pane-play');
  const playBtns = seqEl('div', 'sq-play-btns');
  const mkParamToggle = (id, label, title) => {
    const b = seqBtn('s2-toggle is-purple', label, title);
    b.addEventListener('click', () => engine.setParam(id, gp(id) >= 0.5 ? 0 : 1, true));
    reg(id, () => {
      b.classList.toggle('is-active', gp(id) >= 0.5);
      b.setAttribute('aria-pressed', gp(id) >= 0.5 ? 'true' : 'false');
    });
    return b;
  };
  playBtns.appendChild(mkParamToggle(SEQ_ID.ARP_LATCH, 'LATCH', 'Keep notes playing after the keys are released'));
  playBtns.appendChild(mkParamToggle(SEQ_ID.ARP_THRU, 'THRU', 'Also play the incoming notes'));
  playBtns.appendChild(mkParamToggle(SEQ_ID.ARP_CHANCE_PRE, 'PRE', 'Apply CHANCE before the shape advances'));
  aPlay.body.appendChild(playBtns);
  const playKnobs = seqEl('div', 'sq-knobs');
  kit.mountParamKnob(playKnobs, SEQ_ID.ARP_OFFSET, { label: 'OFFSET', size: 38, color: '#b25efc', format: (v) => String(Math.round(v)) });
  kit.mountParamKnob(playKnobs, SEQ_ID.ARP_REPEATS, { label: 'REPEATS', size: 38, color: '#b25efc', format: (v) => (Math.round(v) === 0 ? 'inf' : String(Math.round(v))) });
  kit.mountParamKnob(playKnobs, SEQ_ID.ARP_GATE, { label: 'GATE', size: 38, color: '#b25efc', format: (v) => String(Math.round(v * 100)) });
  kit.mountParamKnob(playKnobs, SEQ_ID.ARP_CHANCE, { label: 'CHANCE', size: 38, color: '#b25efc', format: (v) => String(Math.round(v * 100)) });
  aPlay.body.appendChild(playKnobs);
  arpPanes.appendChild(aPlay.el);

  // RETRIGGER
  const aRetrig = pane('RETRIGGER', 'sq-pane-retrig');
  aRetrig.body.appendChild(pCheck(SEQ_ID.ARP_RT_LAUNCH, 'LAUNCH'));
  const rtRate = seqEl('div', 'sq-inline');
  rtRate.appendChild(pCheck(SEQ_ID.ARP_RT_RATE_ON, 'RATE'));
  rtRate.appendChild(pSel(SEQ_ID.ARP_RT_RATE, SEQ_RATE_NAMES, 'Retrigger rate'));
  aRetrig.body.appendChild(rtRate);
  const rtNote = seqEl('div', 'sq-inline');
  rtNote.appendChild(pCheck(SEQ_ID.ARP_RT_NOTE, 'NOTE'));
  rtNote.appendChild(pCheck(SEQ_ID.ARP_RT_FIRST, 'FIRST'));
  aRetrig.body.appendChild(rtNote);
  arpPanes.appendChild(aRetrig.el);

  // VELOCITY
  const aVel = pane('VELOCITY', 'sq-pane-vel');
  const velChecks = seqEl('div', 'sq-inline');
  velChecks.appendChild(pCheck(SEQ_ID.ARP_VEL_ON, 'ON'));
  velChecks.appendChild(pCheck(SEQ_ID.ARP_VEL_RETRIG, 'RETRIG'));
  aVel.body.appendChild(velChecks);
  const velKnobs = seqEl('div', 'sq-knobs');
  kit.mountParamKnob(velKnobs, SEQ_ID.ARP_VEL_DECAY, { label: 'DECAY', size: 38, color: '#b25efc', format: (v) => String(Math.round(v * 100)) });
  kit.mountParamKnob(velKnobs, SEQ_ID.ARP_VEL_TARGET, { label: 'TARGET', size: 38, color: '#b25efc', format: (v) => String(Math.round(v * 127)) });
  aVel.body.appendChild(velKnobs);
  reg(SEQ_ID.ARP_VEL_ON, () => aVel.el.classList.toggle('is-off', gp(SEQ_ID.ARP_VEL_ON) < 0.5));
  arpPanes.appendChild(aVel.el);

  // arp slots
  const arpSlotsEl = seqEl('div', 'sq-slots sq-arp-slots');
  arpEl.appendChild(arpSlotsEl);
  const arpSlotEls = [];
  for (let i = 0; i < SEQ_SLOTS; i++) {
    const s = seqEl('div', 'sq-slot');
    const pick = seqBtn('sq-slot-main', '', `Arp slot ${i + 1}`);
    const num = seqEl('span', 'sq-slot-num', String(i + 1));
    const name = seqEl('span', 'sq-slot-name');
    const rate = seqEl('span', 'sq-slot-sub');
    pick.appendChild(num);
    pick.appendChild(name);
    pick.appendChild(rate);
    const play = seqBtn('sq-slot-play', '▶', `Play arp slot ${i + 1}`);
    pick.addEventListener('click', () => selectArp(i, true));
    play.addEventListener('click', () => {
      engine.ensureRunning().catch(() => {});
      const on = gp(SEQ_ID.ARP_ON) >= 0.5;
      if (on && arp.active === i) {
        engine.setParam(SEQ_ID.ARP_ON, 0, true);
      } else {
        selectArp(i, true);
        if (!on) engine.setParam(SEQ_ID.ARP_ON, 1, false);
      }
    });
    s.appendChild(pick);
    s.appendChild(play);
    arpSlotsEl.appendChild(s);
    arpSlotEls.push({ el: s, name, rate, play });
  }
  const arpOps = seqEl('div', 'sq-ops');
  arpEl.appendChild(arpOps);
  let arpClipboard = null;
  const op = (parentEl, label, title, fn) => {
    const b = seqBtn('s2-toggle sq-op', label, title);
    b.addEventListener('click', fn);
    parentEl.appendChild(b);
    return b;
  };
  op(arpOps, 'RENAME', 'Rename this arp', () => {
    const cur = arp.slots[arp.active];
    const txt = window.prompt('Arp name', arpSlotLabel(cur).name);
    if (txt == null) return;
    cur.name = txt.trim().slice(0, 24);
    arp.mod = true;
    syncArpBank();
    save();
  });
  op(arpOps, 'COPY', 'Copy this arp', () => {
    arpClipboard = seqClone(arp.slots[arp.active]);
    say('Arp copied');
  });
  op(arpOps, 'PASTE', 'Paste the copied arp into this slot', () => {
    if (!arpClipboard) return say('Copy an arp first');
    arp.slots[arp.active] = seqClone(arpClipboard);
    arp.mod = true;
    pushArp(arp.active, true);
  });
  op(arpOps, 'ERASE', 'Reset this slot to the init arp', () => {
    arp.slots[arp.active] = seqEmptyArp();
    arp.mod = true;
    pushArp(arp.active, true);
  });
  const arpHint = seqEl('span', 'sq-hint', 'Hold keys to arpeggiate. LATCH keeps them going; a playing CLIP also feeds the arp.');
  arpOps.appendChild(arpHint);

  let arpWriting = false;
  function pushArp(i, undo) {
    if (undo) engine.pushUndo();
    arpWriting = true;
    const s = arp.slots[i];
    SEQ_ARP_SLOT_IDS.forEach((id) => {
      const v = s.params[id] == null ? SEQ_ARP_SLOT_DEFAULTS[id] : s.params[id];
      if (gp(id) !== v) engine.setParam(id, v, false);
    });
    if (Math.round(gp(SEQ_ID.ARP_SLOT)) !== i) engine.setParam(SEQ_ID.ARP_SLOT, i, false);
    arpWriting = false;
    arp.active = i;
    syncArpBank();
    save();
  }
  function selectArp(i, undo) {
    if (i === arp.active) return syncArpBank();
    pushArp(i, undo);
  }
  function pullArp() {
    const slotIdx = Math.max(0, Math.min(SEQ_SLOTS - 1, Math.round(gp(SEQ_ID.ARP_SLOT))));
    arp.active = slotIdx;
    const s = arp.slots[slotIdx];
    SEQ_ARP_SLOT_IDS.forEach((id) => {
      const v = gp(id);
      if (Math.abs((s.params[id] == null ? NaN : s.params[id]) - v) > 1e-6) {
        s.params[id] = v;
        arp.mod = true;
      }
    });
    syncArpBank();
  }
  function fillBankSel(sel, factory, userBanks, state, saveLabel) {
    sel.innerHTML = '';
    const cur = seqEl('option', '', state.bank + (state.mod ? ' *' : ''));
    cur.value = '';
    sel.appendChild(cur);
    const fg = seqEl('optgroup');
    fg.label = 'Factory';
    factory.forEach((b, i) => {
      const o = seqEl('option', '', b.name);
      o.value = 'f:' + i;
      fg.appendChild(o);
    });
    sel.appendChild(fg);
    const names = Object.keys(userBanks).sort();
    if (names.length) {
      const ug = seqEl('optgroup');
      ug.label = 'User';
      names.forEach((n) => {
        const o = seqEl('option', '', n);
        o.value = 'u:' + n;
        ug.appendChild(o);
      });
      sel.appendChild(ug);
    }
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
  function syncArpBank() {
    fillBankSel(arpBankSel, SEQ_ARP_BANKS, user.arpBanks, arp, 'Save Arp Bank…');
    arpEditAll.classList.toggle('is-active', !!arp.editAll);
    arpEditAll.setAttribute('aria-pressed', arp.editAll ? 'true' : 'false');
    const on = gp(SEQ_ID.ARP_ON) >= 0.5;
    arp.slots.forEach((s, i) => {
      const lbl = arpSlotLabel(s);
      arpSlotEls[i].name.textContent = lbl.name;
      arpSlotEls[i].rate.textContent = lbl.rate;
      arpSlotEls[i].el.classList.toggle('is-active', i === arp.active);
      arpSlotEls[i].el.classList.toggle('is-playing', on && i === arp.active);
      arpSlotEls[i].play.textContent = on && i === arp.active ? '■' : '▶';
    });
  }
  function bankAction(sel, state, factory, userBanks, make, fromFactory, apply, what) {
    const v = sel.value;
    if (!v) return;
    if (v.startsWith('f:')) {
      const b = factory[Number(v.slice(2))];
      state.slots = seqFill(b.slots.map(fromFactory), make);
      state.bank = b.name;
      state.mod = false;
      apply(0);
      say(`${what} bank "${b.name}" loaded`);
    } else if (v.startsWith('u:')) {
      const n = v.slice(2);
      state.slots = seqFill(seqClone(userBanks[n]), make);
      state.bank = n;
      state.mod = false;
      apply(0);
      say(`${what} bank "${n}" loaded`);
    } else if (v === 'a:init') {
      state.slots = seqFill([], make);
      state.bank = 'Init';
      state.mod = false;
      apply(0);
    } else if (v === 'a:save') {
      const n = window.prompt(`${what} bank name`, state.mod && !factory.some((b) => b.name === state.bank) ? state.bank : 'My ' + what + ' Bank');
      if (n && n.trim()) {
        userBanks[n.trim()] = seqClone(state.slots);
        state.bank = n.trim();
        state.mod = false;
        say(`${what} bank "${n.trim()}" saved`);
      }
    } else if (v === 'a:delete') {
      if (userBanks[state.bank]) {
        delete userBanks[state.bank];
        state.mod = true;
        say('User bank deleted');
      } else {
        say('Load one of your own banks first');
      }
    }
    save();
  }
  arpBankSel.addEventListener('change', () => {
    bankAction(arpBankSel, arp, SEQ_ARP_BANKS, user.arpBanks, seqEmptyArp, seqClone, (i) => pushArp(i, true), 'Arp');
    syncArpBank();
  });
  reg(SEQ_ID.ARP_ON, syncArpBank);

  // =====================================================================
  // CLIP
  // =====================================================================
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
    clip.editAll = !clip.editAll;
    syncClipBank();
    save();
  });
  cGlobal.body.appendChild(field('EDIT ALL', clipEditAll));
  clipSide.appendChild(cGlobal.el);

  const cSet = pane('CLIP SETTINGS', 'sq-pane-cset');
  const clipSel = seqEl('select', 's2-select sq-sel sq-clip-sel');
  clipSel.setAttribute('aria-label', 'Clip');
  cSet.body.appendChild(field('CLIP', withArrows(clipSel), 'sq-wide'));
  const lenFmt = (v) => `${Math.floor(v / 16)}. ${Math.floor((v % 16) / 4)}. ${v % 4}`;
  cSet.body.appendChild(field('LENGTH', pStep(SEQ_ID.CLIP_LENGTH, lenFmt, 'Clip length in 16ths')));
  cSet.body.appendChild(field('KB SPAN', pSel(SEQ_ID.CLIP_KB_SPAN, SEQ_KB_SPAN_NAMES, 'Keyboard span')));
  cSet.body.appendChild(field('TRANS', pStep(SEQ_ID.CLIP_TRANS, (v) => (v > 0 ? '+' : '') + v, 'Clip transpose')));
  cSet.body.appendChild(field('MODE', pSel(SEQ_ID.CLIP_MODE, SEQ_CLIP_MODE_NAMES, 'Clip play mode')));
  const timeField = field('TIME', pSel(SEQ_ID.CLIP_TIME, SEQ_CLIP_TIME_NAMES, 'Random slice time'));
  cSet.body.appendChild(timeField);
  reg(SEQ_ID.CLIP_MODE, () => {
    const m = Math.round(gp(SEQ_ID.CLIP_MODE));
    timeField.classList.toggle('is-off', !(m >= 3 && m <= 6));
  });
  cSet.body.appendChild(field('RATE', pSel(SEQ_ID.CLIP_RATE, SEQ_CLIP_RATE_NAMES, 'Clip rate')));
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
  const rollBar = seqEl('div', 'sq-roll-bar');
  rollWrap.appendChild(rollBar);
  const gridSel = seqEl('select', 's2-select sq-sel sq-grid-sel');
  gridSel.setAttribute('aria-label', 'Grid size');
  [['1/32', 1], ['1/16', 2], ['1/8', 4], ['1/4', 8]].forEach(([t, v]) => {
    const o = seqEl('option', '', t);
    o.value = String(v);
    if (v === 2) o.selected = true;
    gridSel.appendChild(o);
  });
  rollBar.appendChild(gridSel);
  const foldBtn = seqBtn('s2-toggle is-green sq-fold', 'FOLD', 'Show only the notes in use');
  rollBar.appendChild(foldBtn);
  const fitBtn = seqBtn('s2-toggle sq-fit', 'FIT', 'Scroll to the notes');
  rollBar.appendChild(fitBtn);
  const upBtn = seqBtn('s2-step-btn sq-oct', '▲', 'Scroll up an octave');
  const downBtn = seqBtn('s2-step-btn sq-oct', '▼', 'Scroll down an octave');
  rollBar.appendChild(upBtn);
  rollBar.appendChild(downBtn);
  const delBtn = seqBtn('s2-toggle sq-del', 'DEL', 'Delete the selected note');
  rollBar.appendChild(delBtn);
  const clearBtn = seqBtn('s2-toggle sq-clear', 'CLEAR', 'Erase all notes of this clip');
  rollBar.appendChild(clearBtn);
  const impBtn = seqBtn('s2-toggle sq-midi-in', 'IMPORT MIDI', 'Load a .mid file into this clip');
  const expBtn = seqBtn('s2-toggle sq-midi-out', 'EXPORT MIDI', 'Save this clip as a .mid file');
  rollBar.appendChild(impBtn);
  rollBar.appendChild(expBtn);
  const countLbl = seqEl('span', 'sq-count');
  rollBar.appendChild(countLbl);
  const midiFile = seqEl('input');
  midiFile.type = 'file';
  midiFile.accept = '.mid,.midi,audio/midi';
  midiFile.style.display = 'none';
  midiFile.className = 'sq-midi-file';
  rollWrap.appendChild(midiFile);
  const canvas = seqEl('canvas', 'sq-roll');
  canvas.style.touchAction = 'none';
  canvas.setAttribute('role', 'application');
  canvas.setAttribute('aria-label', 'Clip piano roll');
  rollWrap.appendChild(canvas);

  const cur = () => clip.slots[clip.active];
  const lenTicks = () => Math.round(gp(SEQ_ID.CLIP_LENGTH)) * 2;

  let clipWriting = false;
  function writeClipNotes(undo) {
    const s = cur();
    s.notes = seqSortNotes(s.notes).slice(0, SEQ_CLIP_NOTES);
    if (undo) engine.pushUndo();
    clipWriting = true;
    for (let i = 0; i < SEQ_CLIP_NOTES; i++) {
      const v = seqPackNote(s.notes[i]);
      if (gp(SEQ_ID.CLIP_NOTE_BASE + i) !== v) engine.setParam(SEQ_ID.CLIP_NOTE_BASE + i, v, false);
    }
    clipWriting = false;
    clip.mod = true;
    syncClipBank();
    save();
  }
  function pushClip(i, undo) {
    if (undo) engine.pushUndo();
    clip.active = i;
    const s = cur();
    clipWriting = true;
    SEQ_CLIP_SETTING_IDS.forEach((id) => {
      const v = s.set[id] == null ? SEQ_CLIP_SETTING_DEFAULTS[id] : s.set[id];
      if (gp(id) !== v) engine.setParam(id, v, false);
    });
    s.notes = seqSortNotes(s.notes).slice(0, SEQ_CLIP_NOTES);
    for (let k = 0; k < SEQ_CLIP_NOTES; k++) {
      const v = seqPackNote(s.notes[k]);
      if (gp(SEQ_ID.CLIP_NOTE_BASE + k) !== v) engine.setParam(SEQ_ID.CLIP_NOTE_BASE + k, v, false);
    }
    clipWriting = false;
    roll.select(-1);
    roll.fit();
    syncClipBank();
    save();
  }
  function pullClip() {
    const s = cur();
    const notes = [];
    for (let i = 0; i < SEQ_CLIP_NOTES; i++) {
      const n = seqUnpackNote(gp(SEQ_ID.CLIP_NOTE_BASE + i));
      if (n) notes.push(n);
    }
    if (!seqSameNotes(notes, s.notes)) {
      s.notes = notes;
      clip.mod = true;
      roll.select(-1);
      roll.fit();
    }
    SEQ_CLIP_SETTING_IDS.forEach((id) => {
      const v = gp(id);
      if (s.set[id] !== v) {
        s.set[id] = v;
        clip.mod = true;
      }
    });
    syncClipBank();
  }

  // ----- piano roll canvas -----
  const roll = (() => {
    const KEYS_W = 38;
    const RULER_H = 18;
    const VEL_H = 46;
    let rowH = 14;
    let top = 55;
    let sel = -1;
    let fold = false;
    let playTick = -1;
    let drag = null;
    let lastTap = { t: 0, idx: -1 };
    const notes = () => cur().notes;

    const rowsFolded = () => {
      const set = new Set(notes().map((n) => n.p));
      return Array.from(set).sort((a, b) => b - a);
    };
    const geom = () => {
      const w = canvas.clientWidth || 300;
      const h = canvas.clientHeight || 260;
      const gridH = h - RULER_H - VEL_H;
      const folded = fold ? rowsFolded() : null;
      const rows = folded && folded.length ? folded : null;
      const rh = rows ? Math.max(rowH, Math.min(26, Math.floor(gridH / rows.length))) : rowH;
      return { w, h, gridH, rows, rh, visible: Math.ceil(gridH / rh), gw: w - KEYS_W, len: Math.max(2, lenTicks()) };
    };
    const pitchAtRow = (g, r) => (g.rows ? (r < g.rows.length ? g.rows[r] : -1) : top - r);
    const rowOfPitch = (g, p) => (g.rows ? g.rows.indexOf(p) : top - p);
    const xOfTick = (g, t) => KEYS_W + (t / g.len) * g.gw;
    const tickOfX = (g, x) => ((x - KEYS_W) / g.gw) * g.len;

    function fit() {
      const ns = notes();
      const g = geom();
      if (!ns.length) {
        top = Math.max(g.visible - 1, Math.min(127, 36 + Math.floor(g.visible / 2)));
        return draw();
      }
      let lo = 127;
      let hi = 0;
      ns.forEach((n) => {
        lo = Math.min(lo, n.p);
        hi = Math.max(hi, n.p);
      });
      const mid = (lo + hi) / 2;
      top = Math.round(Math.max(hi + 1, mid + g.visible / 2 - 0.5));
      top = Math.max(g.visible - 1, Math.min(127, top));
      draw();
    }

    function draw() {
      if (!canvas.isConnected || canvas.clientWidth === 0) return;
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      const g = geom();
      if (canvas.width !== Math.round(g.w * dpr) || canvas.height !== Math.round(g.h * dpr)) {
        canvas.width = Math.round(g.w * dpr);
        canvas.height = Math.round(g.h * dpr);
      }
      const c = canvas.getContext('2d');
      if (!c) return;
      c.setTransform(dpr, 0, 0, dpr, 0, 0);
      c.fillStyle = '#18242c';
      c.fillRect(0, 0, g.w, g.h);
      const gridTicks = Number(gridSel.value) || 2;
      const y0 = RULER_H;

      // rows + keys
      c.font = '9px sans-serif';
      c.textBaseline = 'middle';
      for (let r = 0; r * g.rh < g.gridH; r++) {
        const p = pitchAtRow(g, r);
        const y = y0 + r * g.rh;
        if (p < 0 || p > 127) {
          c.fillStyle = '#141d23';
          c.fillRect(0, y, g.w, g.rh);
          continue;
        }
        const black = SEQ_IS_BLACK[p % 12];
        c.fillStyle = black ? '#1b2a33' : '#22343e';
        c.fillRect(KEYS_W, y, g.gw, g.rh);
        c.fillStyle = 'rgba(0,0,0,0.28)';
        c.fillRect(KEYS_W, y + g.rh - 1, g.gw, 1);
        c.fillStyle = black ? '#1a2229' : '#c3d5df';
        c.fillRect(0, y, KEYS_W - 1, g.rh - 1);
        if (p % 12 === 0 || g.rows || g.rh >= 18) {
          c.fillStyle = black ? '#9fb2bd' : '#1a2229';
          c.fillText(seqNoteName(p), 3, y + g.rh / 2 + 0.5);
        }
      }
      // time grid
      for (let t = 0; t <= g.len; t += gridTicks) {
        const x = Math.round(xOfTick(g, t)) + 0.5;
        const bar = t % 32 === 0;
        const beat = t % 8 === 0;
        if (!beat && (g.gw / g.len) * gridTicks < 5) continue;
        c.strokeStyle = bar ? 'rgba(210,235,245,0.38)' : beat ? 'rgba(210,235,245,0.2)' : 'rgba(210,235,245,0.07)';
        c.beginPath();
        c.moveTo(x, bar || beat ? 0 : y0);
        c.lineTo(x, g.h);
        c.stroke();
      }
      // ruler
      c.fillStyle = '#131b21';
      c.fillRect(0, 0, g.w, RULER_H);
      c.fillStyle = '#9fb6c2';
      c.textBaseline = 'alphabetic';
      for (let t = 0; t < g.len; t += 8) {
        const lbl = t % 32 === 0 ? String(t / 32 + 1) : `${Math.floor(t / 32) + 1}.${(t % 32) / 8 + 1}`;
        if (t % 32 !== 0 && (g.gw / g.len) * 8 < 26) continue;
        c.fillText(lbl, xOfTick(g, t) + 3, 12);
      }
      c.fillStyle = '#3ecfa0';
      c.fillText(gridSel.options[gridSel.selectedIndex].textContent, 4, 12);
      const xe = xOfTick(g, g.len);
      c.beginPath();
      c.moveTo(xe, 2);
      c.lineTo(xe - 8, 2);
      c.lineTo(xe, 12);
      c.closePath();
      c.fill();

      // velocity lane
      const vy = g.h - VEL_H;
      c.fillStyle = '#131b21';
      c.fillRect(0, vy, g.w, VEL_H);
      c.fillStyle = '#9fb6c2';
      c.fillText('VEL', 6, vy + 14);
      c.strokeStyle = 'rgba(210,235,245,0.2)';
      c.beginPath();
      c.moveTo(0, vy + 0.5);
      c.lineTo(g.w, vy + 0.5);
      c.stroke();

      // notes
      const ns = notes();
      c.textBaseline = 'middle';
      ns.forEach((n, i) => {
        if (n.s >= g.len) return;
        const x = xOfTick(g, n.s);
        const wN = Math.max(3, (Math.min(n.l, g.len - n.s) / g.len) * g.gw - 1);
        const on = i === sel;
        const r = rowOfPitch(g, n.p);
        if (r >= 0 && r * g.rh < g.gridH) {
          const y = y0 + r * g.rh;
          c.fillStyle = on ? '#f2a33a' : '#2fc7a3';
          c.globalAlpha = 0.55 + 0.45 * ((n.v + 1) / 16);
          c.fillRect(x, y + 1, wN, g.rh - 2);
          c.globalAlpha = 1;
          c.strokeStyle = on ? '#ffd9a0' : '#8ff0d6';
          c.strokeRect(x + 0.5, y + 1.5, wN - 1, g.rh - 3);
          if (wN > 22 && g.rh >= 11) {
            c.fillStyle = '#0c1a17';
            c.fillText(seqNoteName(n.p), x + 3, y + g.rh / 2 + 0.5);
          }
        }
        const vh = ((n.v + 1) / 16) * (VEL_H - 10);
        c.strokeStyle = on ? '#f2a33a' : '#2fc7a3';
        c.fillStyle = c.strokeStyle;
        c.beginPath();
        c.moveTo(x + 0.5, g.h - 2);
        c.lineTo(x + 0.5, g.h - 2 - vh);
        c.lineTo(x + Math.min(wN, 14), g.h - 2 - vh);
        c.stroke();
        c.beginPath();
        c.arc(x + 0.5, g.h - 2 - vh, 2.5, 0, Math.PI * 2);
        c.fill();
      });
      // playhead
      if (playTick >= 0 && playTick <= g.len) {
        const x = Math.round(xOfTick(g, playTick)) + 0.5;
        c.strokeStyle = '#eefdff';
        c.beginPath();
        c.moveTo(x, 0);
        c.lineTo(x, g.h);
        c.stroke();
      }
      countLbl.textContent = `${ns.length}/${SEQ_CLIP_NOTES}`;
      delBtn.disabled = sel < 0;
    }

    const audition = (p) => {
      if (gp(SEQ_ID.CLIP_PLAY) >= 0.5 || gp(SEQ_ID.CLIP_KB_SPAN) >= 0.5) return;
      const st = engine.getStatus ? engine.getStatus() : null;
      if (!st || !st.running) return;
      engine.noteOn(p, 0.8);
      setTimeout(() => engine.noteOff(p), 140);
    };
    const hit = (g, x, y) => {
      const ns = notes();
      const t = tickOfX(g, x);
      const r = Math.floor((y - RULER_H) / g.rh);
      const p = pitchAtRow(g, r);
      for (let i = ns.length - 1; i >= 0; i--) {
        if (ns[i].p === p && t >= ns[i].s && t < ns[i].s + ns[i].l) return i;
      }
      return -1;
    };
    const posOf = (e) => {
      const r = canvas.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };
    const setVelAt = (g, x, y) => {
      const ns = notes();
      const t = tickOfX(g, x);
      let best = -1;
      let bestD = 1e9;
      ns.forEach((n, i) => {
        const d = t >= n.s && t < n.s + n.l ? 0 : Math.min(Math.abs(t - n.s), Math.abs(t - n.s - n.l));
        const score = d - (i === sel ? 0.5 : 0);
        if (score < bestD) {
          bestD = score;
          best = i;
        }
      });
      if (best < 0 || bestD > 3) return false;
      const v = 1 - (y - (g.h - VEL_H) - 6) / (VEL_H - 10);
      ns[best].v = Math.max(0, Math.min(15, Math.round(v * 16) - 1));
      sel = best;
      return true;
    };

    canvas.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (drag) return;
      e.preventDefault();
      const g = geom();
      const { x, y } = posOf(e);
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      const gridTicks = Number(gridSel.value) || 2;
      if (y < RULER_H) {
        drag = { kind: 'len', id: e.pointerId, undo: false };
      } else if (y >= g.h - VEL_H) {
        drag = { kind: 'vel', id: e.pointerId, changed: setVelAt(g, x, y) };
      } else if (x < KEYS_W) {
        const p = pitchAtRow(g, Math.floor((y - RULER_H) / g.rh));
        drag = { kind: 'key', id: e.pointerId, p, y0: y, top0: top, moved: false };
        if (p >= 0 && p <= 127) {
          engine.ensureRunning().catch(() => {});
          engine.noteOn(p, 0.85);
        }
      } else {
        const i = hit(g, x, y);
        if (i >= 0) {
          const n = notes()[i];
          const xr = xOfTick(g, n.s + n.l);
          const edge = Math.min(14, Math.max(6, (xr - xOfTick(g, n.s)) * 0.35));
          sel = i;
          drag = {
            kind: xr - x <= edge ? 'resize' : 'move',
            id: e.pointerId,
            idx: i,
            x0: x,
            y0: y,
            s0: n.s,
            l0: n.l,
            p0: n.p,
            row0: rowOfPitch(g, n.p),
            moved: false,
            grid: gridTicks,
          };
        } else {
          drag = { kind: 'bg', id: e.pointerId, x0: x, y0: y, top0: top, moved: false, grid: gridTicks };
        }
      }
      draw();
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!drag || drag.id !== e.pointerId) return;
      e.preventDefault();
      const g = geom();
      const { x, y } = posOf(e);
      if (drag.kind === 'len') {
        const len16 = Math.max(1, Math.min(64, Math.round(tickOfX(g, x) / 2)));
        if (len16 !== Math.round(gp(SEQ_ID.CLIP_LENGTH))) {
          if (!drag.undo) engine.pushUndo();
          drag.undo = true;
          engine.setParam(SEQ_ID.CLIP_LENGTH, len16, false);
        }
      } else if (drag.kind === 'vel') {
        drag.changed = setVelAt(g, x, y) || drag.changed;
      } else if (drag.kind === 'key' || drag.kind === 'bg') {
        if (Math.abs(y - drag.y0) > 7 || Math.abs(x - drag.x0 || 0) > 12) drag.moved = true;
        if (drag.moved && !g.rows) {
          top = Math.max(g.visible - 1, Math.min(127, drag.top0 + Math.round((y - drag.y0) / g.rh)));
        }
      } else {
        const n = notes()[drag.idx];
        if (!n) return;
        const dt = Math.round((tickOfX(g, x) - tickOfX(g, drag.x0)) / drag.grid) * drag.grid;
        if (Math.abs(x - drag.x0) > 4 || Math.abs(y - drag.y0) > 4) drag.moved = true;
        if (!drag.moved) return;
        if (drag.kind === 'resize') {
          n.l = Math.max(1, Math.min(64, Math.min(128 - n.s, drag.l0 + dt)));
        } else {
          n.s = Math.max(0, Math.min(Math.max(0, g.len - 1), drag.s0 + dt));
          n.l = Math.min(n.l, 128 - n.s);
          const row = drag.row0 + Math.round((y - drag.y0) / g.rh);
          const p = pitchAtRow(g, Math.max(0, row));
          if (p >= 0 && p <= 127 && p !== n.p) {
            n.p = p;
            audition(p);
          }
        }
      }
      draw();
    });
    const end = (e) => {
      if (!drag || drag.id !== e.pointerId) return;
      const d = drag;
      drag = null;
      const g = geom();
      const { x, y } = posOf(e);
      if (d.kind === 'key') {
        if (d.p >= 0 && d.p <= 127) engine.noteOff(d.p);
      } else if (d.kind === 'vel') {
        if (d.changed) writeClipNotes(true);
      } else if (d.kind === 'bg') {
        if (!d.moved && e.type === 'pointerup') {
          const p = pitchAtRow(g, Math.floor((y - RULER_H) / g.rh));
          const s = Math.floor(tickOfX(g, x) / d.grid) * d.grid;
          if (p >= 0 && p <= 127 && s >= 0 && s < g.len) {
            if (notes().length >= SEQ_CLIP_NOTES) {
              say(`A clip holds up to ${SEQ_CLIP_NOTES} notes`);
            } else {
              const n = { s, l: Math.min(d.grid, 128 - s), p, v: 13 };
              notes().push(n);
              writeClipNotes(true);
              sel = notes().indexOf(n);
              audition(p);
            }
          }
        }
      } else if (d.moved) {
        const n = notes()[d.idx];
        writeClipNotes(true);
        sel = notes().indexOf(n);
      } else if (e.type === 'pointerup') {
        const now = performance.now();
        if (lastTap.idx === d.idx && now - lastTap.t < 380) {
          notes().splice(d.idx, 1);
          sel = -1;
          writeClipNotes(true);
          lastTap = { t: 0, idx: -1 };
        } else {
          lastTap = { t: now, idx: d.idx };
          audition(notes()[d.idx].p);
        }
      }
      draw();
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
    canvas.addEventListener(
      'wheel',
      (e) => {
        const g = geom();
        if (g.rows) return;
        e.preventDefault();
        top = Math.max(g.visible - 1, Math.min(127, top - Math.sign(e.deltaY) * 2));
        draw();
      },
      { passive: false }
    );

    return {
      draw,
      fit,
      select: (i) => {
        sel = i;
      },
      selected: () => sel,
      setFold: (f) => {
        fold = f;
        draw();
      },
      scroll: (d) => {
        const g = geom();
        top = Math.max(g.visible - 1, Math.min(127, top + d));
        draw();
      },
      setRowH: (h) => {
        rowH = h;
      },
      setPlayTick: (t) => {
        if (t !== playTick) {
          playTick = t;
          draw();
        }
      },
    };
  })();

  gridSel.addEventListener('change', () => roll.draw());
  foldBtn.addEventListener('click', () => {
    const on = !foldBtn.classList.contains('is-active');
    foldBtn.classList.toggle('is-active', on);
    foldBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    roll.setFold(on);
  });
  fitBtn.addEventListener('click', () => roll.fit());
  upBtn.addEventListener('click', () => roll.scroll(12));
  downBtn.addEventListener('click', () => roll.scroll(-12));
  delBtn.addEventListener('click', () => {
    const i = roll.selected();
    if (i < 0 || !cur().notes[i]) return;
    cur().notes.splice(i, 1);
    roll.select(-1);
    writeClipNotes(true);
    roll.draw();
  });
  clearBtn.addEventListener('click', () => {
    if (!cur().notes.length) return;
    cur().notes = [];
    roll.select(-1);
    writeClipNotes(true);
    roll.draw();
  });

  function exportMidi() {
    const s = cur();
    if (!s.notes.length) {
      say('The clip is empty');
      return false;
    }
    const len16 = Math.round(gp(SEQ_ID.CLIP_LENGTH));
    const inside = s.notes.filter((n) => n.s < len16 * 2).map((n) => ({ ...n, l: Math.min(n.l, len16 * 2 - n.s) }));
    const blob = seqEncodeMidi(inside, len16, gp(1));
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = (s.name || `clip-${clip.active + 1}`).replace(/[^\w\- ]+/g, '').trim().replace(/\s+/g, '-').toLowerCase() + '.mid';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
    say(`Exported ${inside.length} notes as ${a.download}`);
    return true;
  }
  function importMidi(arrayBuffer, name) {
    const res = seqDecodeMidi(arrayBuffer);
    const s = cur();
    engine.pushUndo();
    s.notes = res.notes;
    s.name = (name || 'Imported').replace(/\.midi?$/i, '').slice(0, 24);
    s.genre = '';
    s.set[SEQ_ID.CLIP_LENGTH] = res.len;
    pushClip(clip.active, false);
    clip.mod = true;
    syncClipBank();
    say(`Imported ${res.notes.length} notes` + (res.dropped ? `, ${res.dropped} beyond 4 bars / ${SEQ_CLIP_NOTES} notes left out` : ''));
    return res;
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
  for (let i = 0; i < SEQ_SLOTS; i++) {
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
      if (i !== clip.active) pushClip(i, true);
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
    if (playing && i === clip.active) {
      engine.setParam(SEQ_ID.CLIP_PLAY, 0, true);
      return;
    }
    if (i !== clip.active) pushClip(i, true);
    if (gp(SEQ_ID.CLIP_ON) < 0.5) engine.setParam(SEQ_ID.CLIP_ON, 1, false);
    if (!playing) engine.setParam(SEQ_ID.CLIP_PLAY, 1, false);
  }
  const clipOps = seqEl('div', 'sq-ops');
  clipEl.appendChild(clipOps);
  let clipClipboard = null;
  op(clipOps, 'RENAME', 'Rename this clip', () => {
    const txt = window.prompt('Clip name', cur().name || `Clip ${clip.active + 1}`);
    if (txt == null) return;
    cur().name = txt.trim().slice(0, 24);
    clip.mod = true;
    syncClipBank();
    save();
  });
  op(clipOps, 'COPY', 'Copy this clip', () => {
    clipClipboard = seqClone(cur());
    say('Clip copied');
  });
  op(clipOps, 'PASTE', 'Paste the copied clip into this slot', () => {
    if (!clipClipboard) return say('Copy a clip first');
    clip.slots[clip.active] = seqClone(clipClipboard);
    clip.mod = true;
    pushClip(clip.active, true);
  });
  op(clipOps, 'ERASE', 'Erase this clip', () => {
    clip.slots[clip.active] = seqEmptyClip();
    clip.mod = true;
    pushClip(clip.active, true);
  });
  clipOps.appendChild(seqEl('span', 'sq-hint', 'Tap the grid to add a note, drag to move, drag its right edge to resize, double-tap to delete. Drag the ruler to set the length.'));

  const clipLibrary = () => {
    const list = [];
    SEQ_CLIP_BANKS.forEach((b, bi) => b.slots.forEach((c, ci) => list.push({ key: `f:${bi}:${ci}`, group: b.name, label: `${c.genre} — ${c.name}`, get: () => seqClipFromFactory(c) })));
    Object.keys(user.clips).sort().forEach((n) => list.push({ key: 'u:' + n, group: 'User', label: n, get: () => seqClone(user.clips[n]) }));
    return list;
  };
  function fillClipSel() {
    const s = cur();
    clipSel.innerHTML = '';
    const head0 = seqEl('option', '', s.name || `Clip ${clip.active + 1}`);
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
      o.disabled = false;
      ag.appendChild(o);
    });
    clipSel.appendChild(ag);
    clipSel.value = '';
  }
  clipSel.addEventListener('change', () => {
    const v = clipSel.value;
    if (!v) return;
    if (v === 'a:save') {
      const n = window.prompt('Clip name', cur().name || `Clip ${clip.active + 1}`);
      if (n && n.trim()) {
        cur().name = n.trim().slice(0, 24);
        user.clips[cur().name] = seqClone(cur());
        say(`Clip "${cur().name}" saved`);
      }
    } else if (v === 'a:delete') {
      if (user.clips[cur().name]) {
        delete user.clips[cur().name];
        say('User clip deleted');
      } else {
        say('Load one of your own clips first');
      }
    } else if (v === 'a:init') {
      clip.slots[clip.active] = seqEmptyClip();
      clip.mod = true;
      pushClip(clip.active, true);
    } else {
      const it = clipLibrary().find((x) => x.key === v);
      if (it) {
        clip.slots[clip.active] = it.get();
        clip.mod = true;
        pushClip(clip.active, true);
        say(`Loaded ${it.label}` + (cur().bpm ? ` (written at ${cur().bpm} BPM)` : ''));
      }
    }
    syncClipBank();
    save();
  });
  clipBankSel.addEventListener('change', () => {
    bankAction(clipBankSel, clip, SEQ_CLIP_BANKS, user.clipBanks, seqEmptyClip, seqClipFromFactory, (i) => pushClip(i, true), 'Clip');
    syncClipBank();
  });

  function drawSlotPreview(cv, s) {
    const c = cv.getContext('2d');
    if (!c) return;
    c.clearRect(0, 0, cv.width, cv.height);
    if (!s.notes.length) return;
    let lo = 127;
    let hi = 0;
    s.notes.forEach((n) => {
      lo = Math.min(lo, n.p);
      hi = Math.max(hi, n.p);
    });
    const span = Math.max(4, hi - lo);
    const len = Math.max(2, (s.set[1930] || 16) * 2);
    c.fillStyle = '#2fc7a3';
    s.notes.forEach((n) => {
      if (n.s >= len) return;
      const x = (n.s / len) * cv.width;
      const w = Math.max(2, (n.l / len) * cv.width - 1);
      const y = (1 - (n.p - lo) / span) * (cv.height - 4);
      c.fillRect(x, y, w, 3);
    });
  }
  function syncClipBank() {
    fillBankSel(clipBankSel, SEQ_CLIP_BANKS, user.clipBanks, clip, 'Save Clip Bank…');
    fillClipSel();
    clipEditAll.classList.toggle('is-active', !!clip.editAll);
    clipEditAll.setAttribute('aria-pressed', clip.editAll ? 'true' : 'false');
    const playing = gp(SEQ_ID.CLIP_PLAY) >= 0.5;
    clip.slots.forEach((s, i) => {
      clipSlotEls[i].name.textContent = s.name || String(i + 1);
      clipSlotEls[i].el.classList.toggle('is-active', i === clip.active);
      clipSlotEls[i].el.classList.toggle('is-playing', playing && i === clip.active);
      clipSlotEls[i].play.textContent = playing && i === clip.active ? '■' : '▶';
      drawSlotPreview(clipSlotEls[i].prev, s);
    });
    roll.draw();
  }
  reg(SEQ_ID.CLIP_PLAY, syncClipBank);
  reg(SEQ_ID.CLIP_LENGTH, () => roll.draw());

  parent.appendChild(root);

  // ---------- engine events ----------
  const arpIdSet = new Set(SEQ_ARP_SLOT_IDS);
  const clipIdSet = new Set(SEQ_CLIP_SETTING_IDS);
  let pullQueued = false;
  engine.on('param', (id, val) => {
    const fns = syncers.get(id);
    if (fns) for (let i = 0; i < fns.length; i++) fns[i]();
    if (arpIdSet.has(id) && !arpWriting) {
      (arp.editAll ? arp.slots : [arp.slots[arp.active]]).forEach((s) => (s.params[id] = val));
      arp.mod = true;
      syncArpBank();
      save();
    } else if (clipIdSet.has(id) && !clipWriting) {
      (clip.editAll ? clip.slots : [cur()]).forEach((s) => (s.set[id] = val));
      clip.mod = true;
      syncClipBank();
      save();
    } else if (id >= SEQ_ID.CLIP_NOTE_BASE && id < SEQ_ID.CLIP_NOTE_BASE + SEQ_CLIP_NOTES && !clipWriting && !pullQueued) {
      pullQueued = true;
      Promise.resolve().then(() => {
        pullQueued = false;
        pullClip();
      });
    }
  });
  function syncAll() {
    syncers.forEach((fns) => fns.forEach((fn) => fn()));
    pullArp();
    pullClip();
  }
  engine.on('refresh', syncAll);
  engine.on('preset', syncAll);

  let sawClipActive = false;
  function renderFrame(t) {
    if (!t || t.length < 832) return;
    const pos = t[830];
    const playing = gp(SEQ_ID.CLIP_PLAY) >= 0.5;
    if (pos >= 0) sawClipActive = true;
    if (playing && sawClipActive && pos < 0 && engine.getStatus && engine.getStatus().running) {
      sawClipActive = false;
      engine.setParam(SEQ_ID.CLIP_PLAY, 0, false);
    }
    if (!playing) sawClipActive = false;
    if (root.dataset.mode === 'clip' && root.offsetParent !== null) roll.setPlayTick(pos >= 0 ? pos : -1);
  }

  const applyDensity = () => {
    roll.setRowH(window.matchMedia && window.matchMedia('(pointer: coarse)').matches ? 18 : 14);
    roll.draw();
  };
  window.addEventListener('resize', applyDensity);
  if (typeof ResizeObserver === 'function') new ResizeObserver(() => roll.draw()).observe(canvas);

  pullArp();
  pullClip();
  showMode('clip');
  applyDensity();
  roll.fit();

  return {
    el: root,
    syncAll,
    renderFrame,
    showMode,
    exportMidi,
    importMidi,
    launchClip,
    selectArp: (i) => selectArp(i, true),
    getState: () => ({ arp, clip, user }),
  };
}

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

// Pad names for the key column: { names: Map(pitch -> name), track } while a DRUM KIT track is the target, else null.
let _seqRollPads = null;
const _seqRollPadsSubs = new Set();
let _seqBindFn = null;
let _seqNoteClip = null;
export function seqBindClip(binding) {
  if (_seqBindFn) _seqBindFn(binding);
}
export function seqSetRollPads(pads) {
  _seqRollPads = pads && pads.names ? pads : null;
  _seqRollPadsSubs.forEach((fn) => fn());
}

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
  const toolBtns = {};
  [['draw', 'DRAW', 'Tap to add a note, drag a note to move it, drag its end to resize'], ['select', 'SELECT', 'Drag a box to select notes, then drag them to move or resize'], ['erase', 'ERASE', 'Tap or swipe over notes to delete them']].forEach(([k, t, title]) => {
    const b = seqBtn('sq-seg-btn sq-tool', t, title);
    b.dataset.tool = k;
    b.addEventListener('click', () => setTool(k));
    toolSeg.appendChild(b);
    toolBtns[k] = b;
  });
  rollBar.appendChild(toolSeg);
  const gridSel = seqEl('select', 's2-select sq-sel sq-grid-sel');
  gridSel.setAttribute('aria-label', 'Snap');
  [['Snap off', 1], ['1/4', 8], ['1/8', 4], ['1/16', 2], ['1/32', 1], ['1/4T', 16 / 3], ['1/8T', 8 / 3], ['1/16T', 4 / 3]].forEach(([t, v], i) => {
    const o = seqEl('option', '', t);
    o.value = String(i);
    o.dataset.ticks = String(v);
    if (t === '1/16') o.selected = true;
    gridSel.appendChild(o);
  });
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

  let bound = null;
  const BIND_U = 120;
  const cur = () => (bound ? bound.slot : clip.slots[clip.active]);
  const lenTicks = () => (bound ? bound.len : Math.round(gp(SEQ_ID.CLIP_LENGTH)) * 2);
  const maxT = () => (bound ? 1e7 : 128);
  const maxL = () => (bound ? 1e7 : 64);
  const noteCap = () => (bound ? 4096 : SEQ_CLIP_NOTES);
  const liveNotes = (s) => s.notes.filter((n) => !n.m);

  let clipWriting = false;
  function writeClipNotes(undo) {
    if (bound) {
      if (undo) boundPush();
      return;
    }
    const s = cur();
    s.notes = seqSortNotes(s.notes).slice(0, SEQ_CLIP_NOTES);
    const live = liveNotes(s);
    if (undo) engine.pushUndo();
    clipWriting = true;
    for (let i = 0; i < SEQ_CLIP_NOTES; i++) {
      const v = seqPackNote(live[i]);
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
    const s = clip.slots[clip.active];
    clipWriting = true;
    SEQ_CLIP_SETTING_IDS.forEach((id) => {
      const v = s.set[id] == null ? SEQ_CLIP_SETTING_DEFAULTS[id] : s.set[id];
      if (gp(id) !== v) engine.setParam(id, v, false);
    });
    s.notes = seqSortNotes(s.notes).slice(0, SEQ_CLIP_NOTES);
    const live = liveNotes(s);
    for (let k = 0; k < SEQ_CLIP_NOTES; k++) {
      const v = seqPackNote(live[k]);
      if (gp(SEQ_ID.CLIP_NOTE_BASE + k) !== v) engine.setParam(SEQ_ID.CLIP_NOTE_BASE + k, v, false);
    }
    clipWriting = false;
    hist.undo = [];
    hist.redo = [];
    mt.base = null;
    roll.select(-1);
    roll.fit();
    syncClipBank();
    save();
  }
  function pullClip() {
    const s = clip.slots[clip.active];
    const notes = [];
    for (let i = 0; i < SEQ_CLIP_NOTES; i++) {
      const n = seqUnpackNote(gp(SEQ_ID.CLIP_NOTE_BASE + i));
      if (n) notes.push(n);
    }
    if (!seqSameNotes(notes, liveNotes(s))) {
      s.notes = notes;
      clip.mod = true;
      mt.base = null;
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

  // ----- note edit history -----
  const hist = { undo: [], redo: [] };
  const snapNotes = () => seqClone(cur().notes);
  function commitEdit(before) {
    if (bound) {
      mt.base = null;
      boundPush();
      syncMt();
      return;
    }
    if (mt.base) {
      hist.undo.push(mt.base);
      mt.base = null;
    }
    hist.undo.push(before);
    if (hist.undo.length > 100) hist.undo.shift();
    hist.redo = [];
    writeClipNotes(true);
    syncMt();
  }
  function stepHistory(from, to) {
    if (bound) {
      Promise.resolve(from === hist.undo ? bound.b.undo() : bound.b.redo()).then(() => roll.draw());
      return;
    }
    if (!from.length) return;
    to.push(snapNotes());
    cur().notes = from.pop();
    mt.base = null;
    roll.select(-1);
    writeClipNotes(false);
    syncMt();
  }
  undoBtn.addEventListener('click', () => stepHistory(hist.undo, hist.redo));
  redoBtn.addEventListener('click', () => stepHistory(hist.redo, hist.undo));

  const newSeed = () => (Math.random() * 1e6) | 0;
  const mt = {
    tool: 3,
    root: clip.key == null ? 9 : clip.key,
    scale: clip.scale == null ? 1 : clip.scale,
    seed: newSeed(),
    base: null,
    baseSel: null,
    vals: {},
  };
  let tool = 'draw';
  function setTool(k) {
    tool = k;
    Object.keys(toolBtns).forEach((n) => {
      toolBtns[n].classList.toggle('is-active', n === k);
      toolBtns[n].setAttribute('aria-pressed', n === k ? 'true' : 'false');
    });
    canvas.dataset.tool = k;
  }
  const snapTicks = () => Number(gridSel.options[gridSel.selectedIndex].dataset.ticks) || 2;

  // ----- piano roll canvas -----
  const roll = (() => {
    let KEYS_W = 40;
    const RULER_H = 24;
    const VEL_H = 56;
    let baseRowH = 16;
    let rh = 16;
    let ppt = 8;
    let sx = 0;
    let sy = 127 - 60;
    const selSet = new Set();
    let fold = false;
    let playTick = -1;
    let gest = null;
    let pinch = null;
    let blocked = false;
    let box = null;
    const pts = new Map();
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
    const notes = () => cur().notes;

    const rowsFolded = () => Array.from(new Set(notes().map((n) => n.p).concat(_seqRollPads ? Array.from(_seqRollPads.names.keys()) : []))).sort((a, b) => b - a);
    const geom = () => {
      KEYS_W = _seqRollPads ? 88 : 40;
      canvas.dataset.pads = _seqRollPads ? '1' : '0';
      const r = canvas.getBoundingClientRect();
      const w = r.width || 300;
      const h = r.height || 260;
      const rows = fold ? rowsFolded() : null;
      return { w, h, left: r.left, top: r.top, gridH: h - RULER_H - VEL_H, gw: w - KEYS_W, rows: rows && rows.length ? rows : null, len: Math.max(2, lenTicks()) };
    };
    const rowCount = (g) => (g.rows ? g.rows.length : 128);
    const pitchAtRow = (g, r) => (g.rows ? (r >= 0 && r < g.rows.length ? g.rows[r] : -1) : r >= 0 && r <= 127 ? 127 - r : -1);
    const rowOfPitch = (g, p) => (g.rows ? g.rows.indexOf(p) : 127 - p);
    const yOfRow = (r) => RULER_H + (r - sy) * rh;
    const rowAtY = (y) => Math.floor(sy + (y - RULER_H) / rh);
    const xOfTick = (t) => KEYS_W + (t - sx) * ppt;
    const tickAtX = (x) => sx + (x - KEYS_W) / ppt;
    const gridFloor = (t, gt) => Math.round(Math.floor(t / gt + 1e-6) * gt);
    const gridRound = (t, gt) => Math.round(Math.round(t / gt) * gt);
    const cellLen = (s, gt) => (gridSel.selectedIndex === 0 ? 2 : Math.max(1, Math.round((Math.floor(s / gt + 1e-6) + 1) * gt) - s));

    function clampView(g) {
      const minPpt = g.gw / g.len;
      ppt = Math.max(minPpt, Math.min(48, ppt));
      sx = Math.max(0, Math.min(Math.max(0, g.len - g.gw / ppt), sx));
      rh = Math.max(10, Math.min(64, rh));
      sy = Math.max(0, Math.min(Math.max(0, rowCount(g) - g.gridH / rh), sy));
    }

    function fit(full) {
      const g = geom();
      const coarse = window.matchMedia && window.matchMedia('(pointer: coarse)').matches;
      ppt = g.gw / g.len;
      if (!full && coarse) ppt = Math.max(ppt, 11);
      sx = 0;
      rh = baseRowH;
      const ns = notes();
      if (g.rows) {
        sy = 0;
      } else if (!ns.length) {
        sy = 127 - 48 - g.gridH / rh / 2;
      } else {
        let lo = 127;
        let hi = 0;
        ns.forEach((n) => {
          lo = Math.min(lo, n.p);
          hi = Math.max(hi, n.p);
        });
        if (full && (hi - lo + 2) * rh > g.gridH) rh = Math.max(10, g.gridH / (hi - lo + 2));
        sy = 127 - (lo + hi) / 2 - g.gridH / rh / 2 + 0.5;
      }
      clampView(g);
      draw();
    }

    function zoom(fx, fy) {
      const g = geom();
      const tc = tickAtX(KEYS_W + g.gw / 2);
      const rc = sy + g.gridH / rh / 2;
      ppt *= fx;
      rh *= fy;
      clampView(g);
      sx = tc - g.gw / 2 / ppt;
      sy = rc - g.gridH / rh / 2;
      clampView(g);
      draw();
    }

    function draw() {
      if (!canvas.isConnected || canvas.clientWidth === 0) return;
      const g = geom();
      clampView(g);
      const dpr = Math.min(3, window.devicePixelRatio || 1);
      const bw = Math.round(g.w * dpr);
      const bh = Math.round(g.h * dpr);
      if (canvas.width !== bw || canvas.height !== bh) {
        canvas.width = bw;
        canvas.height = bh;
      }
      const c = canvas.getContext('2d');
      if (!c) return;
      c.setTransform(bw / g.w, 0, 0, bh / g.h, 0, 0);
      c.fillStyle = '#18242c';
      c.fillRect(0, 0, g.w, g.h);
      const gt = snapTicks();
      const y0 = RULER_H;
      const scaled = mt.scale !== 12;
      c.save();
      c.beginPath();
      c.rect(0, y0, g.w, g.gridH);
      c.clip();
      c.font = '10px sans-serif';
      c.textBaseline = 'middle';
      for (let r = Math.floor(sy); yOfRow(r) < y0 + g.gridH; r++) {
        const p = pitchAtRow(g, r);
        const y = yOfRow(r);
        if (p < 0) {
          c.fillStyle = '#141d23';
          c.fillRect(0, y, g.w, rh);
          continue;
        }
        const black = SEQ_IS_BLACK[p % 12];
        const out = scaled && !engine.inScale(mt.root, mt.scale, p);
        c.fillStyle = out ? '#151f26' : black ? '#1b2a33' : '#22343e';
        c.fillRect(KEYS_W, y, g.gw, rh);
        c.fillStyle = 'rgba(0,0,0,0.28)';
        c.fillRect(KEYS_W, y + rh - 1, g.gw, 1);
        const padName = _seqRollPads ? _seqRollPads.names.get(p) : null;
        if (_seqRollPads) {
          c.fillStyle = padName ? '#2a4250' : '#1a2229';
          c.fillRect(0, y, KEYS_W - 1, rh - 1);
          c.save();
          c.beginPath();
          c.rect(0, y, KEYS_W - 2, rh);
          c.clip();
          c.fillStyle = padName ? '#eefdff' : '#6f8491';
          if (padName || p % 12 === 0 || rh >= 18) c.fillText(padName || seqNoteName(p), 3, y + rh / 2 + 0.5);
          c.restore();
          continue;
        }
        c.fillStyle = black ? '#1a2229' : '#c3d5df';
        c.fillRect(0, y, KEYS_W - 1, rh - 1);
        if (p % 12 === 0 || g.rows || rh >= 18) {
          c.fillStyle = black ? '#9fb2bd' : '#1a2229';
          c.fillText(seqNoteName(p), 3, y + rh / 2 + 0.5);
        }
      }
      c.restore();
      c.save();
      c.beginPath();
      c.rect(KEYS_W, 0, g.gw, g.h);
      c.clip();
      const tEnd = Math.min(g.len, tickAtX(g.w) + 1);
      const showSnap = gt * ppt >= 6;
      for (let k = Math.floor(sx / gt); k * gt <= tEnd; k++) {
        const t = k * gt;
        const x = Math.round(xOfTick(t)) + 0.5;
        const bar = Math.abs(t % 32) < 1e-6;
        const beat = Math.abs(t % 8) < 1e-6;
        if (!beat && !showSnap) continue;
        c.strokeStyle = bar ? 'rgba(210,235,245,0.4)' : beat ? 'rgba(210,235,245,0.22)' : 'rgba(210,235,245,0.08)';
        c.beginPath();
        c.moveTo(x, bar || beat ? 0 : y0);
        c.lineTo(x, g.h - VEL_H);
        c.stroke();
      }
      for (let t = Math.ceil(sx / 8) * 8; t <= tEnd; t += 8) {
        if (Math.abs(t / gt - Math.round(t / gt)) < 1e-6) continue;
        const x = Math.round(xOfTick(t)) + 0.5;
        c.strokeStyle = t % 32 === 0 ? 'rgba(210,235,245,0.4)' : 'rgba(210,235,245,0.22)';
        c.beginPath();
        c.moveTo(x, 0);
        c.lineTo(x, g.h - VEL_H);
        c.stroke();
      }
      if (xOfTick(g.len) < g.w) {
        c.fillStyle = 'rgba(0,0,0,0.45)';
        c.fillRect(xOfTick(g.len), y0, g.w, g.gridH);
      }
      c.restore();
      // ruler
      c.fillStyle = '#131b21';
      c.fillRect(0, 0, g.w, RULER_H);
      c.fillStyle = '#9fb6c2';
      c.font = '10px sans-serif';
      c.textBaseline = 'alphabetic';
      for (let t = Math.floor(sx / 8) * 8; t < tEnd; t += 8) {
        if (t % 32 !== 0 && ppt * 8 < 26) continue;
        const lbl = t % 32 === 0 ? String(t / 32 + 1) : `${Math.floor(t / 32) + 1}.${(t % 32) / 8 + 1}`;
        c.fillText(lbl, xOfTick(t) + 3, 15);
      }
      c.fillStyle = '#3ecfa0';
      const xe = xOfTick(g.len);
      c.beginPath();
      c.moveTo(xe, 3);
      c.lineTo(xe - 10, 3);
      c.lineTo(xe, 16);
      c.closePath();
      c.fill();
      // notes
      const ns = notes();
      c.beginPath();
      c.rect(KEYS_W, y0, g.gw, g.gridH);
      c.save();
      c.clip();
      c.textBaseline = 'middle';
      ns.forEach((n) => {
        const r = rowOfPitch(g, n.p);
        if (r < 0) return;
        const y = yOfRow(r);
        if (y + rh < y0 || y > y0 + g.gridH) return;
        const x = xOfTick(n.s);
        const wN = Math.max(3, n.l * ppt - 1);
        const on = selSet.has(n);
        c.globalAlpha = n.m ? 0.35 : 0.55 + 0.45 * ((n.v + 1) / 16);
        c.fillStyle = on ? '#f2a33a' : '#2fc7a3';
        if (!n.m) c.fillRect(x, y + 1, wN, rh - 2);
        c.globalAlpha = 1;
        c.strokeStyle = n.m ? '#7f8e97' : on ? '#ffd9a0' : '#8ff0d6';
        c.lineWidth = on ? 2 : 1;
        c.strokeRect(x + 0.5, y + 1.5, wN - 1, rh - 3);
        c.lineWidth = 1;
        if (on) {
          c.fillStyle = '#ffd9a0';
          const hx = x + wN - 5;
          c.fillRect(hx, y + 4, 2, rh - 8);
          c.fillRect(hx + 3, y + 4, 2, rh - 8);
        }
        if (wN > 26 && rh >= 13) {
          c.fillStyle = '#0c1a17';
          c.fillText(seqNoteName(n.p), x + 3, y + rh / 2 + 0.5);
        }
      });
      if (box) {
        c.fillStyle = 'rgba(242,163,58,0.15)';
        c.strokeStyle = '#f2a33a';
        const bx = Math.min(box.x0, box.x1);
        const by = Math.min(box.y0, box.y1);
        c.fillRect(bx, by, Math.abs(box.x1 - box.x0), Math.abs(box.y1 - box.y0));
        c.strokeRect(bx + 0.5, by + 0.5, Math.abs(box.x1 - box.x0), Math.abs(box.y1 - box.y0));
      }
      c.restore();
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
      c.save();
      c.beginPath();
      c.rect(KEYS_W, vy, g.gw, VEL_H);
      c.clip();
      ns.forEach((n) => {
        if (n.m) return;
        const x = xOfTick(n.s);
        const vh = ((n.v + 1) / 16) * (VEL_H - 12);
        const on = selSet.has(n);
        c.strokeStyle = on ? '#f2a33a' : '#2fc7a3';
        c.fillStyle = c.strokeStyle;
        c.lineWidth = 2;
        c.beginPath();
        c.moveTo(x + 1, g.h - 3);
        c.lineTo(x + 1, g.h - 3 - vh);
        c.lineTo(x + Math.min(n.l * ppt, 16), g.h - 3 - vh);
        c.stroke();
        c.beginPath();
        c.arc(x + 1, g.h - 3 - vh, 3.5, 0, Math.PI * 2);
        c.fill();
      });
      c.lineWidth = 1;
      c.restore();
      if (bound && bound.lane !== 'vel') drawCtl(c, g);
      if (playTick >= 0 && playTick <= g.len) {
        const x = Math.round(xOfTick(playTick)) + 0.5;
        if (x >= KEYS_W) {
          c.strokeStyle = '#eefdff';
          c.beginPath();
          c.moveTo(x, 0);
          c.lineTo(x, g.h);
          c.stroke();
        }
      }
      countLbl.textContent = (bound ? `${ns.length}` : `${ns.length}/${SEQ_CLIP_NOTES}`) + (selSet.size ? ` · ${selSet.size} sel` : '');
      delBtn.disabled = selSet.size === 0;
      const boundHist = bound ? bound.b.hist() : null;
      undoBtn.disabled = boundHist ? !boundHist.undo : hist.undo.length === 0;
      redoBtn.disabled = boundHist ? !boundHist.redo : hist.redo.length === 0;
      canvas.dataset.view = JSON.stringify({ ppt: +ppt.toFixed(3), rh: +rh.toFixed(3), sx: +sx.toFixed(3), sy: +sy.toFixed(3), keys: KEYS_W, ruler: RULER_H, vel: VEL_H, rows: g.rows });
    }

    function drawCtl(c, g) {
      const vy = g.h - VEL_H;
      const lane = bound.lane === 'bend' ? 0 : 1;
      c.fillStyle = '#131b21';
      c.fillRect(0, vy + 1, g.w, VEL_H - 1);
      c.fillStyle = '#9fb6c2';
      c.fillText(lane ? 'MOD' : 'BEND', 6, vy + 14);
      c.save();
      c.beginPath();
      c.rect(KEYS_W, vy, g.gw, VEL_H);
      c.clip();
      const yOf = (v) => vy + 6 + (1 - (lane ? v : (v + 1) / 2)) * (VEL_H - 12);
      if (!lane) {
        c.strokeStyle = 'rgba(210,235,245,0.2)';
        c.beginPath();
        c.moveTo(KEYS_W, Math.round(yOf(0)) + 0.5);
        c.lineTo(g.w, Math.round(yOf(0)) + 0.5);
        c.stroke();
      }
      const ps = bound.ctl.filter((p) => p.lane === lane).sort((x, y) => x.t - y.t);
      c.strokeStyle = '#f2a33a';
      c.fillStyle = '#f2a33a';
      c.lineWidth = 2;
      c.beginPath();
      let py = yOf(0);
      c.moveTo(KEYS_W, py);
      ps.forEach((p) => {
        const x = xOfTick(p.t);
        c.lineTo(x, py);
        py = yOf(p.v);
        c.lineTo(x, py);
      });
      c.lineTo(g.w, py);
      c.stroke();
      ps.forEach((p) => {
        c.beginPath();
        c.arc(xOfTick(p.t), yOf(p.v), 3.5, 0, Math.PI * 2);
        c.fill();
      });
      c.lineWidth = 1;
      c.restore();
    }
    function ctlAt(g, x, y, d) {
      const lane = bound.lane === 'bend' ? 0 : 1;
      const gt = Math.max(1, snapTicks());
      const t = Math.max(0, Math.floor(tickAtX(x) / gt + 1e-6) * gt);
      const near = (p) => p.lane === lane && Math.abs(p.t - t) < gt / 2;
      if (tool === 'erase') {
        const n0 = bound.ctl.length;
        bound.ctl = bound.ctl.filter((p) => !near(p));
        d.changed = d.changed || bound.ctl.length !== n0;
        return;
      }
      const f = Math.max(0, Math.min(1, 1 - (y - (g.h - VEL_H) - 6) / (VEL_H - 12)));
      let v = lane ? f : f * 2 - 1;
      if (!lane && Math.abs(v) < 0.07) v = 0;
      const from = d.last == null ? t : Math.min(d.last, t);
      const to = d.last == null ? t : Math.max(d.last, t);
      for (let k = from; k <= to + 1e-6 && bound.ctl.length < 4096; k += gt) {
        const hit = bound.ctl.find((p) => p.lane === lane && Math.abs(p.t - k) < gt / 2);
        if (hit) hit.v = v;
        else bound.ctl.push({ t: k, lane, v });
      }
      d.last = t;
      d.changed = true;
    }

    const audition = (p) => {
      if (bound) return bound.b.audition(p, 0.8);
      if (gp(SEQ_ID.CLIP_PLAY) >= 0.5 || gp(SEQ_ID.CLIP_KB_SPAN) >= 0.5) return;
      const st = engine.getStatus ? engine.getStatus() : null;
      if (!st || !st.running) return;
      engine.noteOn(p, 0.8);
      setTimeout(() => engine.noteOff(p), 140);
    };
    const posOf = (e) => {
      const r = canvas.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };
    // Note under a point; the resize zone runs from inside the right end to a thumb's width past it.
    const hitNote = (g, x, y) => {
      const ns = notes();
      const p = pitchAtRow(g, rowAtY(y));
      let found = null;
      for (let i = ns.length - 1; i >= 0; i--) {
        const n = ns[i];
        if (n.p !== p) continue;
        const xs = xOfTick(n.s);
        const xr = xOfTick(n.s + n.l);
        const inner = Math.min(18, (xr - xs) * 0.4);
        if (x >= xr - inner && x <= xr + 20 && (!found || selSet.has(n))) found = { n, edge: true };
        else if (x >= xs - 2 && x < xr - inner && (!found || !found.edge)) found = { n, edge: false };
      }
      return found;
    };
    const velNoteAt = (x) => {
      let best = null;
      let bestD = 20;
      notes().forEach((n) => {
        if (n.m) return;
        const d = Math.abs(xOfTick(n.s) - x) - (selSet.has(n) ? 4 : 0);
        if (d < bestD) {
          bestD = d;
          best = n;
        }
      });
      return best;
    };
    const velOfY = (g, y) => Math.max(0, Math.min(15, Math.round((1 - (y - (g.h - VEL_H) - 9) / (VEL_H - 12)) * 16) - 1));

    function openMenu(n, g) {
      closeMenu();
      selSet.clear();
      selSet.add(n);
      const before = snapNotes();
      let changed = false;
      const apply = () => {
        changed = true;
        writeClipNotes(false);
        render();
        draw();
      };
      noteMenu.innerHTML = '';
      const title = seqEl('div', 'sq-nm-title', seqNoteName(n.p));
      const close = seqBtn('s2-toggle sq-nm-close', '✕', 'Close');
      title.appendChild(close);
      noteMenu.appendChild(title);
      const row = (label, get, dec, inc) => {
        const r = seqEl('div', 'sq-nm-row');
        r.appendChild(seqEl('span', 'sq-nm-lbl', label));
        const m = seqBtn('s2-step-btn sq-nm-dec', '−', label + ' down');
        const v = seqEl('span', 'sq-nm-val');
        const pl = seqBtn('s2-step-btn sq-nm-inc', '+', label + ' up');
        m.addEventListener('click', () => (dec(), apply()));
        pl.addEventListener('click', () => (inc(), apply()));
        r.appendChild(m);
        r.appendChild(v);
        r.appendChild(pl);
        noteMenu.appendChild(r);
        return () => (v.textContent = get());
      };
      const gt = () => Math.max(1, Math.round(snapTicks()));
      const fVel = row('VEL', () => String(Math.round(((n.v + 1) / 16) * 127)), () => (n.v = Math.max(0, n.v - 1)), () => (n.v = Math.min(15, n.v + 1)));
      const fLen = row('LEN', () => `${+n.l.toFixed(2)}/32`, () => (n.l = Math.max(1, n.l - gt())), () => (n.l = Math.min(maxL(), maxT() - n.s, n.l + gt())));
      const acts = seqEl('div', 'sq-nm-row');
      const mute = seqBtn('s2-toggle sq-nm-mute', 'MUTE', 'Mute this note');
      const del = seqBtn('s2-toggle sq-nm-del', 'DELETE', 'Delete this note');
      acts.appendChild(mute);
      acts.appendChild(del);
      noteMenu.appendChild(acts);
      const render = () => {
        fVel();
        fLen();
        mute.classList.toggle('is-active', !!n.m);
      };
      mute.addEventListener('click', () => {
        n.m = !n.m;
        apply();
      });
      del.addEventListener('click', () => {
        const i = notes().indexOf(n);
        if (i >= 0) notes().splice(i, 1);
        selSet.delete(n);
        changed = true;
        closeMenu();
      });
      close.addEventListener('click', () => closeMenu());
      noteMenu.onclose = () => {
        if (changed) commitEdit(before);
        draw();
      };
      render();
      noteMenu.hidden = false;
      const r = rowOfPitch(g, n.p);
      const ny = yOfRow(r);
      const z = g.w / (canvas.clientWidth || g.w);
      const mh = noteMenu.offsetHeight * z;
      const above = ny - mh - 8;
      const below = ny + rh + 8;
      const preferAbove = g.top + ny > window.innerHeight / 2;
      let top = preferAbove ? (above >= 0 ? above : below) : below + mh <= g.h ? below : above;
      if (top < 0 || top + mh > g.h) top = Math.max(0, Math.min(g.h - mh, top));
      noteMenu.style.top = top / z + 'px';
      draw();
    }
    function closeMenu() {
      if (noteMenu.hidden) return;
      noteMenu.hidden = true;
      const f = noteMenu.onclose;
      noteMenu.onclose = null;
      if (f) f();
    }

    function begin(g, x, y, id) {
      const gt = snapTicks();
      if (y < RULER_H) {
        gest = { kind: 'len', id, undo: false };
        return;
      }
      if (y >= g.h - VEL_H && bound && bound.lane !== 'vel') {
        gest = { kind: 'ctl', id, changed: false, last: null };
        move(g, x, y);
        return;
      }
      if (y >= g.h - VEL_H) {
        const n = velNoteAt(x);
        if (!n) return;
        const group = selSet.has(n) ? Array.from(selSet) : [n];
        gest = { kind: 'vel', id, n, group, v0: group.map((m) => m.v), ref: n.v, before: snapNotes(), changed: false };
        move(g, x, y);
        return;
      }
      if (x < KEYS_W) {
        const p = pitchAtRow(g, rowAtY(y));
        gest = { kind: 'key', id, p, y0: y, sy0: sy, moved: false };
        if (p >= 0 && bound) bound.b.audition(p, 0.85);
        else if (p >= 0) {
          engine.ensureRunning().catch(() => {});
          engine.noteOn(p, 0.85);
        }
        return;
      }
      const before = snapNotes();
      if (tool === 'erase') {
        gest = { kind: 'erase', id, before, changed: false };
        eraseAt(g, x, y);
        return;
      }
      const h = hitNote(g, x, y);
      if (h) {
        const n = h.n;
        if (!selSet.has(n)) {
          selSet.clear();
          selSet.add(n);
        }
        const group = Array.from(selSet);
        gest = {
          kind: h.edge ? 'resize' : 'move',
          id,
          n,
          group,
          orig: group.map((m) => ({ s: m.s, l: m.l, p: m.p })),
          x0: x,
          y0: y,
          moved: false,
          before,
          tap: true,
        };
        gest.timer = setTimeout(() => {
          if (gest && gest.n === n && !gest.moved) {
            menuGuard = { id, until: Infinity };
            gest = null;
            openMenu(n, geom());
          }
        }, 500);
        draw();
        return;
      }
      if (tool === 'select') {
        gest = { kind: 'box', id, x0: x, y0: y, moved: false, add: false };
        return;
      }
      const p = pitchAtRow(g, rowAtY(y));
      const s = gridFloor(tickAtX(x), gt);
      if (p < 0 || s < 0 || s >= g.len) return;
      if (notes().length >= noteCap()) {
        say(`A clip holds up to ${noteCap()} notes`);
        return;
      }
      const n = { s, l: Math.min(cellLen(s, gt), maxT() - s), p, v: 12 };
      notes().push(n);
      selSet.clear();
      selSet.add(n);
      gest = { kind: 'draw', id, n, x0: x, l0: n.l, before, moved: false };
      audition(p);
      draw();
    }

    function eraseAt(g, x, y) {
      const h = hitNote(g, x, y);
      if (!h) return;
      const i = notes().indexOf(h.n);
      if (i >= 0) notes().splice(i, 1);
      selSet.delete(h.n);
      gest.changed = true;
      draw();
    }

    function move(g, x, y) {
      const d = gest;
      const gt = snapTicks();
      if (d.kind === 'ctl') {
        ctlAt(g, x, y, d);
      } else if (d.kind === 'len' && bound) {
        const l = Math.max(1, gridRound(tickAtX(x), gt));
        if (l !== bound.len) {
          bound.len = l;
          d.undo = true;
          syncBind();
        }
      } else if (d.kind === 'len') {
        const len16 = Math.max(1, Math.min(64, Math.round(tickAtX(x) / 2)));
        if (len16 !== Math.round(gp(SEQ_ID.CLIP_LENGTH))) {
          if (!d.undo) engine.pushUndo();
          d.undo = true;
          engine.setParam(SEQ_ID.CLIP_LENGTH, len16, false);
        }
      } else if (d.kind === 'vel') {
        const v = velOfY(g, y);
        d.group.forEach((m, i) => (m.v = Math.max(0, Math.min(15, d.v0[i] + v - d.ref))));
        d.changed = d.changed || v !== d.ref;
      } else if (d.kind === 'key') {
        if (Math.abs(y - d.y0) > 8) d.moved = true;
        if (d.moved) sy = d.sy0 - (y - d.y0) / rh;
      } else if (d.kind === 'erase') {
        eraseAt(g, x, y);
      } else if (d.kind === 'box') {
        if (Math.hypot(x - d.x0, y - d.y0) > 8) d.moved = true;
        box = { x0: d.x0, y0: d.y0, x1: x, y1: y };
      } else if (d.kind === 'draw') {
        if (Math.abs(x - d.x0) > 10) d.moved = true;
        if (!d.moved) return;
        const end = Math.max(d.n.s + d.l0, gridRound(tickAtX(x), gt));
        d.n.l = Math.max(1, Math.min(maxL(), maxT() - d.n.s, end - d.n.s));
      } else if (d.kind === 'move' || d.kind === 'resize') {
        if (!d.moved && Math.hypot(x - d.x0, y - d.y0) > 9) {
          d.moved = true;
          clearTimeout(d.timer);
        }
        if (!d.moved) return;
        if (d.kind === 'resize') {
          const i0 = d.group.indexOf(d.n);
          const end0 = d.orig[i0].s + d.orig[i0].l;
          const end = gridRound(tickAtX(x), gt);
          const dl = end - end0;
          d.group.forEach((m, i) => (m.l = Math.max(1, Math.min(maxL(), maxT() - m.s, d.orig[i].l + dl))));
        } else {
          let dt = gridRound(tickAtX(x) - tickAtX(d.x0), gt);
          const smin = Math.min(...d.orig.map((o) => o.s));
          const smax = Math.max(...d.orig.map((o) => o.s));
          dt = Math.max(-smin, Math.min(g.len - 1 - smax, dt));
          let dr = Math.round((y - d.y0) / rh);
          if (g.rows) dr = 0;
          const pmin = Math.min(...d.orig.map((o) => o.p));
          const pmax = Math.max(...d.orig.map((o) => o.p));
          dr = Math.max(pmax - 127, Math.min(pmin, dr));
          const old = d.n.p;
          d.group.forEach((m, i) => {
            m.s = d.orig[i].s + dt;
            m.l = Math.min(d.orig[i].l, maxT() - m.s);
            m.p = d.orig[i].p - dr;
          });
          if (d.n.p !== old) audition(d.n.p);
        }
      }
      draw();
    }

    function finish(g, x, y, up) {
      const d = gest;
      gest = null;
      if (!d) return;
      clearTimeout(d.timer);
      if (d.kind === 'ctl') {
        if (d.changed && bound) boundCtlPush();
      } else if (d.kind === 'len') {
        if (bound && d.undo) bound.b.setLength(bound.len * BIND_U);
      } else if (d.kind === 'key') {
        if (d.p >= 0 && !bound) engine.noteOff(d.p);
      } else if (d.kind === 'vel' || d.kind === 'erase') {
        if (d.changed) commitEdit(d.before);
      } else if (d.kind === 'box') {
        const bx0 = Math.min(d.x0, x);
        const bx1 = Math.max(d.x0, x);
        const by0 = Math.min(d.y0, y);
        const by1 = Math.max(d.y0, y);
        box = null;
        if (!d.moved) selSet.clear();
        else {
          selSet.clear();
          notes().forEach((n) => {
            const r = rowOfPitch(g, n.p);
            if (r < 0) return;
            const ny = yOfRow(r);
            if (xOfTick(n.s + n.l) > bx0 && xOfTick(n.s) < bx1 && ny + rh > by0 && ny < by1) selSet.add(n);
          });
        }
      } else if (d.kind === 'draw') {
        if (up) commitEdit(d.before);
      } else if (d.kind === 'move' || d.kind === 'resize') {
        if (d.moved && up) commitEdit(d.before);
        else if (!d.moved && up) audition(d.n.p);
      }
      draw();
    }

    function cancel() {
      const d = gest;
      gest = null;
      box = null;
      if (!d) return;
      clearTimeout(d.timer);
      if (d.kind === 'key' && d.p >= 0) engine.noteOff(d.p);
      if (d.before && (d.kind === 'draw' || d.kind === 'erase' || d.kind === 'vel' || d.moved)) {
        cur().notes = d.before;
        selSet.clear();
      }
      draw();
    }

    function pinchStart() {
      const [a, b] = Array.from(pts.values());
      const g = geom();
      const cx = (a.x + b.x) / 2;
      const cy = (a.y + b.y) / 2;
      pinch = { dx: Math.abs(a.x - b.x), dy: Math.abs(a.y - b.y), ppt, rh, t: tickAtX(cx), r: sy + (cy - RULER_H) / rh };
      clampView(g);
    }
    function pinchMove() {
      const [a, b] = Array.from(pts.values());
      const g = geom();
      const cx = (a.x + b.x) / 2;
      const cy = (a.y + b.y) / 2;
      if (pinch.dx > 40) ppt = pinch.ppt * Math.max(0.05, Math.abs(a.x - b.x) / pinch.dx);
      if (pinch.dy > 40) rh = pinch.rh * Math.max(0.05, Math.abs(a.y - b.y) / pinch.dy);
      clampView(g);
      sx = pinch.t - (cx - KEYS_W) / ppt;
      sy = pinch.r - (cy - RULER_H) / rh;
      draw();
    }

    canvas.addEventListener('pointerdown', (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      e.preventDefault();
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch (_) {}
      const pos = posOf(e);
      pts.set(e.pointerId, pos);
      if (pts.size === 2) {
        cancel();
        closeMenu();
        pinchStart();
        return;
      }
      if (pts.size > 2 || blocked || pinch) return;
      if (!noteMenu.hidden) {
        closeMenu();
        blocked = true;
        return;
      }
      begin(geom(), pos.x, pos.y, e.pointerId);
    });
    canvas.addEventListener('pointermove', (e) => {
      if (!pts.has(e.pointerId)) return;
      e.preventDefault();
      const pos = posOf(e);
      pts.set(e.pointerId, pos);
      if (pinch) {
        if (pts.size >= 2) pinchMove();
        return;
      }
      if (gest && gest.id === e.pointerId) move(geom(), pos.x, pos.y);
    });
    const end = (e) => {
      if (!pts.has(e.pointerId)) return;
      const pos = posOf(e);
      pts.delete(e.pointerId);
      if (menuGuard && menuGuard.id === e.pointerId) menuGuard.until = performance.now() + 150;
      if (pinch) {
        if (pts.size < 2) {
          pinch = null;
          if (pts.size) blocked = true;
        }
        return;
      }
      if (gest && gest.id === e.pointerId) finish(geom(), pos.x, pos.y, e.type === 'pointerup');
      if (!pts.size) blocked = false;
    };
    canvas.addEventListener('pointerup', end);
    canvas.addEventListener('pointercancel', end);
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener(
      'wheel',
      (e) => {
        e.preventDefault();
        if (e.ctrlKey) zoom(e.deltaY < 0 ? 1.2 : 1 / 1.2, 1);
        else if (e.shiftKey) sx += Math.sign(e.deltaY) * 4;
        else sy += Math.sign(e.deltaY) * 2;
        draw();
      },
      { passive: false }
    );

    function reveal() {
      const g = geom();
      const ns = notes();
      if (!ns.length || g.rows) return draw();
      const topP = 127 - sy;
      const botP = 127 - sy - g.gridH / rh;
      if (ns.some((n) => n.p <= topP && n.p >= botP)) return draw();
      const lo = Math.min(...ns.map((n) => n.p));
      const hi = Math.max(...ns.map((n) => n.p));
      sy = 127 - (lo + hi) / 2 - g.gridH / rh / 2 + 0.5;
      clampView(g);
      draw();
    }

    return {
      draw,
      fit,
      reveal,
      zoom,
      closeMenu,
      select: (i) => {
        selSet.clear();
        if (i >= 0 && notes()[i]) selSet.add(notes()[i]);
      },
      selectNotes: (list) => {
        selSet.clear();
        list.forEach((n) => selSet.add(n));
      },
      selection: () => notes().filter((n) => selSet.has(n)),
      isSelected: (n) => selSet.has(n),
      viewStart: () => sx,
      setFold: (f) => {
        fold = f;
        fit();
      },
      refit: () => fit(),
      setRowH: (h) => {
        if (rh === baseRowH) rh = h;
        baseRowH = h;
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
  _seqRollPadsSubs.add(() => {
    foldBtn.title = _seqRollPads ? 'Show only the pads in use' : 'Show only the notes in use';
    roll.refit();
  });
  foldBtn.addEventListener('click', () => {
    const on = !foldBtn.classList.contains('is-active');
    foldBtn.classList.toggle('is-active', on);
    foldBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    roll.setFold(on);
  });
  fitBtn.addEventListener('click', () => roll.fit(true));
  delBtn.addEventListener('click', () => {
    const sel = roll.selection();
    if (!sel.length) return;
    const before = snapNotes();
    cur().notes = cur().notes.filter((n) => !sel.includes(n));
    roll.select(-1);
    commitEdit(before);
    roll.draw();
  });
  clearBtn.addEventListener('click', () => {
    if (!cur().notes.length) return;
    const before = snapNotes();
    cur().notes = [];
    roll.select(-1);
    commitEdit(before);
    roll.draw();
  });

  // ----- roll bound to an arrangement clip -----
  const bindBar = seqEl('div', 'sq-bind');
  bindBar.hidden = true;
  rollWrap.insertBefore(bindBar, viewBar);
  const bindRow1 = seqEl('div', 'sq-bind-row');
  const bindRow2 = seqEl('div', 'sq-bind-row');
  const bindRow3 = seqEl('div', 'sq-bind-row');
  bindBar.append(bindRow1, bindRow2, bindRow3);
  const bindClose = seqBtn('s2-toggle sq-bind-close', '‹ ARRANGE', 'Back to the arrangement');
  const bindTitle = seqEl('span', 'sq-bind-title');
  const bindPlay = seqBtn('s2-toggle sq-bind-play', '▶', 'Play or stop the arrangement');
  bindRow1.append(bindClose, bindTitle, bindPlay);

  const toRoll = (n) => ({ s: n.start / BIND_U, l: n.len / BIND_U, p: n.pitch, v: n.vel * 16 - 1, m: !!n.mute, ch: n.chance == null ? 1 : n.chance });
  const fromRoll = (n) => ({
    start: n.s * BIND_U,
    len: Math.max(1, n.l * BIND_U),
    pitch: n.p,
    vel: Math.max(0.01, Math.min(1, (n.v + 1) / 16)),
    mute: !!n.m,
    chance: n.ch == null ? 1 : n.ch,
  });
  const bindStep = () => Math.max(1, Math.round(snapTicks()));
  const posFmt = (u) => {
    const s = Math.round(u) / 2;
    return `${Math.floor(s / 16)}. ${Math.floor((s % 16) / 4)}. ${+(s % 4).toFixed(1)}`;
  };
  const bindFields = [];
  const bindField = (cls, label, title, get, step) => {
    const w = seqEl('div', 'sq-bind-field ' + cls);
    w.appendChild(seqEl('span', 'sq-bind-lbl', label));
    const dec = seqBtn('s2-step-btn sq-bind-dec', '−', title + ', shorter');
    const val = seqEl('span', 'sq-bind-val');
    const inc = seqBtn('s2-step-btn sq-bind-inc', '+', title + ', longer');
    dec.addEventListener('click', () => bound && (step(-bindStep()), syncBind(), roll.draw()));
    inc.addEventListener('click', () => bound && (step(bindStep()), syncBind(), roll.draw()));
    w.append(dec, val, inc);
    bindRow2.appendChild(w);
    bindFields.push(() => (val.textContent = get()));
  };
  bindField('sq-bind-len', 'LENGTH', 'Clip length', () => posFmt(bound.len), (d) => {
    bound.len = Math.max(1, bound.len + d);
    bound.b.setLength(bound.len * BIND_U);
  });
  bindField('sq-bind-offset', 'OFFSET', 'Start offset', () => posFmt(bound.offset / BIND_U), (d) => {
    bound.offset = Math.max(0, bound.offset + d * BIND_U);
    bound.b.setPlacement({ offset: bound.offset });
  });
  bindField('sq-bind-placed', 'PLACED', 'Length on the timeline', () => posFmt(bound.placed / BIND_U), (d) => {
    bound.placed = Math.max(BIND_U, bound.placed + d * BIND_U);
    bound.b.setPlacement({ placed: bound.placed });
  });
  const bindLoop = seqBtn('s2-toggle is-green sq-bind-loop', 'LOOP', 'Repeat the clip over its placed length');
  bindRow2.appendChild(bindLoop);
  bindLoop.addEventListener('click', () => {
    if (!bound) return;
    bound.looped = !bound.looped;
    bound.b.setPlacement({ looped: bound.looped });
    syncBind();
  });
  const laneSeg = seqEl('div', 'sq-seg sq-bind-lanes');
  const laneBtns = {};
  [['vel', 'VEL', 'Velocity lane'], ['bend', 'BEND', 'Pitch bend lane'], ['mod', 'MOD', 'Mod wheel lane']].forEach(([k, t, title]) => {
    const b = seqBtn('sq-seg-btn sq-bind-lane', t, title);
    b.dataset.lane = k;
    b.addEventListener('click', () => {
      if (!bound) return;
      bound.lane = k;
      syncBind();
      roll.draw();
    });
    laneSeg.appendChild(b);
    laneBtns[k] = b;
  });
  const opsBtn = seqBtn('s2-toggle sq-bind-ops-btn', 'NOTE OPS', 'Operations on the selected notes, or on every note when none is selected');
  bindRow3.append(laneSeg, opsBtn);
  const opsEl = seqEl('div', 'sq-ops');
  opsEl.hidden = true;
  bindBar.appendChild(opsEl);
  opsBtn.addEventListener('click', () => {
    opsEl.hidden = !opsEl.hidden;
    opsBtn.classList.toggle('is-active', !opsEl.hidden);
    roll.draw();
  });

  function syncBind() {
    if (!bound) return;
    bindFields.forEach((f) => f());
    bindLoop.classList.toggle('is-active', !!bound.looped);
    bindLoop.setAttribute('aria-pressed', bound.looped ? 'true' : 'false');
    Object.keys(laneBtns).forEach((k) => laneBtns[k].classList.toggle('is-active', k === bound.lane));
  }
  function boundPull() {
    const d = bound.b.get();
    if (!d) return boundClose(false);
    bound.slot.notes = d.notes.map(toRoll);
    bound.len = Math.max(1, d.length / BIND_U);
    bound.ctl = [];
    for (let i = 0; i + 2 < d.ctl.length; i += 3) bound.ctl.push({ t: d.ctl[i] / BIND_U, lane: d.ctl[i + 1], v: d.ctl[i + 2] });
    bound.looped = !!d.looped;
    bound.offset = d.offset || 0;
    bound.placed = d.placed || 0;
    bindTitle.textContent = bound.b.title || d.name || 'Clip';
    mt.base = null;
    roll.select(-1);
    syncBind();
    roll.draw();
  }
  function boundPush(name) {
    const s = bound.slot;
    s.notes = seqSortNotes(s.notes);
    Promise.resolve(bound.b.setNotes(s.notes.map(fromRoll), name)).then(() => roll.draw());
  }
  function boundCtlPush() {
    const flat = [];
    bound.ctl
      .slice()
      .sort((x, y) => x.t - y.t || x.lane - y.lane)
      .forEach((p) => flat.push(p.t * BIND_U, p.lane, p.v));
    Promise.resolve(bound.b.setCtl(flat)).then(() => roll.draw());
  }
  function boundClose(leave) {
    const b = bound && bound.b;
    bound = null;
    bindBar.hidden = true;
    opsEl.hidden = true;
    opsBtn.classList.remove('is-active');
    delete root.dataset.bound;
    mt.base = null;
    roll.select(-1);
    syncMt();
    roll.fit();
    if (leave && b && b.close) b.close();
  }
  bindClose.addEventListener('click', () => boundClose(true));
  bindPlay.addEventListener('click', () => bound && bound.b.play && bound.b.play());
  window.addEventListener('arrange-history', () => bound && boundPull());
  _seqBindFn = (b) => {
    if (!b || !b.get || !b.get()) return;
    bound = { b, slot: { notes: [], set: {} }, len: 32, ctl: [], looped: false, offset: 0, placed: 0, lane: 'vel' };
    root.dataset.bound = '1';
    bindBar.hidden = false;
    showMode('clip');
    setView('edit');
    boundPull();
    setTimeout(() => bound && roll.fit(true), 80);
  };

  async function noteOp(name, op, a = 0, b = 0, c = 0) {
    if (!bound) return;
    const ns = cur().notes;
    if (!ns.length) return say('No notes to change');
    const sel = roll.selection();
    const recs = new Float32Array(ns.length * 7);
    ns.forEach((n, i) => {
      const r = fromRoll(n);
      recs.set([r.start, r.len, r.pitch, r.vel, r.mute ? 1 : 0, r.chance, sel.includes(n) ? 1 : 0], i * 7);
    });
    const res = await bound.b.notesOp(op, recs, a, b, c);
    if (!bound || !res || !res.pcm) return;
    const out = [];
    const pick = [];
    for (let i = 0; i + 6 < res.pcm.length; i += 7) {
      const n = { s: res.pcm[i] / BIND_U, l: res.pcm[i + 1] / BIND_U, p: res.pcm[i + 2], v: res.pcm[i + 3] * 16 - 1, m: res.pcm[i + 4] >= 0.5, ch: res.pcm[i + 5] };
      out.push(n);
      if (res.pcm[i + 6] >= 0.5) pick.push(n);
    }
    cur().notes = out;
    roll.selectNotes(sel.length ? pick : []);
    boundPush(name);
    roll.draw();
  }
  const opGroup = (label) => {
    const g = seqEl('div', 'sq-ops-group');
    g.appendChild(seqEl('span', 'sq-ops-lbl', label));
    opsEl.appendChild(g);
    return g;
  };
  const opBtn = (g, key, text, title, fn) => {
    const b = seqBtn('s2-toggle sq-op sq-op-' + key, text, title);
    b.dataset.op = key;
    b.addEventListener('click', fn);
    g.appendChild(b);
    return b;
  };
  const opSel = (g, cls, title, opts, def) => {
    const s = seqEl('select', 's2-select sq-sel ' + cls);
    s.setAttribute('aria-label', title);
    s.title = title;
    opts.forEach(([t, v]) => {
      const o = seqEl('option', '', t);
      o.value = String(v);
      if (v === def) o.selected = true;
      s.appendChild(o);
    });
    g.appendChild(s);
    return s;
  };
  const pct = [['100%', 1], ['75%', 0.75], ['50%', 0.5], ['25%', 0.25]];
  {
    const g = opGroup('PITCH');
    opBtn(g, 'oct-down', 'OCT −', 'Transpose down an octave', () => noteOp('Transpose notes', 0, -12));
    opBtn(g, 'semi-down', 'SEMI −', 'Transpose down a semitone', () => noteOp('Transpose notes', 0, -1));
    opBtn(g, 'semi-up', 'SEMI +', 'Transpose up a semitone', () => noteOp('Transpose notes', 0, 1));
    opBtn(g, 'oct-up', 'OCT +', 'Transpose up an octave', () => noteOp('Transpose notes', 0, 12));
    opBtn(g, 'invert', 'INVERT', 'Mirror the pitches around the middle of the selection', () => noteOp('Invert notes', 11));
    opBtn(g, 'fold', 'TO SCALE', 'Move every note to the nearest note of the key and scale', () => {
      let mask = 0;
      for (let i = 0; i < 12; i++) if (mt.scale === 12 || engine.inScale(mt.root, mt.scale, mt.root + i)) mask |= 1 << i;
      noteOp('Fold to scale', 13, mt.root, mask);
    });
  }
  {
    const g = opGroup('TIME');
    const qStr = opSel(g, 'sq-op-qstr', 'Quantise strength', pct, 1);
    const qSwing = opSel(g, 'sq-op-qswing', 'Quantise swing', [['Swing 0%', 0], ['Swing 25%', 0.25], ['Swing 50%', 0.5], ['Swing 75%', 0.75], ['Swing 100%', 1]], 0);
    opBtn(g, 'quantise', 'QUANTISE', 'Move note starts to the grid by the chosen strength and swing', () =>
      noteOp('Quantise notes', 1, (gridSel.selectedIndex === 0 ? 2 : snapTicks()) * BIND_U, Number(qStr.value), Number(qSwing.value))
    );
    opBtn(g, 'legato', 'LEGATO', 'Stretch each note to the start of the next', () => noteOp('Legato', 2));
    opBtn(g, 'reverse', 'REVERSE', 'Play the selection backwards', () => noteOp('Reverse notes', 10));
    opBtn(g, 'double', '×2', 'Double the time of the selection', () => noteOp('Double time', 12, 2));
    opBtn(g, 'halve', '÷2', 'Halve the time of the selection', () => noteOp('Halve time', 12, 0.5));
  }
  {
    const g = opGroup('NOTES');
    opBtn(g, 'split', 'SPLIT', 'Split notes at the playhead, or in half', () => {
      const pt = bound ? bound.b.playTick() : -1;
      noteOp('Split notes', 6, pt > 0 ? pt : 0);
    });
    const chopN = opSel(g, 'sq-op-chop-n', 'Chop parts', [['2', 2], ['3', 3], ['4', 4], ['8', 8], ['16', 16]], 4);
    opBtn(g, 'chop', 'CHOP', 'Cut each note into equal parts', () => noteOp('Chop notes', 9, Number(chopN.value)));
    opBtn(g, 'join', 'JOIN', 'Join the selected notes of each pitch into one', () => noteOp('Join notes', 7));
    opBtn(g, 'mute', 'MUTE', 'Mute or unmute the notes', () => noteOp('Mute notes', 8, 2));
    opBtn(g, 'dup', 'DUPLICATE', 'Repeat the selection right after itself', () => noteOp('Duplicate notes', 15));
    const chance = opSel(g, 'sq-op-chance', 'Chance that a note plays', [['Chance 100%', 1], ['Chance 75%', 0.75], ['Chance 50%', 0.5], ['Chance 25%', 0.25], ['Chance 10%', 0.1]], 1);
    chance.addEventListener('change', () => noteOp('Note chance', 14, Number(chance.value)));
  }
  {
    const g = opGroup('VELOCITY');
    opBtn(g, 'vel-up', 'RAMP ↑', 'Velocity rising across the selection', () => noteOp('Velocity ramp', 3, 0.25, 1));
    opBtn(g, 'vel-down', 'RAMP ↓', 'Velocity falling across the selection', () => noteOp('Velocity ramp', 3, 1, 0.25));
    opBtn(g, 'vel-random', 'RANDOM', 'Vary the velocities at random', () => noteOp('Randomise velocity', 4, 0.2, 0, newSeed()));
    opBtn(g, 'vel-more', 'VEL +', 'Scale the velocities up', () => noteOp('Scale velocity', 5, 1.25));
    opBtn(g, 'vel-less', 'VEL −', 'Scale the velocities down', () => noteOp('Scale velocity', 5, 0.8));
  }
  {
    const g = opGroup('CLIPBOARD');
    opBtn(g, 'copy', 'COPY', 'Copy the selected notes, or all of them', () => {
      if (!bound) return;
      const sel = roll.selection();
      const src = sel.length ? sel : cur().notes;
      if (!src.length) return;
      const lo = Math.min(...src.map((n) => n.s));
      _seqNoteClip = src.map((n) => ({ ...n, s: n.s - lo }));
      say(`Copied ${src.length} notes`);
    });
    opBtn(g, 'paste', 'PASTE', 'Paste the copied notes at the playhead, or at the left edge of the view', () => {
      if (!bound || !_seqNoteClip || !_seqNoteClip.length) return;
      const st = bindStep();
      const pt = bound.b.playTick();
      const at = pt >= 0 ? Math.floor(pt / BIND_U / st) * st : Math.ceil(Math.max(0, roll.viewStart()) / st) * st;
      const add = _seqNoteClip.slice(0, Math.max(0, noteCap() - cur().notes.length)).map((n) => ({ ...n, s: n.s + at }));
      cur().notes = cur().notes.concat(add);
      roll.selectNotes(add);
      boundPush('Paste notes');
      roll.draw();
    });
  }

  // ----- CREATE: MIDI tools computed by the engine -----
  const MT_STEP = [['1/32', 1], ['1/16', 2], ['1/8', 4], ['1/4', 8]];
  const MT_CHORD = { name: 'Chord', def: 0, opts: [['Triad', 0], ['7th', 1], ['9th', 2]] };
  const MT_INV = { name: 'Inversion', def: 0, min: 0, max: 3 };
  const MT_SPREAD = { name: 'Voicing', def: 0, opts: [['Close', 0], ['Open', 1]] };
  const MT_STRUM = { name: 'Strum', def: 0, min: 0, max: 8, unit: '/32' };
  const MT_PCT = (name, def, min) => ({ name, def, min: min == null ? 0 : min, max: 1, step: 0.05, pct: true });
  const MT_TOOLS = [
    { id: 1, group: 'Chords', name: 'Chords from notes', params: [MT_CHORD, MT_INV, MT_SPREAD, MT_STRUM, { name: 'Keep root', def: 1, opts: [['Yes', 1], ['No', 0]] }] },
    { id: 2, group: 'Chords', name: 'Progression', params: [MT_CHORD, MT_INV, MT_SPREAD, MT_STRUM, { name: 'Chord length', def: 32, opts: [['1/4', 8], ['1/2', 16], ['1 bar', 32], ['2 bars', 64]] }, { name: 'Octave', def: 3, min: 1, max: 6 }, { name: 'Progression', def: -1, opts: [['Random', -1], ['I vi IV V', 0], ['I V vi IV', 1], ['vi IV I V', 2], ['I IV V IV', 3], ['ii V I I', 4], ['I vii vi V', 5], ['I IV I V', 6], ['vi V IV V', 7]] }] },
    { id: 3, group: 'Patterns', name: 'Euclidean rhythm', params: [{ name: 'Pulses', def: 5, min: 0, max: 32 }, { name: 'Steps', def: 16, min: 1, max: 32 }, { name: 'Rotate', def: 0, min: 0, max: 31 }, { name: 'Step', def: 2, opts: MT_STEP }, { name: 'Octave', def: 2, min: 0, max: 6 }, { name: 'Degree', def: 0, min: -7, max: 7 }, MT_PCT('Accent', 0.5)] },
    { id: 4, group: 'Patterns', name: 'Probability bass', params: [MT_PCT('Density', 0.6), { name: 'Step', def: 2, opts: MT_STEP }, { name: 'Octave', def: 1, min: 0, max: 5 }, { name: 'Range', def: 4, min: 0, max: 14 }, MT_PCT('Root bias', 0.5), MT_PCT('Octave jumps', 0.15), MT_PCT('Long notes', 0.2)] },
    { id: 5, group: 'Patterns', name: 'Rolling bass', params: [{ name: 'Pattern', def: 0, opts: [['- x x x', 0], ['- x - x', 1], ['- - x x', 2], ['x - x x', 3], ['- x x -', 4]] }, { name: 'Octave', def: 1, min: 0, max: 5 }, MT_PCT('Variation', 0.15), { name: 'Follow notes', def: 1, opts: [['Yes', 1], ['No', 0]] }] },
    { id: 6, group: 'Patterns', name: 'Melody walker', params: [{ name: 'Step', def: 2, opts: MT_STEP }, { name: 'Max leap', def: 2, min: 1, max: 7 }, { name: 'Range oct', def: 1, min: 1, max: 3 }, MT_PCT('Rests', 0.2), MT_PCT('Long notes', 0.25), { name: 'Octave', def: 3, min: 1, max: 6 }] },
    { id: 7, group: 'Patterns', name: 'Arpeggiate', params: [{ name: 'Direction', def: 0, opts: [['Up', 0], ['Down', 1], ['Up/Down', 2], ['Random', 3]] }, { name: 'Rate', def: 2, opts: MT_STEP }, { name: 'Octaves', def: 1, min: 1, max: 3 }, MT_PCT('Gate', 0.9, 0.1)] },
    { id: 8, group: 'Randomise', name: 'Pitch in scale', params: [MT_PCT('Amount', 0.5), { name: 'Range', def: 3, min: 1, max: 14 }] },
    { id: 9, group: 'Randomise', name: 'Velocity', params: [MT_PCT('Amount', 0.5), { name: 'Centre', def: -1, opts: [['Keep', -1], ['Soft', 6], ['Mid', 10], ['Hard', 14]] }] },
    { id: 10, group: 'Randomise', name: 'Humanise timing', params: [MT_PCT('Timing', 0.3), MT_PCT('Velocity', 0.2)] },
    { id: 11, group: 'Randomise', name: 'Note length', params: [{ name: 'Min', def: 1, min: 1, max: 64, unit: '/32' }, { name: 'Max', def: 8, min: 1, max: 64, unit: '/32' }, { name: 'Step', def: 1, opts: MT_STEP }] },
    { id: 12, group: 'Randomise', name: 'Density', params: [MT_PCT('Thin / fill', -0.3, -1), { name: 'Step', def: 2, opts: MT_STEP }] },
    { id: 0, group: 'Transform', name: 'Fold to scale', params: [] },
    { id: 13, group: 'Transform', name: 'Transpose', params: [{ name: 'Amount', def: 12, min: -24, max: 24 }, { name: 'Mode', def: 0, opts: [['Semitones', 0], ['Scale steps', 1]] }] },
    { id: 14, group: 'Transform', name: 'Invert', params: [{ name: 'Fold to scale', def: 1, opts: [['Yes', 1], ['No', 0]] }] },
    { id: 15, group: 'Transform', name: 'Reverse', params: [] },
    { id: 16, group: 'Transform', name: 'Double / halve time', params: [{ name: 'Mode', def: 0, opts: [['Double time', 0], ['Half time', 1]] }] },
    { id: 17, group: 'Transform', name: 'Quantise', params: [{ name: 'Grid', def: 2, opts: [['1/32', 1], ['1/16', 2], ['1/8', 4], ['1/4', 8], ['1/8T', 8 / 3], ['1/16T', 4 / 3]] }, MT_PCT('Strength', 1), { name: 'Lengths', def: 0, opts: [['Keep', 0], ['Quantise', 1]] }] },
    { id: 18, group: 'Transform', name: 'Legato', params: [{ name: 'Gap', def: 0, min: 0, max: 8, unit: '/32' }] },
  ];
  const MT_SCALES = ['Major', 'Minor', 'Dorian', 'Phrygian', 'Lydian', 'Mixolydian', 'Locrian', 'Harmonic Minor', 'Melodic Minor', 'Major Pent', 'Minor Pent', 'Blues', 'Chromatic'];
  const mtTool = () => MT_TOOLS.find((t) => t.id === mt.tool) || MT_TOOLS[0];
  const mtVals = () => {
    const t = mtTool();
    if (!mt.vals[t.id]) mt.vals[t.id] = t.params.map((p) => p.def);
    return mt.vals[t.id];
  };

  const createEl = seqEl('div', 'sq-create');
  createEl.hidden = true;
  rollWrap.insertBefore(createEl, rollBar);
  const mtRow1 = seqEl('div', 'sq-mt-row');
  createEl.appendChild(mtRow1);
  const keySel = seqEl('select', 's2-select sq-sel sq-mt-key');
  keySel.setAttribute('aria-label', 'Key');
  SEQ_NOTE_NAMES.forEach((n, i) => {
    const o = seqEl('option', '', n);
    o.value = String(i);
    keySel.appendChild(o);
  });
  const scaleSel = seqEl('select', 's2-select sq-sel sq-mt-scale');
  scaleSel.setAttribute('aria-label', 'Scale');
  MT_SCALES.forEach((n, i) => {
    const o = seqEl('option', '', n);
    o.value = String(i);
    scaleSel.appendChild(o);
  });
  mtRow1.appendChild(field('KEY', keySel));
  mtRow1.appendChild(field('SCALE', scaleSel));
  const toolSel = seqEl('select', 's2-select sq-sel sq-mt-tool');
  toolSel.setAttribute('aria-label', 'MIDI tool');
  let og = null;
  MT_TOOLS.forEach((t) => {
    if (!og || og.label !== t.group) {
      og = seqEl('optgroup');
      og.label = t.group;
      toolSel.appendChild(og);
    }
    const o = seqEl('option', '', t.name);
    o.value = String(t.id);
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

  function mtRun() {
    const s = cur();
    if (!mt.base) {
      mt.base = seqClone(s.notes);
      mt.baseSel = s.notes.map((n) => roll.isSelected(n));
    }
    const input = mt.base.map((n, i) => ({ ...n, sel: mt.baseSel[i] }));
    const out = engine.runMidiTool ? engine.runMidiTool(mt.tool, input, { params: mtVals(), clipLen: lenTicks(), root: mt.root, scale: mt.scale, seed: mt.seed, maxNotes: SEQ_CLIP_NOTES }) : null;
    if (!out) {
      say('The MIDI tools need the WebAssembly engine');
      mt.base = null;
      return;
    }
    s.notes = out.map((n) => ({ s: n.s, l: n.l, p: n.p, v: n.v }));
    roll.selectNotes(s.notes.filter((n, i) => out[i].sel));
    writeClipNotes(false);
    roll.reveal();
    if (out.length >= SEQ_CLIP_NOTES) say(`Limited to ${SEQ_CLIP_NOTES} notes`);
    syncMt();
  }
  function mtKeep() {
    if (!mt.base) return;
    hist.undo.push(mt.base);
    hist.redo = [];
    mt.base = null;
    if (bound) boundPush('MIDI tool');
    syncMt();
    roll.draw();
  }
  function mtRevert() {
    if (!mt.base) return;
    cur().notes = mt.base;
    mt.base = null;
    roll.select(-1);
    writeClipNotes(false);
    syncMt();
  }
  function buildParams() {
    mtParams.innerHTML = '';
    const t = mtTool();
    const vals = mtVals();
    t.params.forEach((p, i) => {
      let ctl;
      if (p.opts) {
        ctl = seqEl('select', 's2-select sq-sel sq-mt-opt');
        ctl.setAttribute('aria-label', p.name);
        p.opts.forEach(([lbl, v]) => {
          const o = seqEl('option', '', lbl);
          o.value = String(v);
          ctl.appendChild(o);
        });
        ctl.value = String(vals[i]);
        ctl.addEventListener('change', () => {
          vals[i] = Number(ctl.value);
          mtRun();
        });
      } else {
        ctl = seqEl('div', 's2-stepper sq-step sq-mt-num');
        const dec = seqBtn('s2-step-btn', '−', `${p.name} down`);
        const val = seqEl('span', 'sq-step-val sq-mt-val');
        const inc = seqBtn('s2-step-btn', '+', `${p.name} up`);
        const step = p.step || 1;
        const show = () => (val.textContent = p.pct ? Math.round(vals[i] * 100) + '%' : String(vals[i]) + (p.unit || ''));
        const bump = (d) => {
          vals[i] = Math.max(p.min, Math.min(p.max, Math.round((vals[i] + d * step) / step) * step));
          show();
          mtRun();
        };
        dec.addEventListener('click', () => bump(-1));
        inc.addEventListener('click', () => bump(1));
        ctl.appendChild(dec);
        ctl.appendChild(val);
        ctl.appendChild(inc);
        show();
      }
      mtParams.appendChild(field(p.name.toUpperCase(), ctl));
    });
  }
  function syncMt() {
    keySel.value = String(mt.root);
    scaleSel.value = String(mt.scale);
    toolSel.value = String(mt.tool);
    seedBtn.textContent = 'SEED ' + mt.seed;
    keepBtn.disabled = !mt.base;
    revertBtn.disabled = !mt.base;
    const n = mt.base ? mt.baseSel.filter(Boolean).length : roll.selection().length;
    mtTarget.textContent = (n ? `Works on ${n} selected note${n > 1 ? 's' : ''}` : 'Works on the whole clip') + (mt.base ? ' · preview: KEEP or REVERT' : '');
  }
  keySel.addEventListener('change', () => {
    mt.root = Number(keySel.value);
    clip.key = mt.root;
    save();
    if (mt.base) mtRun();
    roll.draw();
  });
  scaleSel.addEventListener('change', () => {
    mt.scale = Number(scaleSel.value);
    clip.scale = mt.scale;
    save();
    if (mt.base) mtRun();
    roll.draw();
  });
  toolSel.addEventListener('change', () => {
    mt.tool = Number(toolSel.value);
    buildParams();
    if (mt.base) mtRun();
    else syncMt();
  });
  seedBtn.addEventListener('click', () => {
    const txt = window.prompt('Seed', String(mt.seed));
    const v = txt == null ? NaN : Number(txt);
    if (Number.isFinite(v)) {
      mt.seed = Math.abs(Math.round(v)) % 1e9;
      mtRun();
    }
  });
  applyBtn.addEventListener('click', mtRun);
  rerollBtn.addEventListener('click', () => {
    mt.seed = newSeed();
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
    if (!create && mt.base) mtKeep();
    syncMt();
    roll.closeMenu();
    roll.draw();
  }
  editViewBtn.addEventListener('click', () => setView('edit'));
  createViewBtn.addEventListener('click', () => setView('create'));
  buildParams();
  setTool('draw');
  syncMt();

  function exportMidi() {
    const s = cur();
    if (!s.notes.length) {
      say('The clip is empty');
      return false;
    }
    const len16 = Math.round(gp(SEQ_ID.CLIP_LENGTH));
    const inside = liveNotes(s).filter((n) => n.s < len16 * 2).map((n) => ({ ...n, l: Math.min(n.l, len16 * 2 - n.s) }));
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
  clipOps.appendChild(seqEl('span', 'sq-hint', 'DRAW: tap to add, drag a note to move, drag its end to resize, hold a note for its menu. SELECT: drag a box. Two fingers: pinch to zoom, drag to scroll. Drag the ruler to set the length.'));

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
    if (root.dataset.mode === 'clip' && root.offsetParent !== null) {
      const bt = bound ? bound.b.playTick() : -1;
      roll.setPlayTick(bound ? (bt >= 0 ? bt / BIND_U : -1) : pos >= 0 ? pos : -1);
    }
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

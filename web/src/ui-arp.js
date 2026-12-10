// ARP module of the ARP / CLIP page: arp panes, 12 arp slots and pattern controls.

import { SEQ_ID, SEQ_SHAPE_NAMES, SEQ_RANGE_SHAPE_NAMES, SEQ_RATE_NAMES, SEQ_QUANT_NAMES } from './seq-data.js';
import { SEQ_ARP, seqEl, seqBtn } from './ui-seq.js';
import { TELE } from './web-audio.js';
import { CURVE_GESTURE, CURVE_FLAG, rustIds } from './web-audio.js';

const ARP_PANE = rustIds('ARP_PANE');

export function mountArpUi(ctx) {
  const {
    host, root, reg, gp, sq, sqText, sqState, sqSet, active, slotOp,
    save, say, pSel, withArrows, pCheck, pStep, field, pane, knob, dropIns, slotRail, op, applySlot, bankAction, fillBankSel,
  } = ctx;

  const arpEl = seqEl('div', 'sq-arp');
  root.appendChild(arpEl);
  const accent = getComputedStyle(document.documentElement).getPropertyValue('--s2-purple').trim() || '#b25efc';

  const ARP_RATE_IDS = [SEQ_ID.ARP_RATE_HZ_MODE, SEQ_ID.ARP_RATE, SEQ_ID.ARP_RATE_HZ, SEQ_ID.ARP_TRIP, SEQ_ID.ARP_DOT];
  const rateText = () => sqText('seq_rate_text', ...ARP_RATE_IDS.map(gp));
  const arpSlotLabel = (i) => ({ name: sqText('seq_arp_slot_label', i, 0), rate: sqText('seq_arp_slot_label', i, 1) });
  const arpKnob = (el, id, label) => knob(el, id, label, 44, accent);

  // slot rail: bank, 12 arp slots, slot actions
  const arpBankSel = seqEl('select', 's2-select sq-sel sq-bank-sel');
  arpBankSel.setAttribute('aria-label', 'Arp bank');
  const rail = slotRail(SEQ_ARP, 'Arp', arpBankSel);
  arpEl.appendChild(rail.el);
  rail.slots.forEach((sl, i) => {
    sl.rate = seqEl('span', 'sq-slot-sub');
    sl.pick.appendChild(sl.rate);
    sl.pick.addEventListener('click', () => selectArp(i, true));
    sl.play.addEventListener('click', () => {
      host.ensureRunning().catch(() => {});
      host.arpSlotPlay(i);
    });
  });
  op(rail.ops, 'RENAME', 'Rename this arp', () => {
    const txt = window.prompt('Arp name', arpSlotLabel(active(SEQ_ARP)).name);
    if (txt == null) return;
    slotOp(SEQ_ARP, 0, txt);
    syncArpBank();
    save();
  });
  op(rail.ops, 'COPY', 'Copy this arp', () => {
    slotOp(SEQ_ARP, 1);
    say('Arp copied');
  });
  op(rail.ops, 'PASTE', 'Paste the copied arp into this slot', () => {
    if (!slotOp(SEQ_ARP, 2)) return say('Copy an arp first');
    pushArp(active(SEQ_ARP), true);
  });
  op(rail.ops, 'ERASE', 'Reset this slot to the init arp', () => {
    slotOp(SEQ_ARP, 3);
    pushArp(active(SEQ_ARP), true);
  });

  const arpMain = seqEl('div', 'sq-arp-main');
  arpEl.appendChild(arpMain);
  // Hosts of the pattern editor and its lanes; they stay out of the layout until something mounts in them.
  const arpStage = seqEl('div', 'sq-arp-stage');
  arpStage.hidden = true;
  const arpGrid = seqEl('div', 'sq-arp-grid');
  const arpLanes = seqEl('div', 'sq-lanes sq-arp-lanes');
  arpStage.appendChild(arpGrid);
  arpStage.appendChild(arpLanes);
  arpMain.appendChild(arpStage);
  mountArpGraph();
  const arpPanes = seqEl('div', 'sq-arp-panes');
  arpMain.appendChild(arpPanes);
  // Which panes show, and which start folded on small screens, is decided by the Rust engine (seq_arp_pane_state).
  const panes = {};
  const arpPane = (key, title, cls) => {
    const p = pane(title, cls, sq('seq_arp_pane_state', ARP_PANE[key], gp(SEQ_ID.ARP_SHAPE)) === 1);
    panes[ARP_PANE[key]] = p;
    return p;
  };

  // PATTERN: what is played and how fast
  const aPattern = arpPane('pattern', 'PATTERN', 'sq-pane-pattern');
  aPattern.body.appendChild(field('SHAPE', withArrows(pSel(SEQ_ID.ARP_SHAPE, SEQ_SHAPE_NAMES, 'Arp shape')), 'sq-wide'));
  const rateRow = seqEl('div', 'sq-rate-row');
  rateRow.setAttribute('role', 'group');
  rateRow.setAttribute('aria-label', 'Arp rate');
  const rateMode = seqEl('div', 'sq-seg');
  const bpmBtn = seqBtn('sq-seg-btn', 'BPM', 'Rate synced to tempo');
  const hzBtn = seqBtn('sq-seg-btn', 'HZ', 'Rate in Hertz');
  bpmBtn.addEventListener('click', () => host.setParam(SEQ_ID.ARP_RATE_HZ_MODE, 0, true));
  hzBtn.addEventListener('click', () => host.setParam(SEQ_ID.ARP_RATE_HZ_MODE, 1, true));
  rateMode.appendChild(bpmBtn);
  rateMode.appendChild(hzBtn);
  rateRow.appendChild(rateMode);
  const rateKnobs = seqEl('div', 'sq-rate-knobs');
  const syncKnob = arpKnob(rateKnobs, SEQ_ID.ARP_RATE, 'RATE');
  const hzKnob = arpKnob(rateKnobs, SEQ_ID.ARP_RATE_HZ, 'RATE');
  rateRow.appendChild(rateKnobs);
  const rateVal = seqEl('span', 'sq-value sq-rate-val');
  rateVal.setAttribute('aria-live', 'off');
  rateRow.appendChild(rateVal);
  const tripBtn = seqBtn('s2-toggle is-purple sq-trip', 'TRIP', 'Triplet rate');
  const dotBtn = seqBtn('s2-toggle is-purple sq-dot', 'DOT', 'Dotted rate');
  const feel = (which) => {
    const next = sq('seq_feel_toggle', gp(SEQ_ID.ARP_TRIP), gp(SEQ_ID.ARP_DOT), which);
    host.pushUndo();
    host.setParam(SEQ_ID.ARP_TRIP, next & 1, false);
    host.setParam(SEQ_ID.ARP_DOT, next >> 1, false);
  };
  tripBtn.addEventListener('click', () => feel(0));
  dotBtn.addEventListener('click', () => feel(1));
  const feelBtns = seqEl('div', 'sq-feel');
  feelBtns.appendChild(tripBtn);
  feelBtns.appendChild(dotBtn);
  rateRow.appendChild(feelBtns);
  aPattern.body.appendChild(rateRow);
  const syncRate = () => {
    const hz = gp(SEQ_ID.ARP_RATE_HZ_MODE) >= 0.5;
    const trip = gp(SEQ_ID.ARP_TRIP) >= 0.5;
    const dot = gp(SEQ_ID.ARP_DOT) >= 0.5;
    bpmBtn.classList.toggle('is-active', !hz);
    hzBtn.classList.toggle('is-active', hz);
    bpmBtn.setAttribute('aria-pressed', hz ? 'false' : 'true');
    hzBtn.setAttribute('aria-pressed', hz ? 'true' : 'false');
    syncKnob.el.style.display = hz ? 'none' : '';
    hzKnob.el.style.display = hz ? '' : 'none';
    tripBtn.classList.toggle('is-active', trip);
    dotBtn.classList.toggle('is-active', dot);
    tripBtn.setAttribute('aria-pressed', trip ? 'true' : 'false');
    dotBtn.setAttribute('aria-pressed', dot ? 'true' : 'false');
    tripBtn.disabled = hz;
    dotBtn.disabled = hz;
    rateVal.textContent = rateText();
  };
  ARP_RATE_IDS.forEach((id) => reg(id, syncRate));
  arpPanes.appendChild(aPattern.el);

  // PATTERN EDITOR: settings of the pattern graph, filled from the Rust parameter list below
  const aEditor = arpPane('editor', 'PATTERN EDITOR', 'sq-pane-editor');
  arpPanes.appendChild(aEditor.el);

  // TRANSPOSE: how the pattern climbs
  const aTrans = arpPane('trans', 'TRANSPOSE', 'sq-pane-trans');
  aTrans.body.appendChild(field('SHIFT', pStep(SEQ_ID.ARP_SHIFT, 'Transpose shift')));
  aTrans.body.appendChild(field('RANGE', pStep(SEQ_ID.ARP_RANGE, 'Transpose range')));
  aTrans.body.appendChild(field('RANGE SHAPE', withArrows(pSel(SEQ_ID.ARP_RANGE_SHAPE, SEQ_RANGE_SHAPE_NAMES, 'Transpose range shape')), 'sq-wide'));
  arpPanes.appendChild(aTrans.el);

  // PLAYBACK: how each step sounds
  const aPlay = arpPane('play', 'PLAYBACK', 'sq-pane-play');
  const playBtns = seqEl('div', 'sq-play-btns');
  const mkParamToggle = (id, label, title) => {
    const b = seqBtn('s2-toggle is-purple', label, title);
    b.addEventListener('click', () => host.setParam(id, gp(id) >= 0.5 ? 0 : 1, true));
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
  arpKnob(playKnobs, SEQ_ID.ARP_GATE, 'GATE');
  arpKnob(playKnobs, SEQ_ID.ARP_REPEATS, 'REPEATS');
  arpKnob(playKnobs, SEQ_ID.ARP_OFFSET, 'OFFSET');
  arpKnob(playKnobs, SEQ_ID.ARP_CHANCE, 'CHANCE');
  aPlay.body.appendChild(playKnobs);
  arpPanes.appendChild(aPlay.el);

  // RETRIGGER: when the pattern starts over
  const aRetrig = arpPane('retrig', 'RETRIGGER', 'sq-pane-retrig');
  aRetrig.body.appendChild(pCheck(SEQ_ID.ARP_RT_LAUNCH, 'LAUNCH'));
  aRetrig.body.appendChild(pCheck(SEQ_ID.ARP_RT_NOTE, 'NOTE'));
  aRetrig.body.appendChild(pCheck(SEQ_ID.ARP_RT_FIRST, 'FIRST'));
  const rtRate = seqEl('div', 'sq-inline');
  rtRate.appendChild(pCheck(SEQ_ID.ARP_RT_RATE_ON, 'RATE'));
  rtRate.appendChild(pSel(SEQ_ID.ARP_RT_RATE, SEQ_RATE_NAMES, 'Retrigger rate'));
  aRetrig.body.appendChild(rtRate);
  arpPanes.appendChild(aRetrig.el);

  // VELOCITY: fade of the note velocities
  const aVel = arpPane('vel', 'VELOCITY', 'sq-pane-vel');
  const velChecks = seqEl('div', 'sq-inline');
  velChecks.appendChild(pCheck(SEQ_ID.ARP_VEL_ON, 'ON'));
  velChecks.appendChild(pCheck(SEQ_ID.ARP_VEL_RETRIG, 'RETRIG'));
  aVel.body.appendChild(velChecks);
  const velKnobs = seqEl('div', 'sq-knobs');
  arpKnob(velKnobs, SEQ_ID.ARP_VEL_DECAY, 'DECAY');
  arpKnob(velKnobs, SEQ_ID.ARP_VEL_TARGET, 'TARGET');
  aVel.body.appendChild(velKnobs);
  reg(SEQ_ID.ARP_VEL_ON, () => aVel.el.classList.toggle('is-off', gp(SEQ_ID.ARP_VEL_ON) < 0.5));
  arpPanes.appendChild(aVel.el);

  // LAUNCH: settings of the whole arp module
  const aGlobal = arpPane('launch', 'LAUNCH', 'sq-pane-global');
  aGlobal.body.appendChild(field('QUANTISE', pSel(SEQ_ID.ARP_LAUNCH_QUANT, SEQ_QUANT_NAMES, 'Arp launch quantise')));
  const arpEditAll = seqBtn('s2-toggle is-purple sq-edit-all', 'EDIT ALL', 'Apply arp edits to all 12 slots');
  arpEditAll.addEventListener('click', () => {
    sqSet(SEQ_ARP, 2, sqState(SEQ_ARP, 2) ? 0 : 1);
    syncArpBank();
    save();
  });
  aGlobal.body.appendChild(arpEditAll);
  arpPanes.appendChild(aGlobal.el);

  // Rust engine parameters without a fixed place land in the pane their name points at.
  const aMore = arpPane('more', 'MORE', 'sq-pane-more');
  arpPanes.appendChild(aMore.el);
  dropIns('ARP', Object.values(panes).map((p) => ['', p]), accent, (id) => panes[sq('seq_arp_pane_of', id)]);
  const filled = Object.keys(panes).filter((k) => panes[k].body.children.length);
  const syncPanes = () => {
    const shape = gp(SEQ_ID.ARP_SHAPE);
    filled.forEach((k) => (panes[k].el.hidden = !sq('seq_arp_pane_state', Number(k), shape)));
    arpPanes.querySelectorAll('[data-param]').forEach((el) => (el.hidden = !sq('seq_arp_field_shown', Number(el.dataset.param), gp(SEQ_ID.ARP_PAT_MODE))));
  };
  reg(SEQ_ID.ARP_SHAPE, syncPanes);
  reg(SEQ_ID.ARP_PAT_MODE, syncPanes);

  arpMain.appendChild(seqEl('p', 'sq-hint', 'Hold keys to arpeggiate. LATCH keeps them going; a playing CLIP also feeds the arp.'));

  function pushArp(i, undo) {
    if (undo) host.pushUndo();
    sq('seq_select', SEQ_ARP, i);
    applySlot(SEQ_ARP);
    syncArpBank();
    save();
  }
  function selectArp(i, undo) {
    if (i === active(SEQ_ARP)) return syncArpBank();
    pushArp(i, undo);
  }
  function syncArpBank() {
    fillBankSel(arpBankSel, SEQ_ARP, 'Save Arp Bank…');
    const all = !!sqState(SEQ_ARP, 2);
    arpEditAll.classList.toggle('is-active', all);
    arpEditAll.setAttribute('aria-pressed', all ? 'true' : 'false');
    rail.slots.forEach((sl, i) => {
      const lbl = arpSlotLabel(i);
      sl.name.textContent = lbl.name;
      sl.rate.textContent = lbl.rate;
    });
    const tele = host.getTelemetry();
    arpPlaying = tele ? tele[TELE.arpSlotPlaying] : 0;
    rail.mark(active(SEQ_ARP), host.seqNumsOut(sq('seq_rail_playing', SEQ_ARP, gp(SEQ_ID.ARP_ON) >= 0.5 ? 1 : 0, arpPlaying)));
  }
  let arpPlaying = 0;
  ctx.arpRenderFrame = (t) => {
    if (t && t[TELE.arpSlotPlaying] !== arpPlaying) syncArpBank();
  };
  arpBankSel.addEventListener('change', () => {
    bankAction(arpBankSel, SEQ_ARP, 'Arp');
    syncArpBank();
  });
  reg(SEQ_ID.ARP_ON, syncArpBank);

  // Pattern graph: the Rust engine edits the pattern events and draws the grid (crates/dsp/src/arp_graph.rs)
  function mountArpGraph() {
    const cv = seqEl('canvas', 'sq-arp-canvas');
    cv.style.touchAction = 'none';
    cv.setAttribute('role', 'img');
    cv.setAttribute('aria-label', 'Arp pattern: double-click adds or removes a step event, Alt double-click accents it, drag an event to move it or its end to resize it');
    arpGrid.appendChild(cv);
    // ACCENT lane under the graph: a double click or double tap accents the events at that time
    const lane = seqEl('div', 'sq-arp-lane');
    lane.appendChild(seqEl('span', 's2-micro-lbl sq-arp-lane-lbl', 'ACCENT'));
    const acv = seqEl('canvas', 'sq-arp-accent');
    acv.style.touchAction = 'none';
    acv.setAttribute('role', 'img');
    acv.setAttribute('aria-label', 'Accent lane: double-click or double-tap accents the step events at that time');
    lane.appendChild(acv);
    arpLanes.appendChild(lane);
    acv.addEventListener('dblclick', (ev) => {
      ev.preventDefault();
      host.arpAccentGesture(CURVE_GESTURE.double, ev.offsetX, acv.clientWidth);
    });
    let down = false;
    const size = () => [cv.clientWidth, cv.clientHeight];
    const flags = (ev) => (ev.altKey ? CURVE_FLAG.all : 0) | (ev.pointerType === 'touch' ? CURVE_FLAG.touch : 0);
    const send = (kind, ev) => {
      const [w, h] = size();
      host.arpGraphGesture(kind, ev.offsetX, ev.offsetY, w, h, flags(ev));
    };
    cv.addEventListener('pointerdown', (ev) => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      cv.setPointerCapture(ev.pointerId);
      down = true;
      send(CURVE_GESTURE.down, ev);
    });
    cv.addEventListener('pointermove', (ev) => {
      if (down) send(CURVE_GESTURE.move, ev);
    });
    const end = (ev) => {
      if (!down) return;
      down = false;
      send(CURVE_GESTURE.up, ev);
    };
    cv.addEventListener('pointerup', end);
    cv.addEventListener('pointercancel', end);
    cv.addEventListener('dblclick', (ev) => send(CURVE_GESTURE.double, ev));
    const prep = (c, w, h) => {
      const dpr = window.devicePixelRatio || 1;
      const bw = (w * dpr) | 0;
      const bh = (h * dpr) | 0;
      if (c.width !== bw || c.height !== bh) {
        c.width = bw;
        c.height = bh;
      }
      const g = c.getContext('2d');
      if (!g) return null;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, w, h);
      return g;
    };
    const drawLane = (notes) => {
      const [w, h] = [acv.clientWidth, acv.clientHeight];
      const g = w && h ? prep(acv, w, h) : null;
      if (!g) return;
      const css = getComputedStyle(acv);
      g.fillStyle = css.outlineColor;
      g.strokeStyle = css.color;
      notes.forEach((n) => (n.accent > 0 ? g.fillRect(n.x, 0, n.w, h) : g.strokeRect(n.x, 0, n.w, h)));
    };
    const draw = () => {
      const on = host.arpGraphOn();
      if (arpStage.hidden === on) arpStage.hidden = !on;
      if (!on || root.offsetParent === null) return;
      const [w, h] = size();
      if (!w || !h) return;
      const g = prep(cv, w, h);
      if (!g) return;
      const v = host.arpGraphView(w, h);
      if (!v) return;
      drawLane(v.notes);
      const css = getComputedStyle(cv);
      const lineColors = [css.borderTopColor, css.borderRightColor, css.borderBottomColor, css.borderLeftColor];
      v.lines.forEach((l) => {
        g.strokeStyle = lineColors[l.kind] || lineColors[0];
        g.beginPath();
        g.moveTo(l.x0, l.y0);
        g.lineTo(l.x1, l.y1);
        g.stroke();
      });
      v.notes.forEach((n) => {
        g.fillStyle = n.accent > 0 ? css.outlineColor : css.color;
        g.fillRect(n.x, n.y, n.w, n.h);
        g.strokeStyle = css.backgroundColor;
        g.strokeRect(n.x, n.y, n.w, n.h);
      });
    };
    host.on('view', draw);
    host.on('refresh', draw);
    reg(SEQ_ID.ARP_SHAPE, draw);
    if (typeof ResizeObserver === 'function') new ResizeObserver(draw).observe(arpGrid);
  }

  ctx.pushArp = pushArp;
  ctx.syncArpBank = syncArpBank;
  ctx.selectArp = (i) => selectArp(i, true);
  ctx.arpStage = { el: arpStage, grid: arpGrid, lanes: arpLanes };
}

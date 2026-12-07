// ARP module of the ARP / CLIP page: arp panes, 12 arp slots and pattern controls.

import { SEQ_ID, SEQ_SLOTS, SEQ_SHAPE_NAMES, SEQ_RANGE_SHAPE_NAMES, SEQ_RATE_NAMES, SEQ_QUANT_NAMES } from './seq-data.js';
import { SEQ_ARP, seqEl, seqBtn } from './ui-seq.js';

export function mountArpUi(ctx) {
  const {
    engine, kit, root, reg, gp, sq, sqText, sqState, sqSet, active, slotName, slotVal, slotOp,
    save, say, pSel, withArrows, pCheck, pStep, field, pane, op, applySlot, bankAction, fillBankSel,
  } = ctx;

  const arpEl = seqEl('div', 'sq-arp');
  root.appendChild(arpEl);
  const arpPanes = seqEl('div', 'sq-arp-panes');
  arpEl.appendChild(arpPanes);

  const ARP_RATE_IDS = [SEQ_ID.ARP_RATE_HZ_MODE, SEQ_ID.ARP_RATE, SEQ_ID.ARP_RATE_HZ, SEQ_ID.ARP_TRIP, SEQ_ID.ARP_DOT];
  const rateText = (ids) => {
    const [mode, idx, hz, trip, dot] = ids;
    if (gp(mode) >= 0.5) return gp(hz).toFixed(gp(hz) < 10 ? 2 : 1) + ' Hz';
    return SEQ_RATE_NAMES[Math.round(gp(idx))] + (gp(trip) >= 0.5 ? 'T' : '') + (gp(dot) >= 0.5 ? '.' : '');
  };
  const arpSlotLabel = (i) => {
    const p = (id) => slotVal(SEQ_ARP, i, id);
    const rate = p(SEQ_ID.ARP_RATE_HZ_MODE) >= 0.5 ? p(SEQ_ID.ARP_RATE_HZ).toFixed(1) + ' Hz' : SEQ_RATE_NAMES[p(SEQ_ID.ARP_RATE) | 0] + (p(SEQ_ID.ARP_TRIP) >= 0.5 ? 'T' : '') + (p(SEQ_ID.ARP_DOT) >= 0.5 ? '.' : '');
    return { name: slotName(SEQ_ARP, i) || SEQ_SHAPE_NAMES[p(SEQ_ID.ARP_SHAPE) | 0] || 'Up', rate };
  };

  // GLOBAL
  const aGlobal = pane('GLOBAL', 'sq-pane-global');
  const arpBankSel = seqEl('select', 's2-select sq-sel sq-bank-sel');
  arpBankSel.setAttribute('aria-label', 'Arp bank');
  aGlobal.body.appendChild(field('BANK', withArrows(arpBankSel), 'sq-wide'));
  aGlobal.body.appendChild(field('LAUNCH QUANT', pSel(SEQ_ID.ARP_LAUNCH_QUANT, SEQ_QUANT_NAMES, 'Arp launch quantise')));
  const arpEditAll = seqBtn('s2-toggle is-purple sq-edit-all', 'EDIT ALL', 'Apply arp edits to all 12 slots');
  arpEditAll.addEventListener('click', () => {
    sqSet(SEQ_ARP, 2, sqState(SEQ_ARP, 2) ? 0 : 1);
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
    rateVal.textContent = rateText(ARP_RATE_IDS);
  };
  ARP_RATE_IDS.forEach((id) => reg(id, syncRate));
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
      if (on && active(SEQ_ARP) === i) {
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
  op(arpOps, 'RENAME', 'Rename this arp', () => {
    const txt = window.prompt('Arp name', arpSlotLabel(active(SEQ_ARP)).name);
    if (txt == null) return;
    slotOp(SEQ_ARP, 0, txt);
    syncArpBank();
    save();
  });
  op(arpOps, 'COPY', 'Copy this arp', () => {
    slotOp(SEQ_ARP, 1);
    say('Arp copied');
  });
  op(arpOps, 'PASTE', 'Paste the copied arp into this slot', () => {
    if (!slotOp(SEQ_ARP, 2)) return say('Copy an arp first');
    pushArp(active(SEQ_ARP), true);
  });
  op(arpOps, 'ERASE', 'Reset this slot to the init arp', () => {
    slotOp(SEQ_ARP, 3);
    pushArp(active(SEQ_ARP), true);
  });
  const arpHint = seqEl('span', 'sq-hint', 'Hold keys to arpeggiate. LATCH keeps them going; a playing CLIP also feeds the arp.');
  arpOps.appendChild(arpHint);

  function pushArp(i, undo) {
    if (undo) engine.pushUndo();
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
    const on = gp(SEQ_ID.ARP_ON) >= 0.5;
    const a = active(SEQ_ARP);
    arpSlotEls.forEach((el, i) => {
      const lbl = arpSlotLabel(i);
      el.name.textContent = lbl.name;
      el.rate.textContent = lbl.rate;
      el.el.classList.toggle('is-active', i === a);
      el.el.classList.toggle('is-playing', on && i === a);
      el.play.textContent = on && i === a ? '■' : '▶';
    });
  }
  arpBankSel.addEventListener('change', () => {
    bankAction(arpBankSel, SEQ_ARP, 'Arp');
    syncArpBank();
  });
  reg(SEQ_ID.ARP_ON, syncArpBank);

  ctx.pushArp = pushArp;
  ctx.syncArpBank = syncArpBank;
  ctx.selectArp = (i) => selectArp(i, true);
  return { el: arpEl, syncArpBank, selectArp, pushArp };
}

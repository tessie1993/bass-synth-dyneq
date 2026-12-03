// SONG page transport: one 44px row (browser, play, record, position, tempo, loop, metronome, undo, redo,
// automation, re-enable, capture, more).
import { arrBtn, arrPress } from './ui-arr-kit.js';
import { autoBindReenable } from './ui-arr-auto.js';

// cb: { browser, play, record, recordLong, pos, tempo, loop, metro, undo, redo, auto, capture, more }
export function arrTransport(cb) {
  const el = document.createElement('div');
  el.className = 'arr-tp';
  el.setAttribute('role', 'toolbar');
  el.setAttribute('aria-label', 'Transport');
  const b = (label, cls, title, fn) => {
    const x = arrBtn(label, 'arr-tp-btn ' + cls, title, fn);
    el.appendChild(x);
    return x;
  };
  const browser = b('☰', 'arr-tp-browser', 'Browser', () => cb.browser());
  const play = b('▶', 'arr-tp-play', 'Play or stop', () => cb.play());
  const rec = arrBtn('●', 'arr-tp-btn arr-tp-rec', 'Record; hold for recording options');
  arrPress(rec, { tap: () => cb.record(), long: () => cb.recordLong() });
  el.appendChild(rec);
  const pos = b('1.1.1', 'arr-tp-pos', 'Position: tap to go back to the start', () => cb.pos());
  const tempo = b('120', 'arr-tp-bpm', 'Tempo', () => cb.tempo());
  const loop = b('⟲', 'arr-tp-loop', 'Loop on or off', () => cb.loop());
  const metro = b('♩', 'arr-tp-metro', 'Metronome', () => cb.metro());
  const undo = b('↶', 'arr-tp-undo', 'Undo', () => cb.undo());
  const redo = b('↷', 'arr-tp-redo', 'Redo', () => cb.redo());
  const auto = b('A', 'arr-tp-auto', 'Show automation', () => cb.auto());
  // Lit (and shown) by the automation module while any parameter is overridden; its tap re-enables them all.
  const reen = b('RE-ENABLE', 'arr-tp-reenable', 'Back to the automation of the arrangement', null);
  autoBindReenable(reen);
  const cap = b('CAPTURE', 'arr-tp-capture', 'Make a clip of what was just played', () => cb.capture());
  const more = b('⋯', 'arr-tp-more', 'More transport settings', () => cb.more());
  [play, rec, loop, metro, auto].forEach((x) => x.setAttribute('aria-pressed', 'false'));
  const on = (x, v) => {
    x.classList.toggle('is-active', !!v);
    if (x.hasAttribute('aria-pressed')) x.setAttribute('aria-pressed', String(!!v));
  };
  let last = '';
  // s: { playing, rec (0 off, 1 count-in, 2 recording, 3 waiting), count, pos, bpm, loop, metro, undo, redo, undoName, redoName , auto }
  function paint(s) {
    const key = JSON.stringify(s);
    if (key === last) return;
    last = key;
    play.textContent = s.playing ? '■' : '▶';
    on(play, s.playing);
    on(rec, s.rec > 0);
    rec.classList.toggle('is-count', s.rec === 1 || s.rec === 3);
    pos.textContent = s.rec === 1 ? 'COUNT ' + Math.max(1, Math.ceil(s.count || 0)) : s.pos;
    tempo.textContent = String(Math.round(s.bpm * 10) / 10);
    on(loop, s.loop);
    on(metro, s.metro);
    undo.disabled = !s.undo;
    redo.disabled = !s.redo;
    undo.setAttribute('aria-label', s.undo ? 'Undo: ' + (s.undoName || 'edit') : 'Nothing to undo');
    redo.setAttribute('aria-label', s.redo ? 'Redo: ' + (s.redoName || 'edit') : 'Nothing to redo');
    on(auto, s.auto);
  }
  return { el, paint, buttons: { browser, play, rec, pos, tempo, loop, metro, undo, redo, auto, reen, cap, more } };
}

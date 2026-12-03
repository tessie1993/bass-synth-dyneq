// Song control bar: song menu, play, record (hold: recording options), readout (tap: transport sheet), undo, redo, browse.
import { arrBtn, arrPress } from './ui-arr-kit.js';
import { autoBindReenable } from './ui-arr-auto.js';

const TP_ICON = {
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  play: '<path d="M7 5l12 7-12 7z" fill="currentColor" stroke="none"/>',
  stop: '<rect x="6" y="6" width="12" height="12" fill="currentColor" stroke="none"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 010 12h-3"/>',
  redo: '<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 000 12h3"/>',
  browse: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>',
};
const tpSvg = (k) => `<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${TP_ICON[k]}</svg>`;

// cb: { menu, play, record, recordLong, readout, undo, redo, browse }
export function arrTransport(cb) {
  const el = document.createElement('div');
  el.className = 'arr-tp';
  el.setAttribute('role', 'toolbar');
  el.setAttribute('aria-label', 'Transport');
  const b = (icon, cls, title, fn) => {
    const x = arrBtn('', 'arr-tp-btn ' + cls, title, fn);
    x.innerHTML = tpSvg(icon);
    el.appendChild(x);
    return x;
  };
  const menu = b('menu', 'arr-tp-menu', 'Song menu', () => cb.menu());
  const play = b('play', 'arr-tp-play', 'Play', () => cb.play());
  const rec = arrBtn('', 'arr-tp-btn arr-tp-rec', 'Record; hold for capture, count-in, metronome and overdub');
  rec.innerHTML = '<i aria-hidden="true"></i>';
  arrPress(rec, { tap: () => cb.record(), long: () => cb.recordLong() });
  el.appendChild(rec);
  const read = arrBtn('', 'arr-tp-read', 'Transport: tempo, key, metronome, loop', () => cb.readout());
  read.innerHTML = '<b class="arr-tp-pos">1.1.1</b><span class="arr-tp-sub"></span>';
  el.appendChild(read);
  const pos = read.firstChild;
  const sub = read.lastChild;
  // Shown by the automation module only while a parameter is overridden; its tap re-enables them all.
  const reen = arrBtn('RE-ENABLE', 'arr-tp-btn arr-tp-reenable', 'Back to the automation of the arrangement');
  el.appendChild(reen);
  autoBindReenable(reen);
  const undo = b('undo', 'arr-tp-undo', 'Undo', null);
  arrPress(undo, { tap: () => cb.undo(), long: () => cb.redo() });
  const redo = b('redo', 'arr-tp-redo', 'Redo', () => cb.redo());
  const browse = b('browse', 'arr-tp-browse', 'Browse sounds, effects and clips', () => cb.browse());
  browse.insertAdjacentHTML('beforeend', '<span>BROWSE</span>');
  play.setAttribute('aria-pressed', 'false');
  browse.setAttribute('aria-pressed', 'false');
  let last = '';
  // s: { playing, rec (0 off, 1 count-in, 2 recording, 3 waiting), count, pos, bpm, key, undo, redo, undoName, redoName, browsing }
  function paint(s) {
    const key = JSON.stringify(s);
    if (key === last) return;
    last = key;
    play.innerHTML = tpSvg(s.playing ? 'stop' : 'play');
    play.setAttribute('aria-label', s.playing ? 'Stop' : 'Play');
    play.setAttribute('aria-pressed', String(!!s.playing));
    el.dataset.rec = String(s.rec || 0);
    pos.textContent = s.rec === 1 ? 'COUNT ' + Math.max(1, Math.ceil(s.count || 0)) : s.pos;
    sub.textContent = Math.round(s.bpm * 10) / 10 + ' BPM' + (s.key ? ' · ' + s.key : '');
    undo.disabled = !s.undo && !s.redo;
    redo.disabled = !s.redo;
    undo.setAttribute('aria-label', s.undo ? 'Undo: ' + (s.undoName || 'edit') : 'Nothing to undo');
    redo.setAttribute('aria-label', s.redo ? 'Redo: ' + (s.redoName || 'edit') : 'Nothing to redo');
    browse.setAttribute('aria-pressed', String(!!s.browsing));
  }
  return { el, paint, buttons: { menu, play, rec, read, reen, undo, redo, browse } };
}

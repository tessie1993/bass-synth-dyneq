// Factory clip / arp library browser: lists what the engine reports and asks it to load an index.
import { openSheet } from './ui-shell.js';

const LIB_CSS = `
.lib-open{min-height:44px;min-width:44px;padding:0 12px;margin-left:6px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.06);color:inherit;font:inherit;font-size:12px;letter-spacing:.06em;cursor:pointer}
.sq-root[data-mode="clip"] .lib-open-arp,.sq-root[data-mode="arp"] .lib-open-clip{display:none}
.lib-wrap{display:flex;flex-direction:column;gap:8px;min-height:0}
.lib-row{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
.lib-row input,.lib-row select{min-height:44px;flex:1 1 140px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(0,0,0,.3);color:inherit;font:inherit;padding:0 10px}
.lib-tab,.lib-chip,.lib-stop{min-height:44px;padding:0 12px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.05);color:inherit;font:inherit;font-size:13px;cursor:pointer}
.lib-tab.is-active,.lib-chip.is-active{background:rgba(120,190,255,.25);border-color:rgba(120,190,255,.7)}
.lib-chips{display:flex;gap:6px;overflow-x:auto;padding-bottom:2px}
.lib-chip{flex:0 0 auto}
.lib-list{display:flex;flex-direction:column;gap:4px;overflow-y:auto;max-height:52vh}
.lib-item{display:flex;flex-direction:column;align-items:flex-start;gap:2px;min-height:48px;padding:6px 10px;border-radius:8px;border:1px solid rgba(255,255,255,.1);background:rgba(255,255,255,.03);color:inherit;font:inherit;text-align:left;cursor:pointer}
.lib-item.is-loaded{border-color:rgba(120,255,170,.7);background:rgba(120,255,170,.1)}
.lib-name{font-size:14px}
.lib-meta{font-size:11px;opacity:.7}
.lib-status{font-size:12px;opacity:.8;min-height:16px}
`;

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function btn(cls, text, label) {
  const b = el('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  return b;
}

export function mountLibrary(seqUi, engine) {
  if (!seqUi || !seqUi.el || !engine || typeof engine.factoryList !== 'function') return null;
  if (!document.getElementById('lib-style')) {
    const st = el('style');
    st.id = 'lib-style';
    st.textContent = LIB_CSS;
    document.head.appendChild(st);
  }
  const cache = {};
  const list = (kind) => (cache[kind] && cache[kind].length ? cache[kind] : (cache[kind] = engine.factoryList(kind)));
  const state = { kind: 'clip', cat: '', q: '', transpose: 0, loaded: { clip: -1, arp: -1 } };
  let auditionTimer = 0;
  let held = [];

  const releaseChord = () => {
    clearTimeout(auditionTimer);
    held.forEach((n) => engine.noteOff(n));
    held = [];
  };
  const stopAll = () => {
    releaseChord();
    if (engine.getParam(8) >= 0.5) engine.setParam(8, 0, false);
  };

  const nameSlot = (kind, name) => {
    const st = typeof seqUi.getState === 'function' ? seqUi.getState() : null;
    const part = st && st[kind];
    if (part && Array.isArray(part.slots) && part.slots[part.active]) {
      part.slots[part.active].name = name;
      if (typeof seqUi.syncAll === 'function') seqUi.syncAll();
    }
  };

  function audition(item) {
    const kind = state.kind;
    if (!engine.loadFactory(kind, item.index, state.transpose)) return false;
    state.loaded[kind] = item.index;
    nameSlot(kind, item.name);
    if (engine.ensureRunning) engine.ensureRunning().catch(() => {});
    if (kind === 'clip') {
      releaseChord();
      if (engine.getParam(1929) < 0.5) engine.setParam(1929, 1, false);
      if (engine.getParam(8) < 0.5) engine.setParam(8, 1, false);
    } else {
      releaseChord();
      if (engine.getParam(8) < 0.5) {
        held = [48, 51, 55, 58].map((n) => n + state.transpose);
        held.forEach((n) => engine.noteOn(n, 0.85));
        auditionTimer = setTimeout(releaseChord, 4000);
      }
    }
    return true;
  }

  function open(kind) {
    state.kind = kind;
    state.cat = '';
    const wrap = el('div', 'lib-wrap');
    const tabs = el('div', 'lib-row');
    const tabClip = btn('lib-tab', 'CLIPS');
    const tabArp = btn('lib-tab', 'ARPS');
    tabs.append(tabClip, tabArp);
    const tools = el('div', 'lib-row');
    const search = el('input');
    search.type = 'search';
    search.placeholder = 'Search';
    search.setAttribute('aria-label', 'Search the library');
    const trans = el('select');
    trans.setAttribute('aria-label', 'Transpose clips');
    for (let t = -12; t <= 12; t++) {
      const o = el('option', '', (t > 0 ? '+' : '') + t + ' st');
      o.value = String(t);
      trans.appendChild(o);
    }
    trans.value = String(state.transpose);
    const stop = btn('lib-stop', 'STOP', 'Stop audition');
    tools.append(search, trans, stop);
    const chips = el('div', 'lib-chips');
    const status = el('div', 'lib-status');
    status.setAttribute('role', 'status');
    const listEl = el('div', 'lib-list');
    wrap.append(tabs, tools, chips, status, listEl);

    const render = () => {
      tabClip.classList.toggle('is-active', state.kind === 'clip');
      tabArp.classList.toggle('is-active', state.kind === 'arp');
      trans.style.display = state.kind === 'clip' ? '' : 'none';
      const items = list(state.kind);
      const cats = [...new Set(items.map((x) => x.category))];
      chips.innerHTML = '';
      ['', ...cats].forEach((c) => {
        const b = btn('lib-chip' + (c === state.cat ? ' is-active' : ''), c || 'All');
        b.addEventListener('click', () => {
          state.cat = c;
          render();
        });
        chips.appendChild(b);
      });
      const q = state.q.trim().toLowerCase();
      listEl.innerHTML = '';
      const shown = items.filter((x) => (!state.cat || x.category === state.cat)
        && (!q || (x.name + ' ' + x.category + ' ' + (x.key || '') + ' ' + (x.info || '')).toLowerCase().includes(q)));
      shown.forEach((x) => {
        const b = btn('lib-item' + (state.loaded[state.kind] === x.index ? ' is-loaded' : ''));
        b.dataset.index = String(x.index);
        b.append(el('span', 'lib-name', x.name));
        const meta = state.kind === 'clip'
          ? `${x.category} · ${x.key} · ${x.len16 / 16} bar${x.len16 > 16 ? 's' : ''} · ${x.bpm} bpm`
          : `${x.category} · ${x.info}`;
        b.append(el('span', 'lib-meta', meta));
        b.addEventListener('click', () => {
          if (audition(x)) {
            status.textContent = `Loaded ${x.name}` + (state.kind === 'clip' ? ' into the current clip slot' : ' into the arp');
            render();
          }
        });
        listEl.appendChild(b);
      });
      if (!shown.length) status.textContent = items.length ? 'Nothing matches.' : 'The library is not available.';
    };
    tabClip.addEventListener('click', () => {
      state.kind = 'clip';
      state.cat = '';
      render();
    });
    tabArp.addEventListener('click', () => {
      state.kind = 'arp';
      state.cat = '';
      render();
    });
    search.addEventListener('input', () => {
      state.q = search.value;
      render();
    });
    trans.addEventListener('change', () => (state.transpose = Number(trans.value) | 0));
    stop.addEventListener('click', stopAll);
    render();
    openSheet({ title: 'LIBRARY', content: wrap, onClose: releaseChord });
  }

  const head = seqUi.el.querySelector('.sq-head') || seqUi.el;
  const clipBtn = btn('lib-open lib-open-clip', 'CLIP LIB', 'Open the factory clip library');
  const arpBtn = btn('lib-open lib-open-arp', 'ARP LIB', 'Open the factory arp library');
  clipBtn.addEventListener('click', () => open('clip'));
  arpBtn.addEventListener('click', () => open('arp'));
  head.append(clipBtn, arpBtn);
  return { open, el: [clipBtn, arpBtn] };
}

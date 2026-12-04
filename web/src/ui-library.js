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
.lib-bank{font-weight:600;letter-spacing:.04em}
.lib-list{display:flex;flex-direction:column;gap:4px;overflow-y:auto;max-height:52vh}
.lib-item{display:flex;flex-direction:column;align-items:flex-start;gap:2px;min-height:48px;padding:6px 10px;border-radius:8px;border:1px solid rgba(255,255,255,.1);background:rgba(255,255,255,.03);color:inherit;font:inherit;text-align:left;cursor:pointer}
.lib-item.is-loaded{border-color:rgba(120,255,170,.7);background:rgba(120,255,170,.1)}
.lib-name{font-size:14px}
.lib-meta{font-size:11px;opacity:.7}
.lib-status{font-size:12px;opacity:.8;min-height:16px}
`;

function libEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function libBtn(cls, text, label) {
  const b = libEl('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  return b;
}

export function mountLibrary(seqUi, engine) {
  if (!seqUi || !seqUi.el || !engine || typeof engine.factoryList !== 'function') return null;
  if (!document.getElementById('lib-style')) {
    const st = libEl('style');
    st.id = 'lib-style';
    st.textContent = LIB_CSS;
    document.head.appendChild(st);
  }
  const cache = {};
  const list = (kind) => (cache[kind] && cache[kind].length ? cache[kind] : (cache[kind] = engine.factoryList(kind)));
  const state = { kind: 'clip', bank: '', cat: '', q: '', transpose: 0, loaded: { clip: -1, arp: -1 } };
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
    state.bank = '';
    state.cat = '';
    const wrap = libEl('div', 'lib-wrap');
    const tabs = libEl('div', 'lib-row');
    const tabClip = libBtn('lib-tab', 'CLIPS');
    const tabArp = libBtn('lib-tab', 'ARPS');
    tabs.append(tabClip, tabArp);
    const tools = libEl('div', 'lib-row');
    const search = libEl('input');
    search.type = 'search';
    search.placeholder = 'Search';
    search.setAttribute('aria-label', 'Search the library');
    const trans = libEl('select');
    trans.setAttribute('aria-label', 'Transpose clips');
    for (let t = -12; t <= 12; t++) {
      const o = libEl('option', '', (t > 0 ? '+' : '') + t + ' st');
      o.value = String(t);
      trans.appendChild(o);
    }
    trans.value = String(state.transpose);
    const stop = libBtn('lib-stop', 'STOP', 'Stop audition');
    tools.append(search, trans, stop);
    const banks = libEl('div', 'lib-chips');
    banks.setAttribute('aria-label', 'Banks');
    const chips = libEl('div', 'lib-chips');
    chips.setAttribute('aria-label', 'Categories');
    const status = libEl('div', 'lib-status');
    status.setAttribute('role', 'status');
    const listEl = libEl('div', 'lib-list');
    wrap.append(tabs, tools, banks, chips, status, listEl);

    const render = () => {
      tabClip.classList.toggle('is-active', state.kind === 'clip');
      tabArp.classList.toggle('is-active', state.kind === 'arp');
      trans.style.display = state.kind === 'clip' ? '' : 'none';
      const items = list(state.kind);
      const bankNames = [...new Set(items.map((x) => x.bank).filter(Boolean))];
      banks.innerHTML = '';
      banks.style.display = bankNames.length > 1 ? '' : 'none';
      if (bankNames.length > 1) {
        ['', ...bankNames].forEach((n) => {
          const b = libBtn('lib-chip lib-bank' + (n === state.bank ? ' is-active' : ''), n || 'All banks');
          b.addEventListener('click', () => {
            state.bank = n;
            state.cat = '';
            render();
          });
          banks.appendChild(b);
        });
      } else {
        state.bank = '';
      }
      const inBank = (x) => !state.bank || x.bank === state.bank;
      const cats = [...new Set(items.filter(inBank).map((x) => x.category))];
      chips.innerHTML = '';
      ['', ...cats].forEach((c) => {
        const b = libBtn('lib-chip' + (c === state.cat ? ' is-active' : ''), c || 'All');
        b.addEventListener('click', () => {
          state.cat = c;
          render();
        });
        chips.appendChild(b);
      });
      const q = state.q.trim().toLowerCase();
      listEl.innerHTML = '';
      const words = q.split(/\s+/).filter(Boolean);
      const hay = (x) => [x.name, x.category, x.bank, x.tags, x.key, x.info, x.bpm ? x.bpm + ' bpm' : ''].filter(Boolean).join(' ').toLowerCase();
      const shown = words.length
        ? items.filter((x) => { const h = hay(x); return words.every((w) => h.includes(w)); })
        : items.filter((x) => inBank(x) && (!state.cat || x.category === state.cat));
      shown.forEach((x) => {
        const b = libBtn('lib-item' + (state.loaded[state.kind] === x.index ? ' is-loaded' : ''));
        b.dataset.index = String(x.index);
        b.append(libEl('span', 'lib-name', x.name));
        const meta = state.kind === 'clip'
          ? `${x.bank ? x.bank + ' › ' : ''}${x.category} · ${x.key} · ${x.len16 / 16} bar${x.len16 > 16 ? 's' : ''} · ${x.bpm} bpm${x.tags ? ' · ' + x.tags : ''}`
          : `${x.category} · ${x.info}`;
        b.append(libEl('span', 'lib-meta', meta));
        b.addEventListener('click', () => {
          if (audition(x)) {
            render();
            status.textContent = `Loaded ${x.name}` + (state.kind === 'clip' ? ' into the current clip slot' : ' into the arp');
          }
        });
        listEl.appendChild(b);
      });
      if (!shown.length) status.textContent = items.length ? 'Nothing matches.' : 'The library is not available.';
      else if (words.length) status.textContent = `${shown.length} match${shown.length > 1 ? 'es' : ''} across all banks`;
    };
    tabClip.addEventListener('click', () => {
      state.kind = 'clip';
      state.bank = '';
      state.cat = '';
      render();
    });
    tabArp.addEventListener('click', () => {
      state.kind = 'arp';
      state.bank = '';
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
  const clipBtn = libBtn('lib-open lib-open-clip', 'CLIP LIB', 'Open the factory clip library');
  const arpBtn = libBtn('lib-open lib-open-arp', 'ARP LIB', 'Open the factory arp library');
  clipBtn.addEventListener('click', () => open('clip'));
  arpBtn.addEventListener('click', () => open('arp'));
  head.append(clipBtn, arpBtn);
  return { open, el: [clipBtn, arpBtn] };
}

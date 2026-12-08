// Factory clip / arp library browser: lists what the engine reports and asks it to load an index.
import { openSheet } from './ui-shell.js';
import { SEQ_ID } from './seq-data.js';
import { SEQ_ARP, SEQ_CLIP } from './ui-seq.js';

const LIB_CSS = `
.lib-open{min-height:44px;min-width:44px;padding:0 12px;margin-left:6px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.06);color:inherit;font:inherit;font-size:12px;letter-spacing:.06em;cursor:pointer}
.sq-root[data-mode="clip"] .lib-open-arp,.sq-root[data-mode="arp"] .lib-open-clip{display:none}
.lib-wrap{display:flex;flex-direction:column;gap:8px;min-height:0}
.lib-row{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
.lib-row input,.lib-row select{min-height:44px;flex:1 1 140px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(3, 1, 8, .3);color:inherit;font:inherit;padding:0 10px}
.lib-tab,.lib-chip,.lib-stop{min-height:44px;padding:0 12px;border-radius:8px;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.05);color:inherit;font:inherit;font-size:13px;cursor:pointer}
.lib-tab.is-active,.lib-chip.is-active{background:color-mix(in srgb, var(--ng-leaf-hi) 25%, transparent);border-color:color-mix(in srgb, var(--ng-leaf-hi) 70%, transparent)}
.lib-chips{display:flex;gap:6px;overflow-x:auto;padding-bottom:2px}
.lib-chip{flex:0 0 auto}
.lib-bank{font-weight:600;letter-spacing:.04em}
.lib-list{display:flex;flex-direction:column;gap:4px;overflow-y:auto;max-height:52vh}
.lib-item{display:flex;flex-direction:column;align-items:flex-start;gap:2px;min-height:48px;padding:6px 10px;border-radius:8px;border:1px solid rgba(255,255,255,.1);background:rgba(255,255,255,.03);color:inherit;font:inherit;text-align:left;cursor:pointer}
.lib-item.is-loaded{border-color:color-mix(in srgb, var(--ng-leaf-hi) 70%, transparent);background:color-mix(in srgb, var(--ng-leaf-hi) 10%, transparent)}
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
  if (!seqUi || !seqUi.el || !engine) return null;
  if (!document.getElementById('lib-style')) {
    const st = libEl('style');
    st.id = 'lib-style';
    st.textContent = LIB_CSS;
    document.head.appendChild(st);
  }
  const sq = (fn, ...a) => engine.seqCall(fn, ...a);
  const sqText = (fn, ...a) => engine.seqText(sq(fn, ...a));
  const state = { kind: 'clip', bank: '', cat: '', q: '', transpose: 0, loaded: { clip: -1, arp: -1 } };
  let held = [];

  const releaseChord = () => {
    held.forEach((n) => engine.audition(n, 0));
    held = [];
  };
  const stopAll = () => {
    releaseChord();
    if (engine.getParam(SEQ_ID.CLIP_PLAY) >= 0.5) engine.setParam(SEQ_ID.CLIP_PLAY, 0, false);
  };

  const nameSlot = (kind, name) => {
    if (typeof seqUi.renameSlot === 'function') seqUi.renameSlot(kind, name);
  };

  async function audition(item) {
    const kind = state.kind;
    if (!(await engine.loadFactory(kind, item.index, state.transpose))) return false;
    state.loaded[kind] = item.index;
    nameSlot(kind, item.name);
    if (engine.ensureRunning) engine.ensureRunning().catch(() => {});
    releaseChord();
    const playing = engine.getParam(SEQ_ID.CLIP_PLAY) >= 0.5;
    if (kind === 'clip') {
      if (engine.getParam(SEQ_ID.CLIP_ON) < 0.5) engine.setParam(SEQ_ID.CLIP_ON, 1, false);
      if (!playing) engine.setParam(SEQ_ID.CLIP_PLAY, 1, false);
    } else if (!playing) {
      held = Array.from(engine.seqNumsOut(sq('lib_chord', state.transpose)));
      held.forEach((n) => engine.audition(n, sq('seq_result', 0), sq('seq_result', 1)));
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
    sqText('lib_transposes').split('\n').forEach((line) => {
      const [value, label] = line.split('\t');
      const o = libEl('option', '', label);
      o.value = value;
      trans.appendChild(o);
    });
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
      const query = engine.seqTextIn([state.bank, state.cat, state.q].join('\n'));
      const [bankLine, catLine, note, ...rows] = sqText('lib_query', state.kind === 'arp' ? SEQ_ARP : SEQ_CLIP, query).split('\n');
      const chipRow = (el, names, all, cur, pick) => {
        el.innerHTML = '';
        el.style.display = names ? '' : 'none';
        if (!names) return;
        ['', ...names.split('\t')].forEach((n) => {
          const b = libBtn('lib-chip' + (el === banks ? ' lib-bank' : '') + (n === cur ? ' is-active' : ''), n || all);
          b.addEventListener('click', () => {
            pick(n);
            render();
          });
          el.appendChild(b);
        });
      };
      chipRow(banks, bankLine, 'All banks', state.bank, (n) => {
        state.bank = n;
        state.cat = '';
      });
      chipRow(chips, catLine, 'All', state.cat, (n) => (state.cat = n));
      listEl.innerHTML = '';
      rows.forEach((row) => {
        const [index, name, meta] = row.split('\t');
        const x = { index: Number(index), name };
        const b = libBtn('lib-item' + (state.loaded[state.kind] === x.index ? ' is-loaded' : ''));
        b.dataset.index = index;
        b.append(libEl('span', 'lib-name', name));
        b.append(libEl('span', 'lib-meta', meta));
        b.addEventListener('click', async () => {
          if (await audition(x)) {
            render();
            status.textContent = `Loaded ${name}` + (state.kind === 'clip' ? ' into the current clip slot' : ' into the arp');
          }
        });
        listEl.appendChild(b);
      });
      if (note) status.textContent = note;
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

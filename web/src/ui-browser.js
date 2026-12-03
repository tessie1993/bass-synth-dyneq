// Browser: slide-over panel with every loadable thing by category, search, audition, and loading by button, double tap or drag.
import { devApi, DEV_AFX_TITLES } from './daw-dev-api.js';
import { FX_MODULE_PRESETS } from './fx-presets.js';

const BRW_CSS = `
.brw-veil{position:fixed;inset:0;z-index:900;background:rgba(0,0,0,.45);opacity:0;transition:opacity .16s}
.brw-veil.is-open{opacity:1}
.brw-veil.is-dragging{background:transparent;pointer-events:none}
.brw-panel{position:absolute;left:0;top:0;bottom:0;width:86%;max-width:520px;display:flex;flex-direction:column;background:#161c21;border-right:1px solid #34434d;box-shadow:6px 0 24px rgba(0,0,0,.5);transform:translateX(-102%);transition:transform .18s ease-out;color:#dfeef5;font-size:12px}
.brw-veil.is-open .brw-panel{transform:none}
.brw-veil.is-full{background:transparent}
.brw-veil.is-full .brw-panel{width:100%;max-width:none;border-right:0;box-shadow:none;transform:translateY(12px);opacity:0;transition:transform .16s ease-out,opacity .16s}
.brw-veil.is-full.is-open .brw-panel{transform:none;opacity:1}
.brw-veil.is-full.is-dragging .brw-panel{opacity:0;transform:none}
.brw-veil.is-full .brw-cats{flex-basis:108px}
.brw-veil.is-dragging .brw-panel{transform:translateX(-102%)}
.brw-head{display:flex;align-items:center;gap:6px;padding:6px;border-bottom:1px solid #26323b}
.brw-search{flex:1 1 auto;min-width:0;min-height:44px;padding:0 10px;border-radius:6px;border:1px solid #34434d;background:#10161b;color:#eefdff;font:inherit;font-size:14px}
.brw-btn{min-height:44px;min-width:44px;padding:0 10px;box-sizing:border-box;border-radius:6px;border:1px solid #34434d;background:#1c252c;color:#dfeef5;font:inherit;font-size:12px;font-weight:700;letter-spacing:.04em;touch-action:manipulation}
.brw-btn.is-active{background:#1e4257;border-color:var(--s2-cyan,#2ba6e1);color:#fff}
.brw-body{flex:1 1 auto;min-height:0;display:flex}
.brw-cats{flex:0 0 92px;display:flex;flex-direction:column;gap:2px;padding:4px;overflow-y:auto;border-right:1px solid #26323b;background:#12181c}
.brw-cat{min-height:44px;padding:0 6px;border-radius:6px;border:1px solid transparent;background:transparent;color:#b9cbd6;font:inherit;font-size:11px;font-weight:700;letter-spacing:.05em;text-align:left;touch-action:manipulation}
.brw-cat.is-active{background:#1e4257;border-color:var(--s2-cyan,#2ba6e1);color:#fff}
.brw-main{flex:1 1 auto;min-width:0;display:flex;flex-direction:column}
.brw-chips{display:flex;gap:4px;padding:4px;overflow-x:auto;flex:0 0 auto}
.brw-chips:empty{display:none}
.brw-chip{flex:0 0 auto;min-height:40px;padding:0 10px;border-radius:20px;border:1px solid #34434d;background:#1c252c;color:#cfe1ea;font:inherit;font-size:12px;white-space:nowrap;touch-action:manipulation}
.brw-chip.is-active{background:#1e4257;border-color:var(--s2-cyan,#2ba6e1);color:#fff}
.brw-chip.brw-bank{font-weight:700}
.brw-list{flex:1 1 auto;min-height:0;overflow-y:auto;touch-action:pan-y;-webkit-overflow-scrolling:touch}
.brw-row{display:flex;align-items:center;gap:4px;min-height:52px;padding:2px 4px;border-bottom:1px solid #232b33;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none}
.brw-row.is-sel{background:#1a2a35}
.brw-row.is-playing .brw-play{background:#1e4257;border-color:var(--s2-cyan,#2ba6e1);color:#fff}
.brw-row.is-held{background:#24404f}
.brw-text{flex:1 1 auto;min-width:0;padding:4px 2px}
.brw-name{font-weight:700;font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.brw-meta{color:var(--text-muted,#8a9ba8);font-size:11px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.brw-play{flex:0 0 44px;padding:0}
.brw-load{flex:0 0 auto;background:#1e3b28;border-color:#75c240}
.brw-del{flex:0 0 40px;min-width:40px;padding:0}
.brw-more{margin:8px;align-self:center}
.brw-empty{padding:16px 8px;color:var(--text-muted,#8a9ba8);font-size:12px;line-height:1.4}
.brw-foot{flex:0 0 auto;padding:6px 8px;border-top:1px solid #26323b;color:#b9cbd6;font-size:12px;min-height:20px;display:flex;gap:6px;align-items:center}
.brw-foot-text{flex:1 1 auto;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.brw-ghost{position:fixed;z-index:1000;left:0;top:0;pointer-events:none;padding:8px 12px;border-radius:8px;background:#1e4257;border:1px solid var(--s2-cyan,#2ba6e1);color:#fff;font-size:13px;font-weight:700;max-width:60vw;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;box-shadow:0 6px 18px rgba(0,0,0,.5)}
`;

const BRW_CATS = [
  ['sounds', 'SOUNDS'],
  ['drums', 'DRUMS'],
  ['instruments', 'INSTRUMENTS'],
  ['afx', 'AUDIO FX'],
  ['mfx', 'MIDI FX'],
  ['clips', 'CLIPS'],
  ['samples', 'SAMPLES'],
  ['user', 'USER'],
];
const BRW_PAGE = 150;
const BRW_HOLD_MS = 420;
const BRW_AUDIBLE = { sample: 1, hit: 1, kit: 1, clip: 1 };
const _brwMem = { cat: 'sounds', q: '', group: {}, bank: {} };
let _brwOpen = null;

function brwEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function brwBtn(cls, text, label) {
  const b = brwEl('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  return b;
}

const brwKey = (it) => it.type + ':' + (it.ref != null ? it.ref : it.index != null ? it.index : (it.kind != null ? it.kind : it.m != null ? it.m : it.inst) + ':' + it.name);

export function closeBrowser() {
  if (_brwOpen) _brwOpen.close();
}

export const isBrowserOpen = () => !!_brwOpen;

// Opens the browser, or closes it when it is open (a navigation entry).
export function toggleBrowser(ctx, opts = {}) {
  if (_brwOpen) {
    _brwOpen.close();
    return null;
  }
  return openBrowser(ctx, opts);
}

// `category`: one of sounds, drums, instruments, afx, mfx, clips, samples, user. `target`: where LOAD goes
// ({ type, track, pad, beats, swap }); without it the selected track is the target. `fullscreen`: the panel covers
// the screen (down to `bottom` px above the bottom edge, so a navigation bar stays reachable). `onClose` runs on close.
export function openBrowser(ctx, { category, target, fullscreen, bottom, onClose } = {}) {
  closeBrowser();
  if (!document.getElementById('brw-style')) {
    const st = brwEl('style');
    st.id = 'brw-style';
    st.textContent = BRW_CSS;
    document.head.appendChild(st);
  }
  const api = devApi(ctx);
  const S = { cat: BRW_CATS.some((c) => c[0] === category) ? category : _brwMem.cat, items: [], shown: BRW_PAGE, sel: '', playing: '', token: 0, target: target || null };

  const veil = brwEl('div', 'brw-veil' + (fullscreen ? ' is-full' : ''));
  if (fullscreen && bottom > 0) veil.style.bottom = Math.round(bottom) + 'px';
  const panel = brwEl('div', 'brw-panel');
  panel.setAttribute('role', 'dialog');
  panel.setAttribute('aria-label', 'Browser');
  const head = brwEl('div', 'brw-head');
  const search = brwEl('input', 'brw-search');
  search.type = 'search';
  search.placeholder = 'Search';
  search.value = _brwMem.q;
  search.setAttribute('aria-label', 'Search the browser');
  const importBtn = brwBtn('brw-btn brw-import', 'IMPORT', 'Import audio or MIDI files');
  const file = brwEl('input');
  file.type = 'file';
  file.accept = 'audio/*,.wav,.mp3,.mid,.midi';
  file.multiple = true;
  file.hidden = true;
  const closeBtn = brwBtn('brw-btn brw-close', '×', 'Close the browser');
  head.append(search, importBtn, file, closeBtn);
  const body = brwEl('div', 'brw-body');
  const cats = brwEl('div', 'brw-cats');
  cats.setAttribute('role', 'tablist');
  const main = brwEl('div', 'brw-main');
  const bankChips = brwEl('div', 'brw-chips brw-banks');
  const groupChips = brwEl('div', 'brw-chips brw-groups');
  const list = brwEl('div', 'brw-list');
  list.setAttribute('role', 'list');
  const foot = brwEl('div', 'brw-foot');
  const footText = brwEl('span', 'brw-foot-text');
  footText.setAttribute('role', 'status');
  const stopBtn = brwBtn('brw-btn brw-stop', '■', 'Stop the preview');
  foot.append(footText, stopBtn);
  main.append(bankChips, groupChips, list);
  body.append(cats, main);
  panel.append(head, body, foot);
  veil.appendChild(panel);
  document.body.appendChild(veil);

  const say = (m) => (footText.textContent = m || '');
  const catBtns = {};
  BRW_CATS.forEach(([id, label]) => {
    const b = brwBtn('brw-cat', label);
    b.dataset.cat = id;
    b.setAttribute('role', 'tab');
    b.addEventListener('click', () => {
      S.cat = id;
      _brwMem.cat = id;
      loadItems();
    });
    cats.appendChild(b);
    catBtns[id] = b;
  });

  async function targetText() {
    const tg = S.target;
    const i = tg && tg.track != null && tg.track >= 0 ? tg.track : ctx.getSelTrack ? ctx.getSelTrack() : -1;
    const t = i >= 0 ? await api.track(i) : null;
    if (tg && tg.swap) return 'LOAD swaps the device on ' + (t ? t.name || 'the track' : 'the track');
    return t ? 'LOAD goes to ' + (t.name || 'track ' + (i + 1)) + ' · hold a row to drag it' : 'LOAD makes a new track · hold a row to drag it';
  }

  async function itemsOf(cat) {
    if (cat === 'sounds') return api.userSynthPresets().concat(api.synthPresets());
    if (cat === 'drums') {
      const hits = (await api.samples()).filter((s) => !s.loop).map((s) => ({ ...s, type: 'hit', group: (s.tags && (s.tags[1] || s.tags[0])) || 'Hits' }));
      return (await api.kits()).concat(hits);
    }
    if (cat === 'instruments') {
      const dev = ['synth', 'sampler', 'drumkit', 'poly', 'simple'].map((inst) => ({ type: 'inst', inst, name: { drumkit: 'DRUM KIT', poly: 'POLY SYNTH', simple: 'SIMPLE SAMPLER' }[inst] || inst.toUpperCase(), group: 'Devices', meta: 'Empty instrument' }));
      const sounds = api.userSynthPresets().concat(api.synthPresets()).map((p) => ({ ...p, meta: 'SYNTH · ' + p.group, group: 'SYNTH sounds' }));
      const kits = (await api.kits()).map((k) => ({ ...k, group: 'DRUM KIT kits' }));
      return dev.concat(sounds, kits);
    }
    if (cat === 'afx') return api.audioFx(FX_MODULE_PRESETS);
    if (cat === 'mfx') return api.midiFx();
    if (cat === 'clips') return (await api.userClips()).concat(api.factoryClips());
    if (cat === 'samples') return api.samples();
    const user = (await api.samples()).filter((x) => x.user).map((x) => ({ ...x, group: 'Samples' }));
    const clips = (await api.userClips()).map((x) => ({ ...x, bank: '', group: 'Clips' }));
    const kits = (await api.kits()).filter((x) => x.user).map((x) => ({ ...x, group: 'Kits' }));
    const sounds = api.userSynthPresets().map((x) => ({ ...x, group: 'Sounds' }));
    const fx = (await api.audioFx(null)).filter((x) => x.user).map((x) => ({ ...x, group: 'Effect presets' }));
    const mfx = (await api.midiFx()).filter((x) => x.user).map((x) => ({ ...x, group: 'Effect presets' }));
    return user.concat(clips, kits, sounds, fx, mfx);
  }

  async function loadItems() {
    const my = ++S.token;
    Object.keys(catBtns).forEach((k) => {
      catBtns[k].classList.toggle('is-active', k === S.cat);
      catBtns[k].setAttribute('aria-selected', String(k === S.cat));
    });
    list.textContent = '';
    list.appendChild(brwEl('div', 'brw-empty', 'Loading…'));
    let items = [];
    try {
      items = await itemsOf(S.cat);
    } catch (e) {
      items = [];
    }
    if (my !== S.token) return;
    S.items = items;
    S.shown = BRW_PAGE;
    render();
    say(await targetText());
  }

  function chipRow(host, names, cur, cls, pick) {
    host.textContent = '';
    if (names.length < 2) return;
    ['', ...names].forEach((n) => {
      const b = brwBtn('brw-chip ' + cls + (n === cur ? ' is-active' : ''), n || 'All');
      b.addEventListener('click', () => pick(n));
      host.appendChild(b);
    });
  }

  function visible() {
    const words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length) {
      return S.items.filter((x) => {
        const h = [x.name, x.meta, x.group, x.bank, ...(x.tags || [])].filter(Boolean).join(' ').toLowerCase();
        return words.every((w) => h.includes(w));
      });
    }
    const bank = _brwMem.bank[S.cat] || '';
    const group = _brwMem.group[S.cat] || '';
    return S.items.filter((x) => (!bank || x.bank === bank) && (!group || x.group === group));
  }

  function render() {
    const searching = !!search.value.trim();
    const banks = [...new Set(S.items.map((x) => x.bank).filter(Boolean))];
    if (!banks.includes(_brwMem.bank[S.cat])) _brwMem.bank[S.cat] = '';
    const bank = _brwMem.bank[S.cat] || '';
    const groups = [...new Set(S.items.filter((x) => !bank || x.bank === bank).map((x) => x.group).filter(Boolean))];
    if (!groups.includes(_brwMem.group[S.cat])) _brwMem.group[S.cat] = '';
    chipRow(bankChips, searching ? [] : banks, bank, 'brw-bank', (n) => {
      _brwMem.bank[S.cat] = n;
      _brwMem.group[S.cat] = '';
      S.shown = BRW_PAGE;
      render();
    });
    chipRow(groupChips, searching ? [] : groups, _brwMem.group[S.cat] || '', 'brw-group', (n) => {
      _brwMem.group[S.cat] = n;
      S.shown = BRW_PAGE;
      render();
    });
    const rows = visible();
    list.textContent = '';
    if (!rows.length) {
      const why = S.items.length
        ? 'Nothing matches.'
        : S.cat === 'user'
          ? 'Nothing imported yet. IMPORT takes audio files and .mid files; saved device presets and sounds also appear here.'
          : 'Nothing here yet.';
      list.appendChild(brwEl('div', 'brw-empty', why));
      return;
    }
    rows.slice(0, S.shown).forEach((it) => list.appendChild(rowOf(it)));
    if (rows.length > S.shown) {
      const more = brwBtn('brw-btn brw-more', 'SHOW MORE (' + (rows.length - S.shown) + ')');
      more.addEventListener('click', () => {
        S.shown += BRW_PAGE;
        render();
      });
      list.appendChild(more);
    }
    if (searching) say(rows.length + (rows.length === 1 ? ' match' : ' matches'));
  }

  function paintRows() {
    list.querySelectorAll('.brw-row').forEach((r) => {
      r.classList.toggle('is-sel', r.dataset.key === S.sel);
      r.classList.toggle('is-playing', r.dataset.key === S.playing);
      const p = r.querySelector('.brw-play');
      if (p) {
        p.textContent = r.dataset.key === S.playing ? '■' : '▶';
        p.setAttribute('aria-pressed', String(r.dataset.key === S.playing));
      }
    });
  }

  function stop() {
    if (!S.playing) return;
    S.playing = '';
    api.stopAudition();
    paintRows();
  }

  async function audition(it) {
    const key = brwKey(it);
    S.sel = key;
    if (S.playing === key) return stop();
    if (S.playing) api.stopAudition();
    S.playing = '';
    paintRows();
    if (!BRW_AUDIBLE[it.type]) {
      say(it.name + ' · LOAD to hear it on the track');
      return;
    }
    try {
      if (it.type === 'kit') {
        const first = Array.isArray(it.pads) ? it.pads.find((p) => p && p.ref) : it.kit && Object.values(it.kit.pads || {}).map((p) => p && p.layers && p.layers[0]).find((l) => l && l.ref);
        if (!first) return say(it.name);
        await api.auditionSample(first.ref, false);
      } else if (it.type === 'clip') {
        const sel = ctx.getSelTrack ? ctx.getSelTrack() : -1;
        if (!(await api.auditionFactoryClip(it.index, sel))) return say(it.name + ' · ' + it.meta);
      } else await api.auditionSample(it.ref, it.loop);
      if (S.sel !== key) return;
      S.playing = key;
      say(it.name);
      paintRows();
    } catch (e) {
      say('Could not preview ' + it.name + '.');
    }
  }

  let busy = false;
  async function loadItem(it, tg) {
    if (busy) return null;
    busy = true;
    stop();
    say('Loading ' + it.name + '…');
    let r = null;
    try {
      r = await api.load(it, tg || S.target);
    } catch (e) {
      r = { ok: false, msg: 'Could not load ' + it.name + '.' };
    }
    busy = false;
    say(r && r.msg ? r.msg : r && r.ok ? it.name + ' loaded.' : 'Could not load ' + it.name + '.');
    if (r && r.ok && S.target && S.target.swap) {
      if (S.target.swap.group === 'afx' && it.m != null) S.target.swap.m = it.m;
      if (r.track != null) S.target.track = r.track;
    }
    return r;
  }

  // Drag of a row out of the browser: the panel slides away and the item follows the finger to its drop place.
  function startDrag(it, row, e) {
    const ghost = brwEl('div', 'brw-ghost', it.name);
    document.body.appendChild(ghost);
    const place = (x, y) => (ghost.style.transform = `translate(${Math.round(x + 12)}px, ${Math.round(y - 48)}px)`);
    place(e.clientX, e.clientY);
    veil.classList.add('is-dragging');
    if (navigator.vibrate) navigator.vibrate(10);
    stop();
    return {
      move: (ev) => place(ev.clientX, ev.clientY),
      async end(ev, cancelled) {
        ghost.remove();
        const tg = !cancelled && ctx.dropTargetAt ? ctx.dropTargetAt(ev.clientX, ev.clientY) : null;
        if (!tg) {
          veil.classList.remove('is-dragging');
          return;
        }
        const r = await loadItem(it, tg);
        if (r && r.ok) handle.close();
        else {
          veil.classList.remove('is-dragging');
          if (r && r.msg && ctx.toast) ctx.toast(r.msg);
        }
      },
    };
  }

  function rowOf(it) {
    const key = brwKey(it);
    const row = brwEl('div', 'brw-row' + (key === S.sel ? ' is-sel' : '') + (key === S.playing ? ' is-playing' : ''));
    row.dataset.key = key;
    row.dataset.type = it.type;
    row.setAttribute('role', 'listitem');
    if (BRW_AUDIBLE[it.type]) {
      const play = brwBtn('brw-btn brw-play', key === S.playing ? '■' : '▶', 'Preview ' + it.name);
      play.addEventListener('click', (e) => {
        e.stopPropagation();
        audition(it);
      });
      row.appendChild(play);
    }
    const text = brwEl('div', 'brw-text');
    text.append(brwEl('div', 'brw-name', it.name), brwEl('div', 'brw-meta', it.meta || ''));
    row.appendChild(text);
    if (it.user && (it.ref || it.saved)) {
      const del = brwBtn('brw-btn brw-del', '✕', 'Delete ' + it.name);
      del.addEventListener('click', async (e) => {
        e.stopPropagation();
        if (!window.confirm('Delete "' + it.name + '"?')) return;
        if (it.saved) await api.removePreset(it.type === 'mfx' ? 'mfx' : 'afx', it.saved);
        else if (String(it.ref).startsWith('user:')) await api.removeUser(it.ref);
        loadItems();
      });
      row.appendChild(del);
    }
    const load = brwBtn('brw-btn brw-load', 'LOAD', 'Load ' + it.name);
    load.addEventListener('click', (e) => {
      e.stopPropagation();
      loadItem(it);
    });
    row.appendChild(load);

    let st = null;
    let lastTap = 0;
    const clear = () => {
      if (st) clearTimeout(st.timer);
      row.classList.remove('is-held');
    };
    text.addEventListener('pointerdown', (e) => {
      if (e.button) return;
      clear();
      st = { id: e.pointerId, x: e.clientX, y: e.clientY, drag: null, moved: false, timer: 0 };
      row.classList.add('is-held');
      st.timer = setTimeout(() => {
        if (!st || st.moved) return;
        try {
          text.setPointerCapture(st.id);
        } catch (_) {}
        st.drag = startDrag(it, row, e);
      }, BRW_HOLD_MS);
    });
    text.addEventListener('pointermove', (e) => {
      if (!st || e.pointerId !== st.id) return;
      if (st.drag) return st.drag.move(e);
      if (Math.hypot(e.clientX - st.x, e.clientY - st.y) > 10) {
        st.moved = true;
        clear();
      }
    });
    const end = (e) => {
      if (!st || e.pointerId !== st.id) return;
      const s = st;
      st = null;
      clear();
      if (s.drag) return s.drag.end(e, e.type === 'pointercancel');
      if (s.moved || e.type === 'pointercancel') return;
      const now = performance.now();
      if (now - lastTap < 360) {
        lastTap = 0;
        loadItem(it);
      } else {
        lastTap = now;
        audition(it);
      }
    };
    text.addEventListener('pointerup', end);
    text.addEventListener('pointercancel', end);
    text.addEventListener('touchmove', (e) => {
      if (st && st.drag && e.cancelable) e.preventDefault();
    }, { passive: false });
    row.addEventListener('contextmenu', (e) => e.preventDefault());
    return row;
  }

  search.addEventListener('input', () => {
    _brwMem.q = search.value;
    S.shown = BRW_PAGE;
    render();
  });
  stopBtn.addEventListener('click', stop);
  importBtn.addEventListener('click', () => file.click());
  file.addEventListener('change', async () => {
    const files = [...file.files];
    file.value = '';
    for (const f of files) {
      say('Importing ' + f.name + '…');
      try {
        await api.importFile(f);
        say(f.name + ' imported.');
      } catch (e) {
        say('Could not import ' + f.name + '.');
      }
    }
    S.cat = 'user';
    _brwMem.cat = 'user';
    loadItems();
  });

  let closed = false;
  const onKey = (e) => {
    if (e.key === 'Escape') handle.close();
  };
  const handle = {
    close() {
      if (closed) return;
      closed = true;
      S.token++;
      if (S.playing) api.stopAudition();
      document.removeEventListener('keydown', onKey, true);
      veil.remove();
      if (_brwOpen === handle) _brwOpen = null;
      if (typeof onClose === 'function') onClose();
    },
    setTarget(tg) {
      S.target = tg || null;
      targetText().then(say);
    },
    el: veil,
  };
  veil.addEventListener('pointerdown', (e) => {
    if (e.target === veil && !fullscreen) handle.close();
  });
  closeBtn.addEventListener('click', () => handle.close());
  document.addEventListener('keydown', onKey, true);
  _brwOpen = handle;
  requestAnimationFrame(() => veil.classList.add('is-open'));
  loadItems();
  return handle;
}

export const BRW_AFX_TITLES = DEV_AFX_TITLES;

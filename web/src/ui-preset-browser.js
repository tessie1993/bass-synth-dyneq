// Preset browser: search field and menu on top, the folder tree with category / tag chips and the rating filter on
// the left, the sortable list in the middle and the info panel on the right. The Rust side
// (crates/formats/src/preset_browser.rs) holds the index and every rule; this file builds the DOM from its view,
// forwards clicks, keys and typed text, loads the preset it names and stores the texts it hands back.

import { openSheet } from './ui-shell.js';
import { PB_ACTION, PB_EDIT, PB_FLAG, PB_KIND, rustPb, rustPbJson, rustPbString, rustPbText } from './web-audio.js';

const PB_STATE_KEY = 'bass-synth-preset-browser-v1';
let pbStateRead = false;
let pbPreviewTimer = 0;

function pbEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function pbBtn(cls, text, label) {
  const b = pbEl('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  return b;
}

function pbStoreState() {
  try {
    globalThis.localStorage.setItem(PB_STATE_KEY, rustPbString('state_text'));
  } catch (_) { /* the browser keeps its state until the page reloads */ }
}

// Brings the Rust browser in line with the stored user presets and the loaded sound.
export function syncPresetBrowser(host) {
  if (!pbStateRead) {
    pbStateRead = true;
    let text = null;
    try { text = globalThis.localStorage.getItem(PB_STATE_KEY); } catch (_) { text = null; }
    rustPbText('set_state', text || '{}');
  }
  rustPbText('set_user', host.userPresetText());
  const ref = host.presetRef();
  rustPbText('set_current', ref.name, ref.kind, ref.index);
}

// Name of the loaded preset ('' for none).
export function presetBrowserName() {
  return rustPbString('current_name');
}

async function pbLoad(host) {
  const t = rustPbJson('target');
  if (t.kind === PB_KIND.INIT) await host.loadInitPatch();
  else if (t.kind === PB_KIND.FACTORY) await host.loadPreset(t.index);
  else if (t.kind === PB_KIND.USER && !(await host.loadUserPreset(t.name))) throw new Error(`Preset "${t.name}" is gone`);
}

function pbStopPreview(host) {
  clearTimeout(pbPreviewTimer);
  rustPb('preview_ended');
  host.allNotesOff();
}

// Runs a PB_ACTION code; resolves once the preset it names is loaded. `ui` hooks: focusSearch(), confirmDelete(names),
// render(), onError(err).
async function pbRun(host, action, ui) {
  if (action === PB_ACTION.LOAD) return pbLoad(host);
  if (action === PB_ACTION.STOP) return pbStopPreview(host);
  if (action === PB_ACTION.SEARCH) return ui.focusSearch();
  if (action === PB_ACTION.DELETE) {
    const names = rustPbJson('deletable');
    if (!ui.confirmDelete(names)) return null;
    for (const name of names) await host.deleteUserPreset(name);
    return null;
  }
  if (action !== PB_ACTION.PREVIEW) return null;
  clearTimeout(pbPreviewTimer);
  host.allNotesOff();
  await host.ensureRunning();
  await pbLoad(host);
  const clip = rustPbJson('preview_clip');
  clip.notes.forEach((n) => host.audition(n, clip.velocity, clip.seconds));
  pbPreviewTimer = setTimeout(() => {
    rustPb('preview_ended');
    ui.render();
  }, clip.ms);
  return null;
}

// Keeps what an edit changed (PB_EDIT code): the user list, a rename or the browser state.
async function pbKeep(host, code) {
  if (code === PB_EDIT.STATE) pbStoreState();
  if (code !== PB_EDIT.LIST && code !== PB_EDIT.RENAMED) return;
  const renamed = code === PB_EDIT.RENAMED ? rustPbJson('renamed') : [];
  await host.storeUserPresetText(rustPbString('user_text'));
  if (renamed.length === 2) host.renamedUserPreset(renamed[0], renamed[1]);
}

// The header's previous (-1) / next (1) preset of the browser's list.
export async function stepPreset(host, dir, onError) {
  syncPresetBrowser(host);
  if (rustPb('step', dir) !== PB_ACTION.LOAD) return;
  await pbLoad(host).catch(onError);
}

function pbFlags(e) {
  return (e.shiftKey ? PB_FLAG.SHIFT : 0) | (e.ctrlKey || e.metaKey ? PB_FLAG.TOGGLE : 0);
}

// opts: { host, onError(err), onSave(), onImportFiles(), onImportFolder() }
export function openPresetBrowser({ host, onError, onSave, onImportFiles, onImportFolder }) {
  syncPresetBrowser(host);
  const root = pbEl('div', 'pb');
  const top = pbEl('div', 'pb-top');
  const search = pbEl('input', 'pb-search');
  search.type = 'search';
  search.placeholder = 'Search presets';
  search.setAttribute('aria-label', 'Search presets');
  const gear = pbBtn('pb-gear', '⚙', 'Preset browser menu');
  gear.setAttribute('aria-haspopup', 'menu');
  const menu = pbEl('div', 'pb-menu');
  menu.setAttribute('role', 'menu');
  menu.hidden = true;
  top.append(search, gear, menu);

  const left = pbEl('div', 'pb-left');
  const tree = pbEl('div', 'pb-tree');
  tree.setAttribute('role', 'tree');
  tree.setAttribute('aria-label', 'Preset folders');
  const tabs = pbEl('div', 'pb-tabs');
  tabs.setAttribute('role', 'tablist');
  const chips = pbEl('div', 'pb-chips');
  const rating = pbEl('select', 'pb-rating');
  rating.setAttribute('aria-label', 'Rating filter');
  left.append(tree, tabs, chips, rating);

  const mid = pbEl('div', 'pb-mid');
  const head = pbEl('div', 'pb-head');
  head.setAttribute('role', 'row');
  const list = pbEl('div', 'pb-list');
  list.setAttribute('role', 'grid');
  list.setAttribute('aria-label', 'Presets');
  list.tabIndex = 0;
  const status = pbEl('div', 'pb-status');
  mid.append(head, list, status);

  const info = pbEl('div', 'pb-info');
  root.append(top, left, mid, info);

  const ui = {
    render,
    focusSearch: () => search.focus(),
    confirmDelete: (names) => names.length > 0 && window.confirm(`Delete ${names.map((n) => `"${n}"`).join(', ')}?`),
  };
  const fail = (err) => {
    if (typeof onError === 'function') onError(err);
  };
  const act = (action) => pbRun(host, action, ui).catch(fail).finally(render);
  const keep = (code) => pbKeep(host, code).catch(fail).finally(render);

  function renderTree(v) {
    tree.replaceChildren();
    v.tree.forEach((f, i) => {
      const row = pbEl('div', `pb-node pb-depth-${f.depth}${f.on ? ' is-on' : ''}`);
      row.setAttribute('role', 'treeitem');
      if (f.open !== null) row.setAttribute('aria-expanded', String(f.open));
      const fold = pbBtn('pb-fold', f.open === null ? '' : f.open ? '▾' : '▸', f.open ? 'Fold' : 'Unfold');
      fold.disabled = f.open === null;
      fold.addEventListener('click', () => keep(rustPb('fold', i)));
      const name = pbBtn('pb-node-name', f.label);
      name.addEventListener('click', () => {
        rustPb('folder', i);
        render();
      });
      row.append(fold, name, pbEl('span', 'pb-count', String(f.count)));
      tree.appendChild(row);
    });
  }

  function renderFilters(v) {
    tabs.replaceChildren();
    v.tabs.forEach((t, i) => {
      const b = pbBtn(`pb-tab${v.tab === i ? ' is-on' : ''}`, t);
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', String(v.tab === i));
      b.addEventListener('click', () => {
        rustPb('tab', i);
        render();
      });
      tabs.appendChild(b);
    });
    chips.replaceChildren();
    v.chips.forEach((c, i) => {
      const b = pbBtn(`pb-chip${c.on ? ' is-on' : ''}`, `${c.label} ${c.count}`);
      b.setAttribute('aria-pressed', String(c.on));
      b.addEventListener('click', () => {
        rustPb('chip', i);
        render();
      });
      chips.appendChild(b);
    });
    if (v.chipsOn) {
      const clear = pbBtn('pb-chip pb-chip-clear', 'Clear', 'Clear the chosen categories and tags');
      clear.addEventListener('click', () => {
        rustPb('chips_clear');
        render();
      });
      chips.appendChild(clear);
    }
    rating.replaceChildren(...v.ratingMenu.map((label, i) => new Option(label, String(i))));
    rating.value = String(v.rating);
  }

  function stars(v, r, rowIndex) {
    const box = pbEl('span', 'pb-stars');
    for (let s = 1; s <= v.stars; s++) {
      const b = pbBtn(`pb-star${s <= r.rating ? ' is-on' : ''}`, s <= r.rating ? '★' : '☆', `Rate ${s} of ${v.stars}`);
      b.addEventListener('click', (e) => {
        e.stopPropagation();
        keep(rustPb('rate', rowIndex, s));
      });
      box.appendChild(b);
    }
    return box;
  }

  function renderList(v) {
    head.replaceChildren(pbEl('span', 'pb-cell pb-play-cell'));
    v.columns.forEach((c, i) => {
      const b = pbBtn(`pb-cell pb-col pb-col-${i}`, c.label + (c.sort > 0 ? ' ▴' : c.sort < 0 ? ' ▾' : ''));
      b.setAttribute('aria-sort', c.sort > 0 ? 'ascending' : c.sort < 0 ? 'descending' : 'none');
      b.addEventListener('click', () => keep(rustPb('sort', i)));
      head.appendChild(b);
    });
    const frag = document.createDocumentFragment();
    let cursorRow = null;
    v.rows.forEach((r, i) => {
      const cls = ['pb-row', r.sel && 'is-sel', r.cur && 'is-cur', r.play && 'is-play', r.cursor && 'is-cursor'];
      const row = pbEl('div', cls.filter(Boolean).join(' '));
      row.setAttribute('role', 'row');
      row.setAttribute('aria-selected', String(r.sel));
      const play = pbBtn('pb-cell pb-play', r.play ? '■' : '▶', r.play ? `Stop ${r.name}` : `Preview ${r.name}`);
      play.addEventListener('click', (e) => {
        e.stopPropagation();
        act(rustPb('preview', i));
      });
      row.append(
        play,
        pbEl('span', 'pb-cell pb-col-0', r.name),
        pbEl('span', 'pb-cell pb-col-1', r.location),
        pbEl('span', 'pb-cell pb-col-2', r.category),
        pbEl('span', 'pb-cell pb-col-3', r.date),
        stars(v, r, i)
      );
      row.lastChild.classList.add('pb-cell', 'pb-col-4');
      row.addEventListener('click', (e) => act(rustPb('click', i, pbFlags(e))));
      frag.appendChild(row);
      if (r.cursor) cursorRow = row;
    });
    list.replaceChildren(frag);
    if (cursorRow && cursorRow.scrollIntoView) cursorRow.scrollIntoView({ block: 'nearest' });
    status.textContent = v.status;
  }

  function field(label, control) {
    const wrap = pbEl('label', 'pb-field');
    wrap.append(pbEl('span', 'pb-field-label', label), control);
    return wrap;
  }

  function textField(v, key, multi) {
    const fieldIndex = v.fields.indexOf(key);
    const input = pbEl(multi ? 'textarea' : 'input', 'pb-input');
    input.value = v.info[key];
    input.readOnly = !v.info.editable;
    input.addEventListener('change', () => keep(rustPbText('edit', input.value, fieldIndex)));
    return input;
  }

  function renderInfo(v) {
    info.replaceChildren();
    const p = v.info;
    if (!p) {
      info.appendChild(pbEl('div', 'pb-empty', 'Choose a preset to see its details.'));
      return;
    }
    const cat = pbEl('select', 'pb-input');
    cat.disabled = !p.editable;
    cat.append(new Option('(none)', ''), ...v.categories.map((c) => new Option(c, c)), new Option('Custom…', '\u0000'));
    cat.value = p.category;
    const catIndex = v.fields.indexOf('category');
    cat.addEventListener('change', () => {
      let value = cat.value;
      if (value === '\u0000') value = window.prompt('New category', '');
      if (value === null) render();
      else keep(rustPbText('edit', value, catIndex));
    });
    const tags = pbEl('div', 'pb-tags');
    p.tags.forEach((t, i) => {
      const chip = pbEl('span', 'pb-tag', t);
      if (p.editable) {
        const x = pbBtn('pb-tag-x', '×', `Remove tag ${t}`);
        x.addEventListener('click', () => keep(rustPb('tag_remove', i)));
        chip.appendChild(x);
      }
      tags.appendChild(chip);
    });
    if (p.editable) {
      const add = pbEl('input', 'pb-input pb-tag-add');
      add.placeholder = 'Add tag';
      add.setAttribute('aria-label', 'Add tag');
      const known = pbEl('datalist');
      known.id = 'pb-known-tags';
      known.append(...v.allTags.map((t) => new Option(t)));
      add.setAttribute('list', known.id);
      add.addEventListener('change', () => keep(rustPbText('tag_add', add.value)));
      tags.append(add, known);
    }
    const meta = pbEl('div', 'pb-meta', [p.location, p.date].filter(Boolean).join(' · '));
    info.append(
      field('Preset name', textField(v, 'name', false)),
      field('Author', textField(v, 'author', false)),
      field('Category', cat),
      field('Description', textField(v, 'description', true)),
      field('Notes', textField(v, 'notes', true)),
      field('Tags', tags),
      meta
    );
  }

  function renderMenu(v) {
    const items = [
      ['Load random preset', () => act(rustPb('random', Date.now()))],
      [`Delete selected (${v.deletable})`, () => act(PB_ACTION.DELETE), v.deletable === 0],
      ['Save current sound…', onSave],
      ['Import preset file…', onImportFiles],
      ['Import preset folder…', onImportFolder],
      [`${v.auto ? '✓ ' : ''}Auto-play previews`, () => keep(rustPb('auto', v.auto ? 0 : 1))],
      ...v.clips.map((c, i) => [`${v.clip === i ? '✓ ' : ''}Preview clip: ${c}`, () => keep(rustPb('clip', i))]),
    ];
    menu.replaceChildren(
      ...items
        .filter((it) => typeof it[1] === 'function')
        .map(([label, run, off]) => {
          const b = pbBtn('pb-menu-item', label);
          b.setAttribute('role', 'menuitem');
          b.disabled = !!off;
          b.addEventListener('click', () => {
            menu.hidden = true;
            run();
          });
          return b;
        })
    );
  }

  function render() {
    const v = rustPbJson('view', new Date().getTimezoneOffset());
    if (search.value !== v.search && document.activeElement !== search) search.value = v.search;
    renderTree(v);
    renderFilters(v);
    renderList(v);
    renderInfo(v);
    renderMenu(v);
  }

  search.addEventListener('input', () => {
    rustPbText('search', search.value);
    render();
  });
  search.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'Enter') return;
    e.preventDefault();
    list.focus();
  });
  rating.addEventListener('change', () => {
    rustPb('rating_filter', Number(rating.value));
    render();
  });
  gear.addEventListener('click', () => {
    menu.hidden = !menu.hidden;
  });
  root.addEventListener('keydown', (e) => {
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName);
    const find = (e.ctrlKey || e.metaKey) && (e.key === 'f' || e.key === 'F');
    if (typing && !find) return;
    if (e.target.tagName === 'BUTTON' && (e.key === 'Enter' || e.key === ' ')) return;
    const action = rustPbText('key', e.key, pbFlags(e));
    if (action === PB_ACTION.NONE) return;
    e.preventDefault();
    act(action);
  });

  const offPreset = host.on('preset', () => {
    syncPresetBrowser(host);
    render();
  });
  const sheet = openSheet({
    title: 'PRESETS',
    content: root,
    onClose: () => {
      offPreset();
      if (rustPbJson('view', 0).rows.some((r) => r.play)) pbStopPreview(host);
    },
  });
  const panel = root.closest('.sheet-panel');
  if (panel) panel.classList.add('pb-panel');
  render();
  list.focus();
  return sheet;
}

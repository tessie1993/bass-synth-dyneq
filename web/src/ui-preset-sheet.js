// Factory preset picker: a < name > bar and a bottom sheet with category chips and search.
// The list and the apply both come from the Rust engine (listFactoryPresets / applyFactoryPreset).

import { openSheet } from './ui-shell.js';

function psEl(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function psBtn(cls, text, label) {
  const b = psEl('button', cls, text);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  return b;
}

export function openPresetSheet({ title, items, current, onPick }) {
  const wrap = psEl('div', 'ps-sheet');
  const search = psEl('input', 'ps-search');
  search.type = 'search';
  search.placeholder = 'Search';
  search.setAttribute('aria-label', 'Search presets');
  const chips = psEl('div', 'ps-chips');
  const list = psEl('div', 'ps-list');
  wrap.append(search, chips, list);
  const cats = [];
  items.forEach((it) => {
    if (!cats.includes(it.category)) cats.push(it.category);
  });
  let cat = '';
  const chipEls = [];
  ['All'].concat(cats).forEach((c, i) => {
    const b = psBtn('ps-chip' + (i === 0 ? ' is-active' : ''), c);
    b.addEventListener('click', () => {
      cat = i === 0 ? '' : c;
      chipEls.forEach((x) => x.classList.toggle('is-active', x === b));
      fill();
    });
    chipEls.push(b);
    chips.appendChild(b);
  });
  let sheet = null;
  function fill() {
    list.innerHTML = '';
    const q = search.value.trim().toLowerCase();
    let lastCat = null;
    items.forEach((it) => {
      if (cat && it.category !== cat) return;
      if (q && !(it.name.toLowerCase().includes(q) || it.category.toLowerCase().includes(q))) return;
      if (!cat && it.category !== lastCat) {
        list.appendChild(psEl('div', 'ps-head', it.category));
        lastCat = it.category;
      }
      const b = psBtn('ps-item' + (it.index === current ? ' is-current' : ''), it.name);
      b.dataset.index = String(it.index);
      b.addEventListener('click', () => {
        onPick(it.index);
        if (sheet) sheet.close();
      });
      list.appendChild(b);
    });
    if (!list.children.length) list.appendChild(psEl('div', 'ps-empty', 'No match'));
  }
  search.addEventListener('input', fill);
  fill();
  sheet = openSheet({ title, content: wrap });
  const cur = list.querySelector('.is-current');
  if (cur && cur.scrollIntoView) cur.scrollIntoView({ block: 'center' });
  return sheet;
}

// Bar with < name > for one factory library. `apply(index)` sends the choice to the Rust engine.
export function mountPresetBar(parent, { label, title, list, apply }) {
  const bar = psEl('div', 'ps-bar');
  const prev = psBtn('ps-step', '<', `Previous ${label}`);
  const name = psBtn('ps-name', label, `Choose ${label}`);
  name.setAttribute('aria-haspopup', 'dialog');
  const next = psBtn('ps-step', '>', `Next ${label}`);
  bar.append(prev, name, next);
  parent.appendChild(bar);
  let current = -1;
  let items = null;
  const get = () => {
    if (!items || !items.length) items = list() || [];
    return items;
  };
  const pick = (i) => {
    const all = get();
    if (!all.length) return;
    current = ((i % all.length) + all.length) % all.length;
    name.textContent = all[current].name;
    name.title = `${all[current].category}: ${all[current].name}`;
    apply(current, all[current]);
  };
  prev.addEventListener('click', () => pick(current < 0 ? get().length - 1 : current - 1));
  next.addEventListener('click', () => pick(current + 1));
  name.addEventListener('click', () => {
    const all = get();
    if (all.length) openPresetSheet({ title: title || label, items: all, current, onPick: pick });
  });
  return {
    el: bar,
    clear() {
      current = -1;
      name.textContent = label;
      name.title = '';
    },
  };
}

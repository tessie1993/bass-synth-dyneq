// Sampler panel for a sampler track: 16 pads or one keyed sample.
import { openSheet } from './ui-shell.js';
import { openDawLibrarySheet } from './daw-library.js';
import { contentNoteName } from './content-packs.js';

export const SMP_PAD_DEFAULT = { ref: null, name: '', gain: 1, pan: 0, pitch: 0, start: 0, end: 1, reverse: false, choke: 0 };
export const SMP_KEYED_DEFAULT = { ref: null, name: '', root: 60, loop: false, loopStart: 0, loopEnd: 1, attack: 0.002, decay: 0.2, sustain: 1, release: 0.1, cutoff: 20000, reso: 0, gain: 1, pan: 0, reverse: false };

const _SMP_PAD_FIELDS = [
  ['gain', 'GAIN', 0, 2, 0.01],
  ['pan', 'PAN', -1, 1, 0.01],
  ['pitch', 'PITCH', -24, 24, 1],
  ['start', 'START', 0, 1, 0.005],
  ['end', 'END', 0, 1, 0.005],
];
const _SMP_KEYED_FIELDS = [
  ['root', 'ROOT', 24, 96, 1],
  ['loopStart', 'LOOP START', 0, 1, 0.005],
  ['loopEnd', 'LOOP END', 0, 1, 0.005],
  ['attack', 'ATTACK', 0, 2, 0.001],
  ['decay', 'DECAY', 0, 4, 0.01],
  ['sustain', 'SUSTAIN', 0, 1, 0.01],
  ['release', 'RELEASE', 0, 4, 0.01],
  ['cutoff', 'CUTOFF', 40, 20000, 1],
  ['reso', 'RESO', 0, 1, 0.01],
  ['gain', 'GAIN', 0, 2, 0.01],
  ['pan', 'PAN', -1, 1, 0.01],
];

function _smpFmt(key, v) {
  if (key === 'root') return contentNoteName(v);
  if (key === 'cutoff') return v >= 1000 ? (v / 1000).toFixed(1) + 'k' : Math.round(v) + '';
  if (key === 'pitch') return (v > 0 ? '+' : '') + v + ' st';
  if (key === 'attack' || key === 'decay' || key === 'release') return v < 1 ? Math.round(v * 1000) + ' ms' : v.toFixed(2) + ' s';
  return (+v).toFixed(2);
}

function _smpSlider(key, label, min, max, step, value, onInput) {
  const row = document.createElement('label');
  row.className = 'smp-field';
  const name = document.createElement('span');
  name.className = 'smp-field-name';
  name.textContent = label;
  const input = document.createElement('input');
  input.type = 'range';
  input.min = String(min);
  input.max = String(max);
  input.step = String(step);
  input.value = String(value);
  input.dataset.field = key;
  const val = document.createElement('span');
  val.className = 'smp-field-val';
  val.textContent = _smpFmt(key, value);
  input.addEventListener('input', () => {
    const v = Number(input.value);
    val.textContent = _smpFmt(key, v);
    onInput(v);
  });
  row.append(name, input, val);
  return row;
}

// ctx: { engine, lib, track, setMode, setPad, setKeyed, loadKit, saveKit }
export function openSamplerSheet(ctx, initialPad = 0) {
  const { engine, lib, track } = ctx;
  const sm = track.sampler;
  let sel = initialPad;
  const root = document.createElement('div');
  root.className = 'smp-root';
  const bar = document.createElement('div');
  bar.className = 'smp-bar';
  const mk = (label, cls, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'smp-btn ' + cls;
    b.textContent = label;
    b.addEventListener('click', fn);
    bar.appendChild(b);
    return b;
  };
  const padsBtn = mk('PADS', 'smp-mode-pads', () => setMode('pads'));
  const keyedBtn = mk('KEYED', 'smp-mode-keyed', () => setMode('keyed'));
  mk('LOAD KIT', 'smp-load-kit', () => {
    handle.close();
    openDawLibrarySheet(lib, {
      tab: 'kit',
      only: ['kit'],
      pickLabel: 'LOAD',
      pick: async (kit) => {
        await ctx.loadKit(track, kit);
        openSamplerSheet(ctx, 0);
      },
    });
  });
  mk('SAVE KIT', 'smp-save-kit', async () => {
    const name = window.prompt('Kit name', track.name + ' kit');
    if (name) await ctx.saveKit(track, name.trim());
  });
  const body = document.createElement('div');
  body.className = 'smp-body';
  root.append(bar, body);

  function setMode(m) {
    ctx.setMode(track, m);
    render();
  }

  function pickSample(onPick) {
    handle.close();
    openDawLibrarySheet(lib, {
      tab: 'sample',
      only: ['sample'],
      pickLabel: 'ASSIGN',
      pick: async (it) => {
        await onPick(it);
        openSamplerSheet(ctx, sel);
      },
    });
  }

  function renderPads() {
    const grid = document.createElement('div');
    grid.className = 'smp-grid';
    for (let row = 3; row >= 0; row--) {
      for (let col = 0; col < 4; col++) {
        const i = row * 4 + col;
        const p = sm.pads[i];
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'smp-pad' + (i === sel ? ' is-selected' : '') + (p && p.ref ? ' has-sample' : '');
        b.dataset.pad = String(i);
        b.innerHTML = `<span class="smp-pad-num">${i + 1}</span><span class="smp-pad-name"></span>`;
        b.querySelector('.smp-pad-name').textContent = p && p.ref ? p.name : '—';
        let timer = 0;
        let long = false;
        b.addEventListener('pointerdown', (e) => {
          e.preventDefault();
          long = false;
          sel = i;
          grid.querySelectorAll('.smp-pad').forEach((x) => x.classList.toggle('is-selected', x === b));
          engine.sessionCall('session_sampler_note', [track.eid, 36 + i, 0.9]);
          b.classList.add('is-hit');
          setTimeout(() => b.classList.remove('is-hit'), 120);
          if (engine.ensureRunning) Promise.resolve(engine.ensureRunning()).catch(() => {});
          clearTimeout(timer);
          timer = setTimeout(() => {
            long = true;
            pickSample((it) => ctx.setPad(track, i, { ref: it.ref, name: it.name }));
          }, 550);
        });
        const up = () => {
          clearTimeout(timer);
          if (!long) renderEditor();
        };
        b.addEventListener('pointerup', up);
        b.addEventListener('pointercancel', () => clearTimeout(timer));
        b.addEventListener('pointerleave', () => clearTimeout(timer));
        b.addEventListener('contextmenu', (e) => e.preventDefault());
        grid.appendChild(b);
      }
    }
    const editor = document.createElement('div');
    editor.className = 'smp-editor';
    body.append(grid, editor);
    function renderEditor() {
      editor.innerHTML = '';
      const p = { ...SMP_PAD_DEFAULT, ...(sm.pads[sel] || {}) };
      const head = document.createElement('div');
      head.className = 'smp-editor-head';
      const t = document.createElement('span');
      t.className = 'smp-editor-title';
      t.textContent = `PAD ${sel + 1} · ${p.ref ? p.name : 'empty'}`;
      const assign = document.createElement('button');
      assign.type = 'button';
      assign.className = 'smp-btn smp-assign';
      assign.textContent = 'SAMPLE…';
      assign.addEventListener('click', () => pickSample((it) => ctx.setPad(track, sel, { ref: it.ref, name: it.name })));
      const rev = document.createElement('button');
      rev.type = 'button';
      rev.className = 'smp-btn smp-reverse' + (p.reverse ? ' is-active' : '');
      rev.textContent = 'REV';
      rev.addEventListener('click', () => {
        ctx.setPad(track, sel, { reverse: !p.reverse });
        renderEditor();
      });
      const choke = document.createElement('select');
      choke.className = 'smp-choke';
      choke.setAttribute('aria-label', 'Choke group');
      for (let g = 0; g <= 8; g++) {
        const o = document.createElement('option');
        o.value = String(g);
        o.textContent = g ? 'CHOKE ' + g : 'NO CHOKE';
        if (g === p.choke) o.selected = true;
        choke.appendChild(o);
      }
      choke.addEventListener('change', () => ctx.setPad(track, sel, { choke: Number(choke.value) }));
      head.append(t, assign, rev, choke);
      editor.appendChild(head);
      _SMP_PAD_FIELDS.forEach(([k, label, mn, mx, st]) => editor.appendChild(_smpSlider(k, label, mn, mx, st, p[k], (v) => ctx.setPad(track, sel, { [k]: v }))));
    }
    renderEditor();
  }

  function renderKeyed() {
    const k = { ...SMP_KEYED_DEFAULT, ...(sm.keyed || {}) };
    const head = document.createElement('div');
    head.className = 'smp-editor-head';
    const t = document.createElement('span');
    t.className = 'smp-editor-title';
    t.textContent = k.ref ? k.name : 'No sample';
    const assign = document.createElement('button');
    assign.type = 'button';
    assign.className = 'smp-btn smp-assign';
    assign.textContent = 'SAMPLE…';
    assign.addEventListener('click', () =>
      pickSample(async (it) => {
        const info = await lib.find(it.ref);
        const patch = { ref: it.ref, name: it.name };
        if (info && Number.isFinite(info.root) && info.root !== null) patch.root = info.root;
        if (info && info.loop) patch.loop = true;
        ctx.setKeyed(track, patch);
      })
    );
    const loop = document.createElement('button');
    loop.type = 'button';
    loop.className = 'smp-btn smp-loop' + (k.loop ? ' is-active' : '');
    loop.textContent = 'LOOP';
    loop.addEventListener('click', () => {
      ctx.setKeyed(track, { loop: !k.loop });
      render();
    });
    const rev = document.createElement('button');
    rev.type = 'button';
    rev.className = 'smp-btn smp-reverse' + (k.reverse ? ' is-active' : '');
    rev.textContent = 'REV';
    rev.addEventListener('click', () => {
      ctx.setKeyed(track, { reverse: !k.reverse });
      render();
    });
    head.append(t, assign, loop, rev);
    const keys = document.createElement('div');
    keys.className = 'smp-keys';
    for (let n = 0; n < 12; n++) {
      const note = 48 + n;
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'smp-key' + ([1, 3, 6, 8, 10].includes(n) ? ' is-black' : '');
      b.textContent = contentNoteName(note);
      b.addEventListener('pointerdown', (e) => {
        e.preventDefault();
        engine.sessionCall('session_sampler_note', [track.eid, note, 0.9]);
      });
      const off = () => engine.sessionCall('session_sampler_note', [track.eid, note, 0]);
      b.addEventListener('pointerup', off);
      b.addEventListener('pointercancel', off);
      keys.appendChild(b);
    }
    body.append(head, keys);
    _SMP_KEYED_FIELDS.forEach(([f, label, mn, mx, st]) => body.appendChild(_smpSlider(f, label, mn, mx, st, k[f], (v) => ctx.setKeyed(track, { [f]: v }))));
  }

  function render() {
    body.innerHTML = '';
    padsBtn.classList.toggle('is-active', sm.mode !== 'keyed');
    keyedBtn.classList.toggle('is-active', sm.mode === 'keyed');
    if (sm.mode === 'keyed') renderKeyed();
    else renderPads();
  }

  const handle = openSheet({ title: 'SAMPLER · ' + track.name, content: root });
  render();
  return handle;
}

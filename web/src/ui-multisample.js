// Multisample oscillator mode: the instrument menu (imported instruments, Load SFZ, Switch to Single
// Sample), the zone map with the last played zone, the waveform of that zone, and the green progress
// bar while an instrument's samples arrive. The engine (crates/dsp/src/multisample.rs) holds the zones
// and plays them; this module only shows them and forwards choices.

import { openSheet, closeActiveSheet } from './ui-shell.js';
import {
  ASSET_ACCEPT,
  ASSET_TARGET,
  importAndReport,
  instrumentProgress,
  onAssetChange,
  pickFiles,
  removeUserItem,
  userInstrumentPack,
  useInstrument,
} from './asset-import.js';

const _MS_MODE = 4;

// Name of the instrument oscillator `o` holds, or what plays without one.
export async function instrumentLabel(engine, o) {
  const report = await engine.assetReport().catch(() => []);
  const r = report.find((x) => x.slot === `ms${o}`);
  if (!r) return { text: 'BUILT-IN BANKS', state: 'ok' };
  return r.state === 'missing' ? { text: `${r.name} (missing)`, state: 'missing' } : { text: r.name, state: 'ok' };
}

export function openInstrumentMenu(engine, o) {
  const box = document.createElement('div');
  box.className = 'ai-menu';
  const item = (text, title, fn) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 's2-toggle s2-menu-item ai-menu-item';
    b.textContent = text;
    b.title = title;
    b.addEventListener('click', fn);
    box.appendChild(b);
    return b;
  };
  const load = (folder) => () => {
    closeActiveSheet();
    pickFiles({ accept: folder ? '' : ASSET_ACCEPT.instrument, multiple: true, folder }).then((files) => {
      if (files.length) importAndReport(engine, files, { target: ASSET_TARGET.PAGE, osc: o });
    });
  };
  item('LOAD SFZ…', 'Pick the .sfz file together with the audio it names, or a zip of them', load(false));
  item('LOAD SFZ FOLDER…', 'Pick the folder that holds the .sfz file and its samples', load(true));
  item('SWITCH TO SINGLE SAMPLE', 'The zone of the last note played becomes this oscillator\'s sample (Sample mode)', () => {
    closeActiveSheet();
    engine.msToSingleSample(o).then((ok) => {
      if (!ok) openSheet({ title: 'SWITCH TO SINGLE SAMPLE', content: _msNote('Play a note on a loaded zone first.') });
    });
  });
  box.appendChild(_msNote('SoundFont 2 (.sf2) files are not loaded directly: convert them to SFZ with a SoundFont converter first.'));
  const listBox = document.createElement('div');
  box.appendChild(listBox);
  userInstrumentPack().then((pack) => {
    if (!pack.items.length) {
      listBox.appendChild(_msNote('No imported instruments yet: load an SFZ file with its samples, or drop its folder on this oscillator.'));
      return;
    }
    const head = document.createElement('div');
    head.className = 'rpi-head';
    head.textContent = pack.name;
    listBox.appendChild(head);
    for (const e of pack.items) {
      const row = document.createElement('div');
      row.className = 'ai-row';
      const pick = document.createElement('button');
      pick.type = 'button';
      pick.className = 's2-toggle s2-menu-item ai-menu-item';
      pick.textContent = `${e.name} · ${e.zones} zones · ${(Number(e.bytes || 0) / 1048576).toFixed(1)} MB`;
      pick.addEventListener('click', () => {
        closeActiveSheet();
        engine.pushUndo();
        useInstrument(engine, o, e.id);
      });
      const del = document.createElement('button');
      del.type = 'button';
      del.className = 's2-toggle ai-del';
      del.textContent = '×';
      del.setAttribute('aria-label', `Remove ${e.name}`);
      del.addEventListener('click', () => {
        if (!window.confirm(`Remove the instrument "${e.name}" from this device?`)) return;
        removeUserItem('instrument', e.id).then(() => {
          closeActiveSheet();
          openInstrumentMenu(engine, o);
        });
      });
      row.append(pick, del);
      listBox.appendChild(row);
    }
  });
  openSheet({ title: `OSC ${'ABC'[o]} · MULTISAMPLE`, content: box });
}

function _msNote(text) {
  const n = document.createElement('div');
  n.className = 'rpi-stat';
  n.textContent = text;
  return n;
}

// Display state of oscillator `o` in Multisample mode. `redraw` repaints the oscillator display;
// `isShown` says whether the oscillator is in Multisample mode and on screen.
export function createInstrumentView(engine, o, redraw, isShown) {
  const view = { zones: [], last: -1, wave: null, showWave: false, label: null };
  let busy = false;
  const refresh = async () => {
    if (busy || !engine.supportsUserAudio()) return;
    busy = true;
    try {
      const [zones, last, label] = await Promise.all([engine.msZoneView(o), engine.msLastZone(o), instrumentLabel(engine, o)]);
      const changed = last !== view.last || zones.length !== view.zones.length || zones.some((z, i) => z.loaded !== (view.zones[i] && view.zones[i].loaded));
      view.zones = zones;
      view.label = label;
      if (view.showWave && last >= 0 && (changed || !view.wave)) view.wave = await engine.msZoneWave(o, last, 120);
      view.last = last;
      redraw();
    } catch (_) {
      /* the next refresh tries again */
    } finally {
      busy = false;
    }
  };
  onAssetChange((kind) => {
    if (kind === 'instrument-progress' || kind === 'instrument') refresh();
  });
  setInterval(() => {
    if (isShown() && !document.hidden) refresh();
  }, 250);
  view.refresh = refresh;
  view.toggleWave = () => {
    view.showWave = !view.showWave;
    view.wave = null;
    refresh();
  };
  view.draw = (ctx, w, h) => _msDraw(ctx, w, h, view, instrumentProgress(o));
  return view;
}

function _msDraw(ctx, w, h, view, progress) {
  ctx.font = '600 10px ui-monospace, monospace';
  if (!view.zones.length) {
    ctx.fillStyle = 'rgba(200, 221, 64, 0.8)';
    ctx.fillText(view.label ? view.label.text : 'BUILT-IN BANKS', 8, 16);
    ctx.fillStyle = 'rgba(142, 158, 173, 0.7)';
    ctx.fillText('choose an instrument: tap the source name', 8, 32);
  } else if (view.showWave && view.wave) {
    // waveform of the last note's zone
    ctx.strokeStyle = '#75c240';
    ctx.beginPath();
    const cols = view.wave.length / 2;
    for (let c = 0; c < cols; c++) {
      const x = (c / cols) * w;
      ctx.moveTo(x, h * 0.5 - view.wave[c * 2 + 1] * h * 0.45);
      ctx.lineTo(x, h * 0.5 - view.wave[c * 2] * h * 0.45);
    }
    ctx.stroke();
  } else {
    // zone map: keys left to right, velocity bottom to top
    const x = (k) => (k / 128) * w;
    const y = (v) => h - (v / 128) * h;
    view.zones.forEach((z, i) => {
      const hit = i === view.last;
      ctx.fillStyle = hit ? 'rgba(200, 221, 64, 0.85)' : z.loaded ? 'rgba(117, 194, 64, 0.35)' : 'rgba(142, 158, 173, 0.25)';
      ctx.fillRect(x(z.lokey), y(z.hivel + 1), Math.max(1, x(z.hikey + 1) - x(z.lokey) - 1), Math.max(1, y(z.lovel) - y(z.hivel + 1) - 1));
    });
  }
  if (view.label && view.zones.length) {
    ctx.fillStyle = view.label.state === 'missing' ? '#e0605a' : 'rgba(220, 230, 220, 0.85)';
    ctx.fillText(view.label.text.slice(0, 32), 6, 12);
  }
  if (progress != null) {
    // the small green progress bar while samples arrive
    ctx.fillStyle = 'rgba(36, 52, 47, 0.9)';
    ctx.fillRect(6, h - 6, w - 12, 3);
    ctx.fillStyle = '#75c240';
    ctx.fillRect(6, h - 6, (w - 12) * Math.max(0, Math.min(1, progress)), 3);
  }
}

export const MULTISAMPLE_MODE = _MS_MODE;

// Multisample oscillator mode in the UI layer: the instrument menu (imported instruments, Load SFZ,
// Switch to Single Sample) and the oscillator display. The zone map, the lit zone, the waveform columns,
// the green progress bar and the label all come from the Rust side (crates/dsp/src/multisample.rs,
// ms_view / ms_label) as rectangles and text; this module paints them and forwards taps and choices.

import { mbText } from './web-audio.js';
import { UI_THEME, uiTint } from './ui-theme.js';
import { openSheet, closeActiveSheet } from './ui-shell.js';
import { ASSET_ACCEPT, ASSET_TARGET, importAndReport, onAssetChange, pickFiles, removeUserItem, userInstrumentPack, useInstrument } from './asset-import.js';

const _MS_MODE = 4;
// Fill of each rectangle style (multisample::STYLE_*): waiting zone, loaded zone, lit zone, waveform
// column, progress track, progress fill.
const _MS_FILL = [
  uiTint(UI_THEME.ink3, 0.25),
  uiTint(UI_THEME.sig, 0.35),
  uiTint(UI_THEME.sigHi, 0.85),
  UI_THEME.sig,
  uiTint(UI_THEME.surface, 0.9),
  UI_THEME.sig,
];

// The source label of oscillator `o`: { text, state }.
export function instrumentLabel(synth, o) {
  return synth
    .msLabel(o)
    .then((l) => ({ text: l.text, state: l.missing ? 'missing' : 'ok' }))
    .catch(() => ({ text: '', state: 'ok' }));
}

export function openInstrumentMenu(synth, o) {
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
      if (files.length) importAndReport(synth, files, { target: ASSET_TARGET.PAGE, osc: o });
    });
  };
  item('LOAD SFZ…', 'Pick the .sfz file together with the audio it names, or a zip of them', load(false));
  item('LOAD SFZ FOLDER…', 'Pick the folder that holds the .sfz file and its samples', load(true));
  item('SWITCH TO SINGLE SAMPLE', "The zone of the last note played becomes this oscillator's sample (Sample mode)", () => {
    closeActiveSheet();
    synth.msToSingleSample(o).then((ok) => {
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
      pick.textContent = `${e.name} · ${e.zones} zones · ${mbText(e.bytes, 1)}`;
      pick.addEventListener('click', () => {
        closeActiveSheet();
        synth.pushUndo();
        useInstrument(synth, o, e.id).catch((err) => openSheet({ title: 'INSTRUMENT NOT LOADED', content: _msNote(String((err && err.message) || err)) }));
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
          openInstrumentMenu(synth, o);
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

// Display of oscillator `o` in Multisample mode for a w x h canvas. `redraw` repaints the oscillator
// display; `isShown` says whether the oscillator is in Multisample mode and on screen.
export function createInstrumentView(synth, o, w, h, redraw, isShown) {
  const view = { rects: null, label: null, wave: false };
  let busy = false;
  const refresh = async () => {
    if (busy || !synth.supportsUserAudio()) return;
    busy = true;
    try {
      const [rects, label] = await Promise.all([synth.msView(o, w, h, view.wave), instrumentLabel(synth, o)]);
      view.rects = rects;
      view.label = label;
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
  // A tap shows the waveform of the last note's zone, another the zone map again
  view.toggleWave = () => {
    view.wave = !view.wave;
    refresh();
  };
  view.draw = (ctx) => {
    const r = view.rects;
    for (let i = 0; r && i + 5 <= r.length; i += 5) {
      ctx.fillStyle = _MS_FILL[r[i + 4]] || _MS_FILL[0];
      ctx.fillRect(r[i], r[i + 1], r[i + 2], r[i + 3]);
    }
    if (view.label && view.label.text) {
      ctx.font = '600 10px ui-monospace, monospace';
      ctx.fillStyle = view.label.state === 'missing' ? UI_THEME.alert : uiTint(UI_THEME.ink, 0.85);
      ctx.fillText(view.label.text.slice(0, 32), 6, 12);
    }
  };
  return view;
}

export const MULTISAMPLE_MODE = _MS_MODE;

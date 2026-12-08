// CONVOLVE impulse responses on the page: the IMPULSE control (built-ins named by the engine, imports from the
// device library), its IMPORT button and drop target, and the loop that prepares what the worklet engine asks
// for on this thread (crates/wasm/src/conv.rs) and hands it over. What to prepare, the fallback for a missing
// import and every number come from the engine; this file reads files and moves buffers.

import { engineLabels } from './params.js';
import { ASSET_ACCEPT, ASSET_TARGET, importAndReport, onAssetChange, pickFiles, readUserPcm, setAssetHandler, userLibrary } from './asset-import.js';

const CI_ON = 2176;
const CI_IR = 2177;
const CI_USER_BASE = 16;
const CI_POLL_MS = 200;
const CI_STATUS_EVERY = 5;

let ciEngine = null;
let ciBusy = false;
let ciTicks = 0;
let ciStatus = null;
const ciListeners = new Set();

const ciRefText = (e) =>
  `${e.id}\t${e.hash || ''}\t${Number(e.seconds) || 0}\t${e.channels || 1}\t${String(e.name || '').replace(/[\t\r\n]/g, ' ')}`;

function ciParseRef(text) {
  const f = String(text || '').split('\t');
  if (f.length < 5 || !/^\d+$/.test(f[0])) return null;
  return { id: Number(f[0]), hash: f[1], seconds: Number(f[2]) || 0, channels: Number(f[3]) || 1, name: f.slice(4).join(' ') };
}

// The library entry a request for imported impulse `id` means: the same id with the same content, else the same
// content under another id (another device numbered it differently), else the same name.
function ciFind(lib, id, ref) {
  const same = ref && ref.id === id ? ref : null;
  return (
    lib.find((e) => e.id === id && (!same || !same.hash || e.hash === same.hash)) ||
    (same && same.hash ? lib.find((e) => e.hash === same.hash) : null) ||
    (same && same.name ? lib.find((e) => e.name === same.name) : null) ||
    null
  );
}

async function ciService(engine) {
  if (ciBusy) return;
  ciBusy = true;
  try {
    const req = await engine.convRequest();
    if (req) {
      let pcm = null;
      let missing = 0;
      if (req.ir >= CI_USER_BASE) {
        const id = Math.round(req.ir);
        const ref = ciParseRef(await engine.convRef());
        const entry = ciFind(await userLibrary('ir'), id, ref);
        if (entry && entry.id !== id) {
          // Re-link the patch to this device's copy; the next request asks for it.
          engine.convSetRef(ciRefText(entry));
          engine.setParam(CI_IR, entry.id, false);
          return;
        }
        if (entry) pcm = await readUserPcm('ir', entry.id);
        if (!pcm || !pcm.chans || !pcm.chans.length) {
          pcm = null;
          missing = id;
        } else if (!ref || ref.id !== id) {
          engine.convSetRef(ciRefText(entry));
        }
      }
      const made = engine.convPrepare(req, pcm);
      if (made) await engine.convInstall(req.token, made.blob, made.report, missing);
      ciTicks = CI_STATUS_EVERY;
    }
    if (++ciTicks >= CI_STATUS_EVERY) {
      ciTicks = 0;
      ciStatus = await engine.convStatus();
      ciListeners.forEach((fn) => fn(ciStatus));
    }
  } catch (_) {
    /* the next poll tries again */
  } finally {
    ciBusy = false;
  }
}

function ciStart(engine) {
  if (ciEngine) return;
  ciEngine = engine;
  setInterval(() => {
    if (engine.getStatus().ready && engine.getParam(CI_ON) >= 0.5) ciService(engine);
  }, CI_POLL_MS);
  // An impulse imported anywhere on the page lands in the module, which joins MAIN if it was out of the rack.
  setAssetHandler('impulse', async (entry) => {
    if (engine.getParam(CI_ON) < 0.5) await engine.fxRackOp('add', 13, 0);
    engine.convSetRef(ciRefText(entry));
    engine.setParam(CI_IR, entry.id, true);
  });
}

function ciStatusText(s) {
  if (!s) return '';
  if (s.notice) return s.notice;
  if (s.state === 'preparing' || s.state === 'fading') return 'Loading impulse…';
  if (s.state !== 'playing' || !s.seconds) return '';
  const len = `${Number(s.seconds).toFixed(2)} s ${s.channels === 2 ? 'stereo' : 'mono'}`;
  return s.cut > 0 ? `${len} · cut from ${Number(s.cut).toFixed(1)} s (longest ${s.maxSeconds} s)` : len;
}

// IMPULSE: < menu > with the built-ins and the imported impulses, IMPORT, a status line. Dropping audio on it
// imports an impulse (data-asset-target 4).
export function mountConvImpulse(ctx, label, color) {
  const { engine, registerSync } = ctx;
  ciStart(engine);
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const node = el('div', 's2-fxr-wide s2-fxr-mode s2-conv-ir');
  node.dataset.assetTarget = String(ASSET_TARGET.IMPULSE);
  node.appendChild(el('div', 'knob-label', label));
  const line = el('div', 's2-fxr-modeline');
  const btn = (text, aria) => {
    const b = el('button', 's2-step-btn', text);
    b.type = 'button';
    b.setAttribute('aria-label', aria);
    b.title = aria;
    return b;
  };
  const prev = btn('◀', 'Previous impulse');
  const next = btn('▶', 'Next impulse');
  const sel = el('select', 's2-select s2-fxr-sel');
  sel.setAttribute('aria-label', 'Convolve impulse');
  const imp = el('button', 's2-toggle s2-conv-import', 'IMPORT');
  imp.type = 'button';
  imp.title = 'Import an impulse response (WAV, AIFF, FLAC); dropping a file here works too';
  line.append(prev, sel, next, imp);
  node.appendChild(line);
  const status = el('div', 's2-fxr-hint s2-conv-status');
  status.style.borderLeftColor = color;
  node.appendChild(status);

  let user = [];
  const ids = () => engineLabels('FX_CONV_IR').map((_, i) => i).concat(user.map((e) => e.id));
  const fill = () => {
    sel.innerHTML = '';
    engineLabels('FX_CONV_IR').forEach((name, i) => {
      const o = el('option', '', name);
      o.value = String(i);
      sel.appendChild(o);
    });
    const cur = Math.round(engine.getParam(CI_IR));
    if (user.length || cur >= CI_USER_BASE) {
      const g = el('optgroup');
      g.label = 'Imported';
      user.forEach((e) => {
        const o = el('option', '', e.name);
        o.value = String(e.id);
        g.appendChild(o);
      });
      if (cur >= CI_USER_BASE && !user.some((e) => e.id === cur)) {
        const o = el('option', '', 'Missing impulse');
        o.value = String(cur);
        g.appendChild(o);
      }
      sel.appendChild(g);
    }
    sel.value = String(cur);
  };
  const choose = (id) => {
    const entry = user.find((e) => e.id === id);
    if (entry) engine.convSetRef(ciRefText(entry));
    engine.setParam(CI_IR, id, true);
  };
  const step = (dir) => {
    const list = ids();
    const at = list.indexOf(Math.round(engine.getParam(CI_IR)));
    choose(list[(Math.max(0, at) + dir + list.length) % list.length]);
  };
  prev.addEventListener('click', () => step(-1));
  next.addEventListener('click', () => step(1));
  sel.addEventListener('change', () => choose(Number(sel.value)));
  imp.addEventListener('click', () =>
    pickFiles({ accept: ASSET_ACCEPT.audio, multiple: false }).then((files) => {
      if (files.length) importAndReport(engine, files, { target: ASSET_TARGET.IMPULSE });
    }),
  );
  const reload = () =>
    userLibrary('ir').then((l) => {
      user = l;
      fill();
    });
  registerSync(CI_IR, fill);
  onAssetChange((kind) => {
    if (kind === 'ir') reload();
  });
  ciListeners.add((s) => {
    status.textContent = ciStatusText(s);
  });
  reload();
  return node;
}

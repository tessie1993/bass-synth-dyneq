// SONG page markers and locators, tempo map (steps in the SONG tempo lane), time signature, metronome, go to.
import { arrBtn, arrSheetMenu, arrAskName, arrFmtPos } from './ui-arr-kit.js';
import { arrX } from './ui-arr-draw.js';
import { openSheet } from './ui-shell.js';
import { autoApi, autoTargetTempo, AUTO_EPS } from './daw-auto-api.js';

const MK_PPQN = 960;
const MK_TEMPO_MIN = 40;
const MK_TEMPO_SPAN = 200;
const MK_HIT_PX = 16;
export const MK_SIGS = [
  [2, 4], [3, 4], [4, 4], [5, 4], [6, 4], [7, 4], [9, 4], [12, 4],
  [2, 2], [3, 2], [4, 2],
  [6, 8], [12, 8],
];

// Flags of the markers over the ruler: a line and the name on a dark tab.
export function mkDrawRuler(cv, V, markers) {
  if (!markers || !markers.length) return;
  const g = cv.getContext('2d');
  const dpr = window.devicePixelRatio || 1;
  const w = cv.width / dpr;
  const h = cv.height / dpr;
  g.save();
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.font = 'bold 10px sans-serif';
  g.textBaseline = 'middle';
  for (const m of markers) {
    const x = Math.round(arrX(V, m.tick)) + 0.5;
    if (x < -80 || x > w) continue;
    g.strokeStyle = '#ff9f43';
    g.lineWidth = 1;
    g.beginPath();
    g.moveTo(x, 10);
    g.lineTo(x, h);
    g.stroke();
    const label = m.name || 'M' + m.num;
    const tw = Math.min(90, g.measureText(label).width + 8);
    g.fillStyle = 'rgba(60,34,8,0.92)';
    g.fillRect(x, 10, tw, 11);
    g.fillStyle = '#ffcf9a';
    g.save();
    g.beginPath();
    g.rect(x, 10, tw, 11);
    g.clip();
    g.fillText(label, x + 4, 16);
    g.restore();
  }
  g.restore();
}

// "bar.beat.sixteenth" (beat and sixteenth optional) -> tick, or null.
export function mkParsePos(text, bpb) {
  const p = String(text).trim().split(/[.:\s|]+/).filter(Boolean).map(Number);
  if (!p.length || p.some((x) => !Number.isFinite(x))) return null;
  const bar = Math.max(1, Math.floor(p[0]));
  const beat = Math.max(1, Math.floor(p[1] || 1));
  const six = Math.max(1, Math.floor(p[2] || 1));
  return ((bar - 1) * bpb + (beat - 1)) * MK_PPQN + (six - 1) * (MK_PPQN / 4);
}

// a: { ext, dirty, toast, seek, playTick, bpb, setSig, loop, setLoop, ruler, view, snap, selectTool, engine,
//      masterId, bpm, setBpm, metro, setMetro, draw }
export function mountMarkers(a) {
  const st = () => {
    const e = a.ext();
    if (!Array.isArray(e.markers)) e.markers = [];
    return e;
  };
  const list = () => st().markers.slice().sort((x, y) => x.tick - y.tick);
  const nextNum = () => st().markers.reduce((n, m) => Math.max(n, m.num || 0), 0) + 1;
  function add(tick, name) {
    const num = nextNum();
    st().markers.push({ num, tick: Math.max(0, Math.round(tick)), name: name || 'Marker ' + num });
    a.dirty();
    a.draw();
    a.toast('Marker ' + num + ' at ' + arrFmtPos(tick, a.bpb()) + '.');
  }
  function remove(m) {
    const e = st();
    e.markers = e.markers.filter((x) => x !== m);
    a.dirty();
    a.draw();
  }
  function rename(m) {
    const n = arrAskName('Marker name', m.name);
    if (!n) return;
    m.name = n;
    a.dirty();
    a.draw();
  }
  function step(dir) {
    const t = a.playTick();
    const ms = list();
    const m = dir > 0 ? ms.find((x) => x.tick > t + 1) : ms.reverse().find((x) => x.tick < t - MK_PPQN / 8);
    if (m) a.seek(m.tick);
    else if (dir < 0) a.seek(0);
  }
  function loopFrom(m) {
    const ms = list();
    const i = ms.indexOf(m);
    const end = i >= 0 && i + 1 < ms.length ? ms[i + 1].tick : m.tick + a.bpb() * MK_PPQN * 4;
    a.setLoop(true, m.tick, end);
    a.seek(m.tick);
  }
  function hitAt(x) {
    const V = a.view();
    let best = null;
    let bd = MK_HIT_PX;
    for (const m of st().markers) {
      const d = Math.abs(arrX(V, m.tick) - x);
      if (d < bd) {
        bd = d;
        best = m;
      }
    }
    return best;
  }

  // Ruler: tap on a flag goes there; hold adds a marker (or opens the flag's menu).
  const ruler = a.ruler;
  let press = null;
  ruler.addEventListener('pointerdown', (e) => {
    const r = ruler.getBoundingClientRect();
    const x = e.clientX - r.left;
    press = { x, cx: e.clientX, long: false, timer: 0 };
    press.timer = setTimeout(() => {
      if (!press) return;
      press.long = true;
      if (navigator.vibrate) navigator.vibrate(10);
      const m = hitAt(press.x);
      if (m) markerMenu(m);
      else {
        const V = a.view();
        add(a.snap(Math.max(0, (press.x / V.zoom + V.scroll) * MK_PPQN)));
      }
    }, 520);
  });
  ruler.addEventListener('pointermove', (e) => {
    if (press && Math.abs(e.clientX - press.cx) > 10) {
      clearTimeout(press.timer);
      press = null;
    }
  });
  const cancel = () => {
    if (press) clearTimeout(press.timer);
    press = null;
  };
  ruler.addEventListener('pointercancel', cancel);
  ruler.addEventListener('pointerup', () => {
    if (!press) return;
    clearTimeout(press.timer);
    const p = press;
    press = null;
    if (p.long || a.selectTool()) return;
    const m = hitAt(p.x);
    if (m) setTimeout(() => a.seek(m.tick), 0);
  });

  function markerMenu(m) {
    arrSheetMenu((m.name || 'Marker') + ' · ' + arrFmtPos(m.tick, a.bpb()), [
      { label: 'GO TO', fn: () => a.seek(m.tick) },
      { label: 'LOOP TO NEXT MARKER', fn: () => loopFrom(m) },
      { label: 'MOVE TO PLAYHEAD', fn: () => ((m.tick = Math.round(a.playTick())), a.dirty(), a.draw()) },
      { label: 'RENAME', fn: () => rename(m) },
      { label: 'DELETE', fn: () => remove(m) },
    ]);
  }

  function markersSheet() {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    let h = null;
    const reopen = () => {
      if (h) h.close();
      markersSheet();
    };
    const top = document.createElement('div');
    top.className = 'arr-menu-grid';
    top.append(
      arrBtn('+ MARKER', 'arr-menu-btn', 'Add a marker at the playhead', () => (add(a.playTick()), reopen())),
      arrBtn('+ LOOP', 'arr-menu-btn', 'Add markers at the loop start and end', () => {
        const L = a.loop();
        if (!(L.end > L.start)) return a.toast('Set a loop on the ruler first.');
        add(L.start, 'Loop start');
        add(L.end, 'Loop end');
        reopen();
      }),
      arrBtn('◀ PREV', 'arr-menu-btn', 'Previous marker', () => step(-1)),
      arrBtn('NEXT ▶', 'arr-menu-btn', 'Next marker', () => step(1))
    );
    box.appendChild(top);
    const ms = list();
    if (!ms.length) {
      const n = document.createElement('div');
      n.className = 'arr-menu-note';
      n.textContent = 'No markers yet. Hold on the ruler to drop one, or use + MARKER.';
      box.appendChild(n);
    }
    ms.forEach((m) => {
      const row = document.createElement('div');
      row.className = 'arr-menu-row';
      const go = arrBtn(m.num + ' · ' + (m.name || '') + ' · ' + arrFmtPos(m.tick, a.bpb()), 'arr-menu-btn', 'Go to ' + m.name, () => a.seek(m.tick));
      go.style.flex = '1 1 auto';
      go.style.textAlign = 'left';
      row.append(
        go,
        arrBtn('⟲', 'arr-menu-btn', 'Loop from ' + m.name + ' to the next marker', () => loopFrom(m)),
        arrBtn('✎', 'arr-menu-btn', 'Rename ' + m.name, () => (rename(m), reopen())),
        arrBtn('✕', 'arr-menu-btn is-danger', 'Delete ' + m.name, () => (remove(m), reopen()))
      );
      box.appendChild(row);
    });
    h = openSheet({ title: 'MARKERS', content: box });
  }

  // ---- go to ----
  function gotoSheet() {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const inp = document.createElement('input');
    inp.className = 'arr-menu-input';
    inp.inputMode = 'decimal';
    inp.value = arrFmtPos(a.playTick(), a.bpb());
    inp.setAttribute('aria-label', 'Position as bar.beat.sixteenth');
    let h = null;
    const go = () => {
      const t = mkParsePos(inp.value, a.bpb());
      if (t == null) return a.toast('Type a position like 9.1.1');
      a.seek(t);
      if (h) h.close();
    };
    inp.addEventListener('keydown', (e) => e.key === 'Enter' && go());
    box.append(inp, arrBtn('GO', 'arr-menu-btn', 'Go to the position', go));
    h = openSheet({ title: 'GO TO', content: box });
    setTimeout(() => {
      inp.focus();
      inp.select();
    }, 50);
  }

  // ---- time signature ----
  function sigSheet() {
    const cur = st().sig || [a.bpb(), 4];
    arrSheetMenu('TIME SIGNATURE', [
      ...MK_SIGS.map(([n, d]) => ({
        label: n + '/' + d,
        active: cur[0] === n && cur[1] === d,
        fn: () => {
          st().sig = [n, d];
          a.setSig(Math.max(1, Math.round((n * 4) / d)));
          a.dirty();
        },
      })),
      { note: 'The bar length and the click follow the signature (quarter-note beats; 6/8 clicks in dotted quarters).' },
    ]);
  }

  // ---- metronome ----
  function metroSheet() {
    const box = document.createElement('div');
    box.className = 'arr-menu';
    const m = a.metro();
    const on = arrBtn(m.on ? 'CLICK ON' : 'CLICK OFF', 'arr-menu-btn' + (m.on ? ' is-active' : ''), 'Metronome on or off', () => {
      a.setMetro({ on: !a.metro().on });
      const now = a.metro().on;
      on.textContent = now ? 'CLICK ON' : 'CLICK OFF';
      on.classList.toggle('is-active', now);
    });
    const lab = document.createElement('label');
    lab.className = 'arr-menu-range';
    const txt = document.createElement('span');
    const rng = document.createElement('input');
    rng.type = 'range';
    rng.min = '0';
    rng.max = '2';
    rng.step = '0.05';
    rng.value = String(m.gain ?? 0.6);
    const paint = () => (txt.textContent = 'LEVEL ' + Math.round(Number(rng.value) * 100) + '%');
    paint();
    rng.addEventListener('input', () => {
      paint();
      a.setMetro({ gain: Number(rng.value) });
    });
    lab.append(txt, rng);
    box.append(on, lab, arrBtn('TIME SIGNATURE…', 'arr-menu-btn', 'Time signature', () => sigSheet()));
    openSheet({ title: 'METRONOME', content: box });
  }

  // ---- tempo map: step changes in the SONG tempo lane ----
  const api = autoApi(a.engine);
  const norm = (bpm) => Math.max(0, Math.min(1, (bpm - MK_TEMPO_MIN) / MK_TEMPO_SPAN));
  const denorm = (v) => Math.round((MK_TEMPO_MIN + v * MK_TEMPO_SPAN) * 10) / 10;
  async function target() {
    const id = await a.masterId();
    return id >= 0 ? autoTargetTempo(id) : null;
  }
  async function readEvents() {
    const t = await target();
    if (!t) return [];
    const pts = (await api.points(t)).slice().sort((x, y) => x.t - y.t);
    const ev = [];
    pts.forEach((p, i) => {
      const n = pts[i + 1];
      if (n && n.t - p.t <= AUTO_EPS * 1.5) return;
      const bpm = denorm(p.v);
      if (ev.length && Math.abs(ev[ev.length - 1].bpm - bpm) < 0.05) return;
      ev.push({ beat: Math.max(0, p.t), bpm });
    });
    return ev;
  }
  async function writeEvents(ev) {
    const t = await target();
    if (!t) return a.toast('The song tempo lane is not available.');
    ev.sort((x, y) => x.beat - y.beat);
    if (!ev.length) {
      await api.clear(t);
      return;
    }
    if (ev[0].beat > 0) ev.unshift({ beat: 0, bpm: ev[0].bpm });
    if (ev.length === 1) {
      await api.clear(t);
      a.setBpm(ev[0].bpm);
      return;
    }
    const pts = [];
    ev.forEach((e, i) => {
      if (i > 0) pts.push({ t: Math.max(0, e.beat - AUTO_EPS), v: norm(ev[i - 1].bpm), c: 0 });
      pts.push({ t: e.beat, v: norm(e.bpm), c: 0 });
    });
    await api.write(t, pts);
    a.dirty();
  }
  async function tempoSheet() {
    let ev = await readEvents();
    if (!ev.length) ev = [{ beat: 0, bpm: a.bpm() }];
    const box = document.createElement('div');
    box.className = 'arr-menu';
    let h = null;
    const reopen = () => {
      if (h) h.close();
      tempoSheet();
    };
    const bpbQ = a.bpb();
    const note = document.createElement('div');
    note.className = 'arr-menu-note';
    note.textContent = 'Tempo changes jump at the start of their bar. They live in the SONG tempo automation lane.';
    box.appendChild(note);
    ev.forEach((e, i) => {
      const row = document.createElement('div');
      row.className = 'arr-menu-row';
      const bar = document.createElement('input');
      bar.className = 'arr-menu-input';
      bar.inputMode = 'numeric';
      bar.style.width = '72px';
      bar.value = String(Math.floor(e.beat / bpbQ) + 1);
      bar.disabled = i === 0;
      bar.setAttribute('aria-label', 'Bar of tempo change ' + (i + 1));
      const val = document.createElement('input');
      val.className = 'arr-menu-input';
      val.inputMode = 'decimal';
      val.style.width = '84px';
      val.value = String(e.bpm);
      val.setAttribute('aria-label', 'Tempo of change ' + (i + 1));
      const lbl = document.createElement('span');
      lbl.className = 'arr-menu-note';
      lbl.textContent = i === 0 ? 'START' : 'BAR';
      const commit = async () => {
        const b = Math.max(1, Math.floor(Number(bar.value) || 1));
        const v = Math.max(MK_TEMPO_MIN, Math.min(MK_TEMPO_MIN + MK_TEMPO_SPAN, Number(val.value) || e.bpm));
        e.beat = i === 0 ? 0 : (b - 1) * bpbQ;
        e.bpm = v;
        await writeEvents(ev.slice());
      };
      bar.addEventListener('change', commit);
      val.addEventListener('change', commit);
      row.append(lbl, bar, val, arrBtn('BPM', 'arr-menu-btn', 'Go to this change', () => a.seek(e.beat * MK_PPQN)));
      if (i > 0)
        row.appendChild(
          arrBtn('✕', 'arr-menu-btn is-danger', 'Remove tempo change ' + (i + 1), async () => {
            ev.splice(i, 1);
            await writeEvents(ev.slice());
            reopen();
          })
        );
      box.appendChild(row);
    });
    const grid = document.createElement('div');
    grid.className = 'arr-menu-grid';
    grid.append(
      arrBtn('+ AT PLAYHEAD BAR', 'arr-menu-btn', 'Add a tempo change at the bar of the playhead', async () => {
        const beat = Math.floor(a.playTick() / MK_PPQN / bpbQ) * bpbQ;
        const prev = ev.filter((x) => x.beat <= beat).pop();
        const v = Math.max(MK_TEMPO_MIN, Math.min(MK_TEMPO_MIN + MK_TEMPO_SPAN, (prev ? prev.bpm : a.bpm())));
        if (!ev.some((x) => Math.abs(x.beat - beat) < 1e-6)) ev.push({ beat, bpm: v });
        await writeEvents(ev.slice());
        reopen();
      }),
      arrBtn('CLEAR MAP', 'arr-menu-btn is-danger', 'Remove every tempo change', async () => {
        const first = ev[0] ? ev[0].bpm : a.bpm();
        await writeEvents([{ beat: 0, bpm: first }]);
        reopen();
      })
    );
    box.appendChild(grid);
    h = openSheet({ title: 'TEMPO MAP', content: box });
  }

  return {
    markers: () => st().markers,
    add,
    step,
    markersSheet,
    gotoSheet,
    sigSheet,
    metroSheet,
    tempoSheet,
    menuItems: () => [
      { label: 'MARKERS…', fn: () => markersSheet() },
      { label: 'GO TO…', fn: () => gotoSheet() },
      { label: 'TEMPO MAP…', fn: () => tempoSheet() },
      { label: 'TIME SIGNATURE…', fn: () => sigSheet() },
      { label: 'METRONOME…', fn: () => metroSheet() },
    ],
  };
}

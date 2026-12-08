// Curve editor canvas: forwards pointer events to the Rust engine's curve editor and draws the view it returns
// (crates/dsp/src/curve_edit.rs). Used for the VELO / NOTE response curves and a matrix row's custom curve.

import { CURVE_GESTURE, CURVE_FLAG } from './web-audio.js';

export function mountCurveEditor(parent, host, target, { label = 'Curve', cls = '' } = {}) {
  const cv = document.createElement('canvas');
  cv.className = 's2-curve-edit' + (cls ? ' ' + cls : '');
  cv.style.touchAction = 'none';
  cv.setAttribute('role', 'img');
  cv.setAttribute('aria-label', label);
  parent.appendChild(cv);
  let tgt = target;
  let down = false;

  const size = () => [cv.clientWidth, cv.clientHeight];
  const flags = (ev) => (ev.altKey ? CURVE_FLAG.all : 0) | (ev.pointerType === 'touch' ? CURVE_FLAG.touch : 0);
  const send = (kind, ev) => {
    const [w, h] = size();
    host.curveGesture(tgt, kind, ev.offsetX, ev.offsetY, w, h, flags(ev));
  };

  cv.addEventListener('pointerdown', (ev) => {
    if (ev.button !== 0) return;
    ev.preventDefault();
    cv.setPointerCapture(ev.pointerId);
    down = true;
    send(CURVE_GESTURE.down, ev);
  });
  cv.addEventListener('pointermove', (ev) => {
    if (down) send(CURVE_GESTURE.move, ev);
  });
  const end = (ev) => {
    if (!down) return;
    down = false;
    send(CURVE_GESTURE.up, ev);
  };
  cv.addEventListener('pointerup', end);
  cv.addEventListener('pointercancel', end);
  cv.addEventListener('dblclick', (ev) => send(CURVE_GESTURE.double, ev));

  function draw() {
    if (!cv.isConnected || cv.offsetParent === null) return;
    const [w, h] = size();
    if (!w || !h) return;
    const dpr = window.devicePixelRatio || 1;
    const bw = (w * dpr) | 0;
    const bh = (h * dpr) | 0;
    if (cv.width !== bw || cv.height !== bh) {
      cv.width = bw;
      cv.height = bh;
    }
    const g = cv.getContext('2d');
    if (!g) return;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);
    const v = host.curveView(tgt, w, h);
    if (!v) return;
    const css = getComputedStyle(cv);
    g.strokeStyle = css.color;
    g.lineWidth = 2;
    g.beginPath();
    v.line.forEach((p, i) => (i ? g.lineTo(p.x, p.y) : g.moveTo(p.x, p.y)));
    g.stroke();
    g.fillStyle = css.color;
    v.points.forEach((p, i) => {
      const on = !v.handle && v.dragged === i;
      g.beginPath();
      g.arc(p.x, p.y, on ? 5 : 3.5, 0, Math.PI * 2);
      g.fill();
    });
    v.handles.forEach((p, i) => {
      if (!p.on) return;
      const on = v.handle && v.dragged === i;
      g.beginPath();
      g.arc(p.x, p.y, on ? 4 : 2.5, 0, Math.PI * 2);
      g.stroke();
    });
  }
  const subs = [host.on('view', draw), host.on('refresh', draw)];

  return {
    el: cv,
    draw,
    setTarget(t) {
      tgt = t;
      draw();
    },
    target: () => tgt,
    destroy() {
      subs.forEach((off) => off());
    },
    init() {
      host.curveGesture(tgt, CURVE_GESTURE.init, 0, 0, ...size(), 0);
    },
  };
}

// Canvas drawing of the arrangement: ruler with loop brace, lanes with clips and their note / waveform miniatures.
export const ARR_RULER_H = 30;
export const ARR_ROW_H = 72;
export const ARR_HEAD_W = 104;

// View: { scroll (beats at x 0), zoom (px per beat), bpb, playTick, loop {on, start, end}, range {a, b, tracks Set}|null }
export const arrX = (V, tick) => (tick / 960 - V.scroll) * V.zoom;
export const arrT = (V, x) => (x / V.zoom + V.scroll) * 960;

export function arrFit(cv, h) {
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const w = cv.clientWidth || 260;
  if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(h * dpr)) {
    cv.width = Math.round(w * dpr);
    cv.height = Math.round(h * dpr);
  }
  const g = cv.getContext('2d');
  if (g) g.setTransform(dpr, 0, 0, dpr, 0, 0);
  return [g, w];
}

// Beats between grid lines for the zoom: whole bars when zoomed out, beats, then sixteenths.
export function arrGridBeats(V) {
  if (V.zoom * V.bpb < 28) return V.bpb * 4;
  if (V.zoom < 14) return V.bpb;
  if (V.zoom < 60) return 1;
  return 0.25;
}

export function arrDrawRuler(cv, V) {
  const H = ARR_RULER_H;
  const [g, w] = arrFit(cv, H);
  if (!g) return;
  g.fillStyle = '#1b2229';
  g.fillRect(0, 0, w, H);
  if (V.range) {
    g.fillStyle = 'rgba(255,211,77,0.22)';
    g.fillRect(arrX(V, V.range.a), 10, arrX(V, V.range.b) - arrX(V, V.range.a), H - 10);
  }
  if (V.loop.end > V.loop.start) {
    const x0 = arrX(V, V.loop.start);
    const x1 = arrX(V, V.loop.end);
    g.fillStyle = V.loop.on ? 'rgba(43,166,225,0.75)' : 'rgba(139,156,170,0.35)';
    g.fillRect(x0, 0, x1 - x0, 9);
    g.fillRect(x0, 0, 3, 14);
    g.fillRect(x1 - 3, 0, 3, 14);
  }
  g.font = '11px sans-serif';
  const step = Math.max(1, arrGridBeats(V));
  for (let b = Math.floor(V.scroll / step) * step; arrX(V, b * 960) < w; b += step) {
    const x = Math.round(arrX(V, b * 960)) + 0.5;
    const isBar = b % V.bpb === 0;
    g.strokeStyle = isBar ? 'rgba(238,253,255,0.6)' : 'rgba(238,253,255,0.25)';
    g.beginPath();
    g.moveTo(x, isBar ? 12 : 22);
    g.lineTo(x, H);
    g.stroke();
    if (isBar) {
      g.fillStyle = 'rgba(238,253,255,0.85)';
      g.fillText(String(b / V.bpb + 1), x + 3, 23);
    }
  }
  const xp = arrX(V, V.playTick);
  g.fillStyle = '#eefdff';
  g.beginPath();
  g.moveTo(xp - 6, H - 8);
  g.lineTo(xp + 6, H - 8);
  g.lineTo(xp, H);
  g.fill();
}

// Placement-local spans of clip content: [{ u0, u1, c0 }] where content tick = c0 + (u - u0).
function arrSegments(it, m, span) {
  const out = [];
  const startM = m ? m.startM : 0;
  const end = m ? m.end : it.length;
  if (m && m.loopOn && m.loopLen > 0) {
    const le = m.loopStart + m.loopLen;
    let u = 0;
    let c = startM;
    let guard = 0;
    while (u < span && guard++ < 512) {
      const stop = c < le ? le : c + 1;
      out.push({ u0: u, u1: u + (stop - c), c0: c });
      u += stop - c;
      c = m.loopStart;
    }
    return out;
  }
  const len = Math.max(1, end - startM);
  const reps = it.looped ? Math.min(512, Math.ceil(span / len)) : 1;
  for (let k = 0; k < reps; k++) out.push({ u0: k * len, u1: (k + 1) * len, c0: startM });
  return out;
}

// row: { y (unused), h, color, dim, selected, inRange, drop, items: [{ it, mini, audio, sel, name, color, mute, ghost }], take }
export function arrDrawLane(cv, V, row) {
  const H = row.h;
  const [g, w] = arrFit(cv, H);
  if (!g) return;
  g.fillStyle = row.selected ? '#182028' : '#141a20';
  g.fillRect(0, 0, w, H);
  const step = arrGridBeats(V);
  for (let b = Math.floor(V.scroll / step) * step; arrX(V, b * 960) < w; b += step) {
    const x = Math.round(arrX(V, b * 960)) + 0.5;
    const bar = Math.abs(b / V.bpb - Math.round(b / V.bpb)) < 1e-6;
    g.strokeStyle = bar ? 'rgba(139,202,243,0.22)' : 'rgba(139,202,243,0.07)';
    g.beginPath();
    g.moveTo(x, 0);
    g.lineTo(x, H);
    g.stroke();
  }
  if (V.loop.on) {
    g.fillStyle = 'rgba(43,166,225,0.07)';
    g.fillRect(arrX(V, V.loop.start), 0, arrX(V, V.loop.end) - arrX(V, V.loop.start), H);
  }
  if (row.drop) {
    g.fillStyle = 'rgba(255,211,77,0.10)';
    g.fillRect(0, 0, w, H);
  }
  g.strokeStyle = 'rgba(0,0,0,0.6)';
  g.beginPath();
  g.moveTo(0, H - 0.5);
  g.lineTo(w, H - 0.5);
  g.stroke();
  (row.items || []).forEach((c) => arrDrawClip(g, V, w, H, row, c));
  if (row.take) arrDrawTake(g, V, w, H, row.take);
  if (row.inRange && V.range) {
    const x0 = arrX(V, V.range.a);
    const x1 = arrX(V, V.range.b);
    g.fillStyle = 'rgba(255,211,77,0.18)';
    g.fillRect(x0, 0, x1 - x0, H);
    g.strokeStyle = '#ffd34d';
    g.strokeRect(Math.round(x0) + 0.5, 0.5, Math.max(1, x1 - x0 - 1), H - 1);
  }
  const xp = Math.round(arrX(V, V.playTick)) + 0.5;
  g.strokeStyle = '#eefdff';
  g.beginPath();
  g.moveTo(xp, 0);
  g.lineTo(xp, H);
  g.stroke();
}

function arrDrawClip(g, V, w, H, row, c) {
  const it = c.it;
  const x0 = arrX(V, it.start);
  const x1 = arrX(V, it.start + it.length);
  if (x1 < 0 || x0 > w) return;
  const top = 3;
  const h = H - 6;
  const head = 14;
  const col = c.color || row.color;
  g.globalAlpha = row.dim || c.mute ? 0.4 : c.ghost ? 0.55 : 1;
  g.fillStyle = col + '55';
  g.fillRect(x0, top, x1 - x0, h);
  g.fillStyle = col;
  g.fillRect(x0, top, x1 - x0, head);
  g.save();
  g.beginPath();
  g.rect(x0, top, x1 - x0, h);
  g.clip();
  const bodyTop = top + head + 2;
  const bodyH = h - head - 4;
  if (it.kind === 'midi' && c.mini && c.mini.notes.length) {
    const m = c.mini;
    const span = Math.max(12, m.hi - m.lo + 1);
    const nh = Math.max(1.5, bodyH / span);
    g.fillStyle = '#0d1116';
    arrSegments(it, m, it.length + it.offset).forEach((s) => {
      const a = Math.max(s.u0, it.offset);
      const b = Math.min(s.u1, it.offset + it.length);
      if (b <= a) return;
      const sx0 = arrX(V, it.start + a - it.offset);
      const sx1 = arrX(V, it.start + b - it.offset);
      if (sx1 < 0 || sx0 > w) return;
      if (s.u0 > it.offset + 1) {
        g.fillStyle = 'rgba(0,0,0,0.35)';
        g.fillRect(Math.round(sx0), bodyTop, 1, bodyH);
        g.fillStyle = '#0d1116';
      }
      const n = m.notes;
      for (let i = 0; i < n.length; i += 4) {
        if (n[i + 3]) continue;
        const ns = n[i] - s.c0 + s.u0;
        const ne = ns + n[i + 1];
        if (ne <= a || ns >= b) continue;
        const nx = arrX(V, it.start + Math.max(ns, a) - it.offset);
        const nx1 = arrX(V, it.start + Math.min(ne, b) - it.offset);
        g.fillRect(nx, bodyTop + (m.hi - n[i + 2]) * (bodyH - nh) / Math.max(1, span - 1), Math.max(1, nx1 - nx - 0.5), nh);
      }
    });
  } else if (it.kind === 'audio' && c.audio && c.audio.pk) {
    const A = c.audio;
    g.strokeStyle = '#0d1116';
    g.beginPath();
    const mid = bodyTop + bodyH / 2;
    for (let x = Math.max(0, Math.floor(x0)); x < Math.min(w, x1); x++) {
      let local = arrT(V, x) - it.start + it.offset;
      if (it.looped && A.srcTicks > 0) local %= A.srcTicks;
      let f = A.srcTicks > 0 ? local / A.srcTicks : 2;
      if (f < 0 || f >= 1) continue;
      if (A.reverse) f = 1 - f;
      const v = A.pk[Math.floor(f * A.pk.length)] || 0;
      g.moveTo(x + 0.5, mid - v * (bodyH / 2));
      g.lineTo(x + 0.5, mid + v * (bodyH / 2) + 1);
    }
    g.stroke();
  }
  g.fillStyle = '#0d1116';
  g.font = '11px sans-serif';
  g.fillText((c.mute ? '◌ ' : '') + (it.looped || (c.mini && c.mini.loopOn) ? '⟲ ' : '') + (c.name || ''), Math.max(x0, 0) + 4, top + 11);
  g.restore();
  g.lineWidth = c.sel ? 2 : 1;
  g.strokeStyle = c.sel ? '#eefdff' : col;
  g.strokeRect(x0 + 0.5, top + 0.5, Math.max(1, x1 - x0 - 1), h - 1);
  if (c.sel) {
    g.fillStyle = '#eefdff';
    g.fillRect(x0, top + h / 2 - 10, 4, 20);
    g.fillRect(x1 - 4, top + h / 2 - 10, 4, 20);
  }
  g.lineWidth = 1;
  g.globalAlpha = 1;
}

// The growing take: { start, end, notes [start, len, pitch, ...] absolute ticks }
function arrDrawTake(g, V, w, H, tk) {
  const x0 = arrX(V, tk.start);
  const x1 = Math.max(x0 + 2, arrX(V, tk.end));
  if (x1 < 0 || x0 > w) return;
  const top = 3;
  const h = H - 6;
  g.fillStyle = 'rgba(224,64,64,0.25)';
  g.fillRect(x0, top, x1 - x0, h);
  g.strokeStyle = '#e04040';
  g.strokeRect(x0 + 0.5, top + 0.5, x1 - x0 - 1, h - 1);
  const n = tk.notes;
  if (!n || !n.length) return;
  let lo = 127;
  let hi = 0;
  for (let i = 0; i < n.length; i += 3) {
    lo = Math.min(lo, n[i + 2]);
    hi = Math.max(hi, n[i + 2]);
  }
  const span = Math.max(12, hi - lo + 1);
  const nh = Math.max(2, (h - 8) / span);
  g.fillStyle = '#ffb4b4';
  for (let i = 0; i < n.length; i += 3) g.fillRect(arrX(V, n[i]), top + 4 + (hi - n[i + 2]) * nh, Math.max(2, arrX(V, n[i] + n[i + 1]) - arrX(V, n[i])), nh - 1);
}

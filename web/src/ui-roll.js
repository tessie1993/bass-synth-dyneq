// Piano roll placeholder: replaced by the full editor module.
export function mountRoll(host, ctx, { track, clipId } = {}) {
  const el = document.createElement('div');
  el.className = 'detail-empty';
  el.textContent = 'PIANO ROLL';
  if (host) host.appendChild(el);
  return {
    destroy() { el.remove(); },
    refresh() {},
    setClip(t, c) { track = t; clipId = c; },
    setHeight(px) {},
  };
}

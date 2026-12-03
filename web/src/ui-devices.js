// Device chain placeholder: replaced by the full device chain module.
export function mountDeviceChain(host, ctx, { track } = {}) {
  const el = document.createElement('div');
  el.className = 'detail-empty';
  el.textContent = 'DEVICES';
  if (host) host.appendChild(el);
  return {
    destroy() { el.remove(); },
    refresh() {},
    setTrack(t) { track = t; },
    setHeight(px) {},
  };
}

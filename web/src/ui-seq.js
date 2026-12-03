// PLAY page: the piano roll bound to the clip under the playhead (or the chosen clip) of the selected MIDI track.
import { mountRoll } from './ui-roll.js';
import { makeRollApi } from './daw-roll-api.js';

// Chosen clip from the arrangement: { track, clipId }; other bindings only open the page.
let _seqBindFn = null;
export function seqBindClip(binding) {
  if (_seqBindFn) _seqBindFn(binding);
}

// Pad names now come from the engine's DRUM KIT read-back inside the roll.
export function seqSetRollPads() {}

export function mountSeqUi(parent, engine) {
  const api = makeRollApi(engine);
  const root = document.createElement('section');
  root.className = 's2-panel sq-root sq-play';
  root.dataset.section = 'seq';
  root.style.cssText = 'position:relative;z-index:1;display:flex;flex-direction:column;height:calc(100dvh - 190px);min-height:320px;padding:0;overflow:hidden;background:var(--bg-deep,#1b2025)';
  parent.appendChild(root);

  let pinned = null;
  let cur = { track: -1, clipId: -1 };
  const ctx = {
    engine,
    getSelTrack: () => cur.track,
    getSelClip: () => (cur.clipId >= 0 ? { track: cur.track, clipId: cur.clipId, placementId: -1 } : null),
    getPlayheadBeats: () => api.transport().tick / 960,
    tracks: () => [],
    refresh() {},
    toast() {},
  };
  const roll = mountRoll(root, ctx, { track: 0, clipId: -1 });
  cur = { track: 0, clipId: -1 };

  const midiTrack = (t) => {
    const k = api.trackKind(t);
    return k === 0 || k === 3;
  };

  // Clip of `track` under the playhead, else the next one after it, else the first one.
  async function clipFor(track) {
    const pls = (await api.placements(track)).filter((p) => p.kind === 0).sort((a, b) => a.start - b.start);
    if (!pls.length) return -1;
    const tick = api.transport().tick;
    const at = pls.find((p) => tick >= p.start && tick < p.start + p.length) || pls.find((p) => p.start >= tick) || pls[0];
    return at.clip;
  }

  let busy = false;
  async function rebind() {
    if (busy) return;
    busy = true;
    try {
      let track = api.selectedTrack();
      if (!(track >= 0) || !midiTrack(track)) track = 0;
      if (pinned && pinned.track !== track) pinned = null;
      let clipId = pinned ? pinned.clipId : await clipFor(track);
      if (pinned && !(await api.clipInfo(pinned.clipId))) {
        pinned = null;
        clipId = await clipFor(track);
      }
      if (track !== cur.track || clipId !== cur.clipId) {
        cur = { track, clipId };
        roll.setClip(track, clipId);
      }
    } finally {
      busy = false;
    }
  }

  _seqBindFn = (b) => {
    if (b && b.clipId != null && b.clipId >= 0) {
      pinned = { track: b.track | 0, clipId: b.clipId };
      rebind();
    }
  };

  rebind();
  let lastPoll = 0;
  return {
    el: root,
    roll,
    syncAll: () => roll.refresh(),
    // Called with every telemetry frame: rebinding is checked a few times a second while the page shows.
    renderFrame() {
      const now = performance.now();
      if (now - lastPoll < 400 || root.offsetParent === null) return;
      lastPoll = now;
      rebind();
    },
    showMode() {},
    exportMidi: () => (cur.clipId >= 0 ? (roll.exportMidi(), true) : false),
    getState: () => null,
  };
}

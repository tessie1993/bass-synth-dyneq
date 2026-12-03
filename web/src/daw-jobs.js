// Offline render jobs (bounce, freeze) stepped a little per animation frame so live audio keeps
// running, with a progress bar and cancel. `raw` sends engine calls; `commit` sends the final take
// (pass the history-aware sender so it becomes an undo step).
export const JOB_KIND = { bounce: 0, freeze: 1 };

const JOB_MIN_FRAMES = 256;
const JOB_MAX_FRAMES = 16384;

function jobBar(label, onCancel) {
  const box = document.createElement('div');
  box.className = 'daw-job';
  box.style.cssText =
    'position:fixed;left:50%;bottom:16px;transform:translateX(-50%);z-index:9999;display:flex;align-items:center;gap:8px;' +
    'padding:8px 12px;border-radius:8px;background:rgba(20,20,24,0.94);color:#eee;font:12px sans-serif;box-shadow:0 2px 10px rgba(0,0,0,0.5)';
  const name = document.createElement('span');
  name.textContent = label;
  const bar = document.createElement('progress');
  bar.max = 1;
  bar.value = 0;
  bar.style.width = '140px';
  const stop = document.createElement('button');
  stop.type = 'button';
  stop.textContent = 'CANCEL';
  stop.addEventListener('click', onCancel);
  box.append(name, bar, stop);
  document.body.appendChild(box);
  return { set: (p) => (bar.value = Math.max(0, Math.min(1, p))), close: () => box.remove() };
}

// Resolves to { value, cancelled }: value is the bounce sample id, or -1 when refused or cancelled.
export async function jobRun(raw, commit, { kind, track, start = 0, end = 0, tail = 0, label = 'Rendering' }) {
  const v = (r) => (r && typeof r.value === 'number' ? r.value : -1);
  const id = v(await raw('session_job_start', [kind, track, start, end, tail]));
  if (id <= 0) return { value: -1, cancelled: false };
  let cancelled = false;
  const ui = jobBar(label, () => (cancelled = true));
  let budget = 2048;
  try {
    for (;;) {
      if (cancelled) {
        await raw('session_job_cancel', [id]);
        return { value: -1, cancelled: true };
      }
      const t0 = performance.now();
      const p = v(await raw('session_job_step', [id, budget]));
      const dt = performance.now() - t0;
      if (p < 0) return { value: -1, cancelled: false };
      ui.set(p);
      if (p >= 1) break;
      if (dt > 12) budget = Math.max(JOB_MIN_FRAMES, budget >> 1);
      else if (dt < 4) budget = Math.min(JOB_MAX_FRAMES, budget << 1);
      await new Promise((r) => requestAnimationFrame(r));
    }
    return { value: v(await commit('session_job_take', [id])), cancelled: false };
  } finally {
    ui.close();
  }
}

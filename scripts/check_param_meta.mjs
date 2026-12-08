#!/usr/bin/env node
// Checks PARAM_META, as web/src/params.js builds it from the engine's exported table (engine_table_ptr), against
// the release wasm engine: each default must equal the value after engine_init_patch, min and max must read back
// unchanged, and out-of-range sets must clamp into [min, max]. Usage: node scripts/check_param_meta.mjs [--build] [path/to/bass_synth_wasm.wasm]
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const build = args.includes('--build');
const wasmPath = args.find((a) => !a.startsWith('--')) || join(root, 'target/wasm32-unknown-unknown/release/bass_synth_wasm.wasm');
if (build || !existsSync(wasmPath)) {
  const r = spawnSync('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'bass-synth-wasm'], { cwd: root, stdio: 'inherit' });
  if (r.status !== 0) process.exit(r.status || 1);
}

const asModule = (name) => 'data:text/javascript,' + encodeURIComponent(readFileSync(join(root, 'web/src', name), 'utf8'));
const src = readFileSync(join(root, 'web/src/params.js'), 'utf8').replace("'./ui-theme.js'", JSON.stringify(asModule('ui-theme.js')));
const { PARAM_META, installEngineTables } = await import('data:text/javascript,' + encodeURIComponent(src));
const { instance } = await WebAssembly.instantiate(readFileSync(wasmPath), {});
const ex = instance.exports;
installEngineTables(ex);
if (Object.keys(PARAM_META).length < 2000) {
  console.log(`engine table has ${Object.keys(PARAM_META).length} params`);
  process.exit(1);
}

const ids = Object.keys(PARAM_META).map(Number).sort((a, b) => a - b);
const span = (a, b) => Array.from({ length: b - a + 1 }, (_, i) => a + i);
const named = (re) => ids.filter((id) => re.test(PARAM_META[id].name));
// [ids, check kinds, reason]
const ALLOW = [
  [span(1600, 1663), ['default'], 'step clip holds the factory bassline; Reset clears a step'],
  [named(/^Matrix \d+ Dest$/), ['max'], 'destination is an id; ids without a destination read back as 0'],
  [named(/^OSC [ABC] (Pack Wavetable|Sample Pack Item)$/), ['wider'], 'pack item ids have no upper clamp'],
  [named(/^LFO \d+ Bus \d$/), ['min', 'max', 'wider'], 'LFO point busses are matrix destinations only and hold no value'],
];
const allowed = (id, kind) => ALLOW.some(([list, kinds]) => kinds.includes(kind) && list.includes(id));

const init = ex.engine_create(48000);
ex.engine_init_patch(init);
const work = ex.engine_create(48000);
ex.engine_init_patch(work);
const probe = (id, v) => {
  const was = ex.engine_get_param(work, id);
  ex.engine_set_param(work, id, v);
  const r = ex.engine_get_param(work, id);
  ex.engine_set_param(work, id, was);
  return r;
};

const bad = [];
let skipped = 0;
for (const id of ids) {
  const m = PARAM_META[id];
  const tol = Math.max(1e-3, (m.step || 0) / 2);
  const near = (a, b, t) => Math.abs(a - b) <= Math.max(t, Math.abs(b) * 1e-5);
  const w = Math.max(1, m.max - m.min);
  const checks = [
    ['default', near(ex.engine_get_param(init, id), m.default, 1e-4), () => `default ${m.default}, engine ${ex.engine_get_param(init, id)}`],
    ['min', near(probe(id, m.min), m.min, tol), () => `set min ${m.min} reads ${probe(id, m.min)}`],
    ['max', near(probe(id, m.max), m.max, tol), () => `set max ${m.max} reads ${probe(id, m.max)}`],
    ['wider', probe(id, m.min - w) >= m.min - tol && probe(id, m.max + w) <= m.max + tol,
      () => `range [${m.min}, ${m.max}], engine accepts ${probe(id, m.min - w)}..${probe(id, m.max + w)}`],
  ];
  for (const [kind, ok, msg] of checks) {
    if (ok) continue;
    if (allowed(id, kind)) skipped++;
    else bad.push(`${id} ${m.name}: ${msg()}`);
  }
}
ex.engine_destroy(init);
ex.engine_destroy(work);

for (const b of bad) console.log(b);
console.log(`${ids.length} params, ${bad.length} mismatches, ${skipped} allowlisted`);
process.exit(bad.length ? 1 : 0);

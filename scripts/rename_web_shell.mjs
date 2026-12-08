// Renames JS identifiers that name a web shell thing "engine" (only Rust is the engine). Idempotent: re-run after merges.
// Only identifier tokens in code change; strings and comments are left alone (wasm export names such as
// 'engine_set_param' are Rust names). Usage: node scripts/rename_web_shell.mjs [--check] [--force]
import { existsSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { tokenize } from './js_tokens.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const SELF = fileURLToPath(import.meta.url)
const CHECK = process.argv.includes('--check')
const FORCE = process.argv.includes('--force')

const OLD_FILE = 'web/src/audio-engine.js'
const NEW_FILE = 'web/src/web-audio.js'
const IDENTS = {
  'engine': 'host',
  'BassSynthAudioEngine': 'WebAudioHost',
  'engineIds': 'rustIds',
  'engineLabels': 'rustLabels',
  'engineLayout': 'rustLayout',
  'installEngineTables': 'installRustTables',
  'ciEngine': 'ciHost',
  'ENGINE_MAX_SAMPLES': 'RUST_MAX_SAMPLES',
}
const WASM_EXPORT = /^engine_[a-z0-9_]+$/
const PY_IDENTS = { 'ENGINE_MAX_SAMPLES': 'RUST_MAX_SAMPLES' }

const listJs = (dir) =>
  existsSync(join(ROOT, dir))
    ? readdirSync(join(ROOT, dir)).filter((f) => /\.(m?js)$/.test(f)).map((f) => join(ROOT, dir, f))
    : []

function moveFile() {
  const from = join(ROOT, OLD_FILE)
  const to = join(ROOT, NEW_FILE)
  if (!existsSync(from)) return
  if (existsSync(to)) throw new Error(`both ${OLD_FILE} and ${NEW_FILE} exist; merge them by hand`)
  const r = spawnSync('git', ['mv', OLD_FILE, NEW_FILE], { cwd: ROOT, encoding: 'utf8' })
  if (r.status !== 0) renameSync(from, to)
  console.log(`moved ${OLD_FILE} -> ${NEW_FILE}`)
}

const counts = {}
const unmapped = []
const collisions = []
const pending = []

function renameJs(path) {
  const src = readFileSync(path, 'utf8')
  const toks = tokenize(src)
  if (toks.map((t) => t.v).join('') !== src) throw new Error(`${path}: tokenizer did not round-trip`)
  const rel = relative(ROOT, path)
  const lineOf = (k) => toks.slice(0, k).reduce((n, t) => n + (t.v.match(/\n/g) || []).length, 1)
  const usesOldName = toks.some((t) => t.t === 'id' && t.v === 'engine')
  toks.forEach((t, k) => {
    if (t.t === 'id' && t.v === 'host' && usesOldName) {
      const before = toks.slice(0, k).filter((x) => x.t !== 'ws' && x.t !== 'com')
      const p = before[before.length - 1]
      if (!(p && p.v === '.')) collisions.push(`${rel}:${lineOf(k)}`)
    }
  })
  for (const t of toks) {
    if (t.t === 'id') {
      if (Object.hasOwn(IDENTS, t.v)) {
        counts[t.v] = (counts[t.v] || 0) + 1
        t.v = IDENTS[t.v]
      } else if (/engine/i.test(t.v) && !WASM_EXPORT.test(t.v)) {
        unmapped.push(`${rel}: ${t.v}`)
      }
    } else if (t.t === 'str' || t.t === 'tpl') {
      t.v = t.v.replaceAll('audio-engine.js', 'web-audio.js')
    }
  }
  const out = toks.map((t) => t.v).join('')
  if (out !== src) pending.push([path, out])
}

function renameText(path, idents) {
  const src = readFileSync(path, 'utf8')
  let out = src.replaceAll('audio-engine.js', 'web-audio.js')
  for (const [from, to] of Object.entries(idents)) {
    out = out.replace(new RegExp(`\\b${from}\\b`, 'g'), () => {
      counts[from] = (counts[from] || 0) + 1
      return to
    })
  }
  if (out !== src) pending.push([path, out])
}

function walk(dir, pred, acc = []) {
  const abs = join(ROOT, dir)
  if (!existsSync(abs)) return acc
  for (const e of readdirSync(abs, { withFileTypes: true })) {
    if (['node_modules', 'build', '.gradle', 'target'].includes(e.name)) continue
    const rel = join(dir, e.name)
    if (e.isDirectory()) walk(rel, pred, acc)
    else if (pred(e.name)) acc.push(join(ROOT, rel))
  }
  return acc
}

function main() {
  const jsFiles = [...listJs('web/src'), ...listJs('web'), ...listJs('scripts')].filter((p) => p !== SELF)
  for (const p of jsFiles) renameJs(p)
  for (const p of walk('scripts', (n) => n.endsWith('.py'))) renameText(p, PY_IDENTS)
  const textFiles = [
    ...walk('.github', (n) => /\.ya?ml$/.test(n)),
    ...walk('android', (n) => /\.(kts?|java|gradle|xml|json)$/.test(n)),
    ...walk('web', (n) => /\.(html|css|json)$/.test(n)),
  ]
  for (const p of textFiles) renameText(p, {})

  for (const [k, n] of Object.entries(counts)) console.log(`  ${k} -> ${IDENTS[k]}: ${n}`)
  const blocked = (collisions.length && !FORCE) || unmapped.length
  const moving = existsSync(join(ROOT, OLD_FILE))
  for (const [p] of pending) console.log(`  ${relative(ROOT, p)}`)
  if (moving) console.log(`  ${OLD_FILE} -> ${NEW_FILE}`)
  if (!CHECK && !blocked) {
    for (const [p, out] of pending) writeFileSync(p, out)
    if (moving) moveFile()
  }
  console.log(`${pending.length} files ${CHECK || blocked ? 'to change' : 'changed'}${blocked ? ' (nothing written)' : ''}`)
  if (collisions.length) {
    console.error(`existing \`host\` bindings in files that also use \`engine\` (rename them first, or --force):`)
    for (const c of collisions) console.error(`  ${c}`)
  }
  if (unmapped.length) {
    console.error('identifiers containing "engine" with no mapping (add one to IDENTS):')
    for (const u of [...new Set(unmapped)]) console.error(`  ${u}`)
  }
  process.exit(blocked ? 1 : 0)
}

if (resolve(process.argv[1] || '') === SELF) main()

// Renames JS identifiers that name a web shell thing "engine" (only Rust is the engine). Idempotent: re-run after merges.
// Only identifier tokens in code change; strings and comments are left alone (wasm export names such as
// 'engine_set_param' are Rust names). Usage: node scripts/rename_web_shell.mjs [--check] [--force]
import { existsSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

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

const KEYWORDS_BEFORE_REGEX = new Set([
  'return', 'typeof', 'case', 'do', 'else', 'in', 'of', 'new', 'delete', 'void', 'throw', 'instanceof', 'yield', 'await',
])

// Splits JS source into tokens { t: 'id'|'str'|'tpl'|'com'|'re'|'num'|'p'|'ws', v }; joining every v gives the source.
export function tokenize(src) {
  const out = []
  const tplDepth = []
  let i = 0
  let prev = null
  const push = (t, v) => {
    out.push({ t, v })
    if (t !== 'ws' && t !== 'com') prev = { t, v }
  }
  const regexAllowed = () => {
    if (!prev) return true
    if (prev.t === 'id') return KEYWORDS_BEFORE_REGEX.has(prev.v)
    if (prev.t === 'p') return !/^[)\]}]$/.test(prev.v)
    return false
  }
  const readTemplate = (start) => {
    let j = start
    while (j < src.length) {
      if (src[j] === '\\') { j += 2; continue }
      if (src[j] === '`') return { end: j + 1, open: false }
      if (src[j] === '$' && src[j + 1] === '{') return { end: j + 2, open: true }
      j++
    }
    throw new Error('unterminated template literal')
  }
  while (i < src.length) {
    const c = src[i]
    const d = src[i + 1]
    if (/\s/.test(c)) {
      let j = i
      while (j < src.length && /\s/.test(src[j])) j++
      push('ws', src.slice(i, j)); i = j; continue
    }
    if (c === '/' && d === '/') {
      let j = src.indexOf('\n', i)
      if (j < 0) j = src.length
      push('com', src.slice(i, j)); i = j; continue
    }
    if (c === '/' && d === '*') {
      const j = src.indexOf('*/', i + 2)
      if (j < 0) throw new Error('unterminated comment')
      push('com', src.slice(i, j + 2)); i = j + 2; continue
    }
    if (c === '"' || c === "'") {
      let j = i + 1
      while (j < src.length && src[j] !== c) {
        if (src[j] === '\\') j++
        if (src[j] === '\n') throw new Error('unterminated string')
        j++
      }
      push('str', src.slice(i, j + 1)); i = j + 1; continue
    }
    if (c === '`') {
      const r = readTemplate(i + 1)
      push('tpl', src.slice(i, r.end)); i = r.end
      if (r.open) tplDepth.push(0)
      continue
    }
    if (c === '}' && tplDepth.length && tplDepth[tplDepth.length - 1] === 0) {
      tplDepth.pop()
      const r = readTemplate(i + 1)
      push('tpl', src.slice(i, r.end)); i = r.end
      if (r.open) tplDepth.push(0)
      continue
    }
    if (c === '/' && regexAllowed()) {
      let j = i + 1
      let cls = false
      while (j < src.length) {
        const ch = src[j]
        if (ch === '\\') { j += 2; continue }
        if (ch === '\n') throw new Error('unterminated regex')
        if (ch === '[') cls = true
        else if (ch === ']') cls = false
        else if (ch === '/' && !cls) break
        j++
      }
      j++
      while (j < src.length && /[A-Za-z]/.test(src[j])) j++
      push('re', src.slice(i, j)); i = j; continue
    }
    if (/[A-Za-z_$]/.test(c)) {
      let j = i
      while (j < src.length && /[\w$]/.test(src[j])) j++
      push('id', src.slice(i, j)); i = j; continue
    }
    if (/[0-9]/.test(c) || (c === '.' && /[0-9]/.test(d))) {
      let j = i
      while (j < src.length && (/[\w.]/.test(src[j]) || (/[eE]/.test(src[j - 1]) && /[+-]/.test(src[j]) && !/^0[xX]/.test(src.slice(i, j))))) j++
      push('num', src.slice(i, j)); i = j; continue
    }
    if (tplDepth.length) {
      if (c === '{') tplDepth[tplDepth.length - 1]++
      else if (c === '}') tplDepth[tplDepth.length - 1]--
    }
    push('p', c); i++
  }
  return out
}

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

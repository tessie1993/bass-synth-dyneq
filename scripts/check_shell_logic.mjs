// Fails when web/src gains logic that belongs in Rust: Math functions, `**`, parseFloat / toFixed and numeric
// literals in arithmetic (other than 0, 1, -1, 2, 0.5). Counts per file and token are held to
// scripts/shell_logic_baseline.json; they may only go down.
// Usage: node scripts/check_shell_logic.mjs [--lower | --init]
//   --lower  rewrite the baseline with counts that went down (never raises one)
//   --init   write the baseline from the current tree, only when it does not exist yet
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { tokenize } from './js_tokens.mjs'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const SRC = join(ROOT, 'web', 'src')
const BASELINE = join(ROOT, 'scripts', 'shell_logic_baseline.json')
const MATH = /^(log|log2|log10|exp|pow|sqrt|sin|cos|tan|atan2|hypot|round|floor|ceil|min|max|abs)$/
const ALLOWED_NUMBERS = new Set([0, 1, 2, 0.5])
const ARITH = new Set(['+', '-', '*', '/', '%'])

function scan(text) {
  const found = {}
  const add = (key, line) => (found[key] ||= []).push(line)
  const code = []
  let line = 1
  for (const t of tokenize(text)) {
    if (t.t !== 'ws' && t.t !== 'com') code.push({ ...t, line })
    line += (t.v.match(/\n/g) || []).length
  }
  const at = (k) => code[k] || { t: 'none', v: '' }
  const isOp = (k, prevSide) => {
    const t = at(k)
    if (t.t !== 'p' || !ARITH.has(t.v)) return false
    const n = at(prevSide ? k - 1 : k + 1)
    if (n.t === 'p' && (t.v === '+' || t.v === '-') && n.v === t.v) return false
    return true
  }
  code.forEach((t, k) => {
    if (t.t === 'id' && t.v === 'Math' && at(k + 1).v === '.' && MATH.test(at(k + 2).v)) add(`Math.${at(k + 2).v}`, t.line)
    if (t.t === 'id' && (t.v === 'parseFloat' || t.v === 'toFixed')) add(t.v, t.line)
    if (t.t === 'p' && t.v === '*' && at(k + 1).t === 'p' && at(k + 1).v === '*' && at(k - 1).v !== '*') add('**', t.line)
    if (t.t === 'num') {
      const value = Number(t.v.replaceAll('_', ''))
      if (ALLOWED_NUMBERS.has(value)) return
      let before = k - 1
      if (at(before).t === 'p' && (at(before).v === '-' || at(before).v === '+') && !['id', 'num', 'str', 'tpl'].includes(at(before - 1).t) && !/[)\]]/.test(at(before - 1).v)) before--
      const prevOp = isOp(before, true) || (at(before).v === '=' && isOp(before - 1, true))
      const nextOp = isOp(k + 1, false)
      if (prevOp || nextOp) add(`num ${Number.isNaN(value) ? t.v : value}`, t.line)
    }
  })
  return found
}

const files = readdirSync(SRC).filter((f) => f.endsWith('.js')).sort()
const current = {}
const lines = {}
for (const f of files) {
  const found = scan(readFileSync(join(SRC, f), 'utf8'))
  const keys = Object.keys(found).sort()
  if (!keys.length) continue
  current[f] = Object.fromEntries(keys.map((key) => [key, found[key].length]))
  lines[f] = found
}
const total = (o) => Object.values(o).reduce((a, b) => a + b, 0)
const write = (data) => writeFileSync(BASELINE, JSON.stringify(data, null, 2) + '\n')

if (process.argv.includes('--init')) {
  if (existsSync(BASELINE)) {
    console.error('baseline exists; use --lower to lower it')
    process.exit(1)
  }
  write(current)
  for (const f of Object.keys(current)) console.log(`${f}: ${total(current[f])}`)
  process.exit(0)
}

const baseline = JSON.parse(readFileSync(BASELINE, 'utf8'))
const up = []
const down = []
for (const f of new Set([...Object.keys(baseline), ...Object.keys(current)])) {
  const was = baseline[f] || {}
  const now = current[f] || {}
  for (const key of new Set([...Object.keys(was), ...Object.keys(now)])) {
    const a = was[key] || 0
    const b = now[key] || 0
    if (b > a) up.push(`  web/src/${f}: ${key} ${a} -> ${b} (lines ${lines[f][key].join(', ')})`)
    else if (b < a) down.push({ f, key, a, b })
  }
}

if (process.argv.includes('--lower')) {
  const lowered = {}
  for (const f of Object.keys(baseline)) {
    const entries = Object.keys(baseline[f])
      .map((key) => [key, Math.min(baseline[f][key], (current[f] || {})[key] || 0)])
      .filter(([, n]) => n > 0)
    if (entries.length) lowered[f] = Object.fromEntries(entries)
  }
  write(lowered)
  console.log(`baseline lowered by ${down.reduce((s, d) => s + d.a - d.b, 0)}`)
}

if (down.length && !process.argv.includes('--lower')) {
  console.log('Shell logic went down; lower the baseline with `node scripts/check_shell_logic.mjs --lower`:')
  for (const d of down) console.log(`  web/src/${d.f}: ${d.key} ${d.a} -> ${d.b}`)
}
if (up.length) {
  console.error('New logic in the web shell (web/src):')
  for (const u of up) console.error(u)
  console.error('Move it to Rust (crates/) behind a wasm export with a Rust test, and draw what Rust returns.')
  console.error('Do not raise scripts/shell_logic_baseline.json; see CLAUDE.md.')
  process.exit(1)
}
console.log(`${files.length} files, ${total(Object.fromEntries(Object.entries(current).map(([f, o]) => [f, total(o)])))} logic tokens, within baseline`)

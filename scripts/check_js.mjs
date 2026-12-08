import { readFileSync, readdirSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const dir = resolve(dirname(fileURLToPath(import.meta.url)), '..', 'web', 'src')
const files = readdirSync(dir).filter((f) => f.endsWith('.js')).sort()
const src = Object.fromEntries(files.map((f) => [f, readFileSync(join(dir, f), 'utf8')]))
let bad = 0
const fail = (msg) => { bad++; console.error(msg) }

for (const f of files) {
  const r = spawnSync(process.execPath, ['--check', '--input-type=module'], { input: src[f], encoding: 'utf8' })
  if (r.status !== 0) fail(`${f}: syntax error\n${r.stderr.split('\n').slice(0, 6).join('\n')}`)
}

const exportsOf = (text) => {
  const out = new Set()
  for (const m of text.matchAll(/^export\s+(?:async\s+)?(?:function\*?|class|const|let|var)\s+([A-Za-z_$][\w$]*)/gm)) out.add(m[1])
  for (const m of text.matchAll(/^export\s*\{([^}]*)\}/gm)) {
    for (const part of m[1].split(',')) {
      const name = part.trim().split(/\s+as\s+/).pop()
      if (name) out.add(name)
    }
  }
  if (/^export\s+default\b/m.test(text)) out.add('default')
  return out
}
const exported = Object.fromEntries(files.map((f) => [f, exportsOf(src[f])]))

let imports = 0
for (const f of files) {
  for (const m of src[f].matchAll(/^import\s*\{([^}]*)\}\s*from\s*['"]\.\/([^'"]+)['"]/gm)) {
    const target = m[2]
    if (!exported[target]) { fail(`${f}: imports from missing module ./${target}`); continue }
    for (const part of m[1].split(',')) {
      const name = part.trim().split(/\s+as\s+/)[0]
      if (!name) continue
      imports++
      if (!exported[target].has(name)) fail(`${f}: '${name}' is not exported by ./${target}`)
    }
  }
}

console.log(`${files.length} files, ${imports} imported names, ${bad} problems`)
process.exit(bad ? 1 : 0)

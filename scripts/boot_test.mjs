#!/usr/bin/env node
// Browser boot test. Usage: node scripts/boot_test.mjs [site dir, default docs]
import { createServer } from 'node:http'
import { readFile } from 'node:fs/promises'
import { existsSync } from 'node:fs'
import { dirname, extname, join, normalize, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const site = resolve(process.argv[2] || join(root, 'docs'))
if (!existsSync(join(site, 'index.html'))) {
  console.error(`boot test: ${join(site, 'index.html')} not found, build the page first`)
  process.exit(2)
}

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.wav': 'audio/wav',
  '.md': 'text/plain; charset=utf-8',
}
const READY_MS = 90000
const AUDIO_MS = 60000
const STEP_MS = 15000
const VIEWS = [
  { name: 'desktop 1440x900', viewport: { width: 1440, height: 900 } },
  { name: 'phone 390x844', viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 3 },
]

const server = createServer(async (req, res) => {
  try {
    const path = decodeURIComponent(new URL(req.url, 'http://x').pathname)
    if (path === '/favicon.ico') {
      res.writeHead(204)
      res.end()
      return
    }
    const file = normalize(join(site, path.endsWith('/') ? path + 'index.html' : path))
    if (file !== site && !file.startsWith(site + sep)) throw new Error('outside')
    const body = await readFile(file)
    res.writeHead(200, { 'Content-Type': MIME[extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-store' })
    res.end(body)
  } catch (_) {
    res.writeHead(404, { 'Content-Type': 'text/plain' })
    res.end('not found')
  }
})
await new Promise((ok) => server.listen(0, '127.0.0.1', ok))
const url = `http://127.0.0.1:${server.address().port}/`

async function runView(browser, view) {
  const log = []
  const problems = []
  const { name, ...options } = view
  const context = await browser.newContext(options)
  const page = await context.newPage()
  page.on('console', (m) => {
    log.push(`[console.${m.type()}] ${m.text()}`)
    if (m.type() === 'error') problems.push(`console error: ${m.text()}`)
  })
  page.on('pageerror', (e) => {
    log.push(`[pageerror] ${e.stack || e.message}`)
    problems.push(`page error: ${e.message}`)
  })
  page.on('requestfailed', (r) => {
    const why = r.failure() ? r.failure().errorText : 'failed'
    log.push(`[requestfailed] ${r.url()} ${why}`)
    problems.push(`request failed: ${r.url()} (${why})`)
  })
  page.on('response', (r) => {
    if (r.status() >= 400) {
      log.push(`[http ${r.status()}] ${r.url()}`)
      problems.push(`http ${r.status()}: ${r.url()}`)
    }
  })

  let step = 'start'
  const check = (cond, msg) => {
    if (!cond) throw new Error(msg)
  }
  const clean = () => check(problems.length === 0, `problems after "${step}": ${problems.join(' | ')}`)
  const status = () => page.evaluate(() => {
    const app = window.__BASS_SYNTH_APP__
    return app ? app.engine.getStatus() : null
  })
  const pill = () => page.evaluate(() => {
    const el = document.querySelector('.kb-oct-badge')
    return el ? el.textContent : '(no status pill)'
  })

  try {
    step = 'load page'
    await page.goto(url, { waitUntil: 'load', timeout: READY_MS })

    step = 'engine ready'
    await page
      .waitForFunction(
        () => {
          const app = window.__BASS_SYNTH_APP__
          return !!(app && app.engine && app.engine.getStatus().ready) || !!document.getElementById('engine-load-error')
        },
        null,
        { timeout: READY_MS }
      )
      .catch(async () => {
        throw new Error(`app never reported ready within ${READY_MS} ms, status pill: "${await pill()}"`)
      })
    const loadError = await page.evaluate(() => {
      const el = document.getElementById('engine-load-error')
      return el ? el.textContent : null
    })
    check(!loadError, `engine failed to load: ${loadError}`)
    clean()

    step = 'move main volume'
    const moved = await page.evaluate(() => {
      const engine = window.__BASS_SYNTH_APP__.engine
      const slider = document.querySelector('input[aria-label="Main Volume"]')
      if (!slider) return { error: 'main volume slider not found' }
      const ids = []
      const off = engine.on('param', (id) => ids.push(id))
      const target = Math.abs(Number(slider.value) - 0.37) < 0.05 ? 0.61 : 0.37
      slider.value = String(target)
      slider.dispatchEvent(new Event('input', { bubbles: true }))
      off()
      if (ids.length !== 1) return { error: `expected one param change from the slider, saw ids [${ids.join(', ')}]` }
      return { id: ids[0], target, value: engine.getParam(ids[0]) }
    })
    check(!moved.error, moved.error)
    check(Math.abs(moved.value - moved.target) < 1e-4, `param ${moved.id} set to ${moved.target} reads back ${moved.value}`)
    clean()

    // The engine answers before any tap: the page was only loaded, no audio has started
    step = 'preset switch before audio'
    const pre = await page.evaluate(async () => {
      const engine = window.__BASS_SYNTH_APP__.engine
      const st = engine.getStatus()
      if (!st.ready || st.running) return { error: `expected a ready engine with audio not started: ${JSON.stringify(st)}` }
      const read = () => {
        const v = []
        for (let id = 0; id < 4000; id++) v.push(engine.getParam(id))
        return v
      }
      const before = read()
      await engine.loadPreset((st.presetIndex || 0) + 1)
      const after = read()
      const now = engine.getStatus()
      return { from: st.presetIndex || 0, to: now.presetIndex, running: now.running, changed: after.filter((v, id) => v !== before[id]).length }
    })
    check(!pre.error, pre.error)
    check(pre.to !== pre.from, `preset index stayed ${pre.from} after loadPreset before audio`)
    check(pre.changed > 0, `no param read differently after switching preset ${pre.from} -> ${pre.to} before audio`)
    check(!pre.running, 'audio started without a tap')
    clean()

    step = 'start audio'
    if (view.hasTouch) await page.touchscreen.tap(3, 3)
    else await page.mouse.click(3, 3)
    await page
      .waitForFunction(
        () => {
          const st = window.__BASS_SYNTH_APP__.engine.getStatus()
          return st.running && st.mode === 'worklet'
        },
        null,
        { timeout: AUDIO_MS }
      )
      .catch(async () => {
        throw new Error(`engine did not reach worklet mode within ${AUDIO_MS} ms: status ${JSON.stringify(await status())}, pill "${await pill()}"`)
      })
    clean()

    step = 'note on / off'
    await page.evaluate(() => window.__BASS_SYNTH_APP__.engine.noteOn(36, 0.9))
    await page.waitForTimeout(400)
    await page.evaluate(() => window.__BASS_SYNTH_APP__.engine.noteOff(36))
    await page.waitForTimeout(300)
    const tele = await page.evaluate(() => {
      const t = window.__BASS_SYNTH_APP__.engine.getTelemetry()
      return { len: t.length, finite: Array.from(t).every((v) => Number.isFinite(v)) }
    })
    check(tele.len > 0 && tele.finite, `telemetry after a note is not finite (length ${tele.len})`)
    const st = await status()
    check(st.running && st.mode === 'worklet', `engine left worklet mode after a note: ${JSON.stringify(st)}`)
    clean()

    step = 'load factory preset'
    const want = await page.evaluate(() => {
      const engine = window.__BASS_SYNTH_APP__.engine
      const sel = document.querySelector('select[aria-label="Preset Selector"]')
      if (!sel) return { error: 'preset selector not found' }
      const now = 'f:' + (engine.getStatus().presetIndex || 0)
      const opt = Array.from(sel.options).find((o) => o.value.startsWith('f:') && o.value !== now)
      if (!opt) return { error: `no second factory preset among ${sel.options.length} options` }
      sel.value = opt.value
      sel.dispatchEvent(new Event('change', { bubbles: true }))
      return { index: Number(opt.value.slice(2)), name: opt.textContent }
    })
    check(!want.error, want.error)
    await page
      .waitForFunction((i) => window.__BASS_SYNTH_APP__.engine.getStatus().presetIndex === i, want.index, { timeout: STEP_MS })
      .catch(async () => {
        throw new Error(`factory preset ${want.index} "${want.name}" did not load: status ${JSON.stringify(await status())}`)
      })
    await page.waitForTimeout(300)
    clean()

    step = 'undo / redo'
    const hist = await page.evaluate(async (id) => {
      const engine = window.__BASS_SYNTH_APP__.engine
      const before = engine.getParam(id)
      const target = before > 0.5 ? 0.25 : 0.75
      engine.setParam(id, target, true)
      const set = engine.getParam(id)
      const undone = await engine.undo()
      const afterUndo = engine.getParam(id)
      const redone = await engine.redo()
      const afterRedo = engine.getParam(id)
      return { before, target, set, undone, afterUndo, redone, afterRedo }
    }, moved.id)
    const near = (a, b) => Math.abs(a - b) < 1e-4
    check(near(hist.set, hist.target), `undo test: param ${moved.id} set to ${hist.target} reads ${hist.set}`)
    check(hist.undone && near(hist.afterUndo, hist.before), `undo did not restore param ${moved.id}: ${JSON.stringify(hist)}`)
    check(hist.redone && near(hist.afterRedo, hist.target), `redo did not reapply param ${moved.id}: ${JSON.stringify(hist)}`)
    await page.waitForTimeout(300)
    clean()

    step = 'export / import patch'
    const trip = await page.evaluate(async () => {
      const engine = window.__BASS_SYNTH_APP__.engine
      const read = () => {
        const v = []
        for (let id = 0; id < 4000; id++) v.push(engine.getParam(id))
        return v
      }
      const saved = read()
      const text = await engine.exportJson()
      await engine.loadPreset((engine.getStatus().presetIndex || 0) + 1)
      const other = read()
      // An oscillator or filter param the two presets disagree on, else any param
      const differs = (id) => other[id] !== saved[id]
      let id = -1
      for (let i = 100; i < 200 && id < 0; i++) if (differs(i)) id = i
      for (let i = 0; i < 4000 && id < 0; i++) if (differs(i)) id = i
      if (id < 0) return { error: 'the next preset changed no param, nothing to compare' }
      await engine.importJson(text)
      return { id, bytes: text.length, saved: saved[id], other: other[id], back: engine.getParam(id) }
    })
    check(!trip.error, trip.error)
    check(near(trip.back, trip.saved), `import did not bring back param ${trip.id}: ${JSON.stringify(trip)}`)
    await page.waitForTimeout(300)
    clean()

    console.log(`ok  ${name}`)
    return true
  } catch (err) {
    console.error(`FAIL ${name} at "${step}": ${err.message}`)
    console.error(`---- page output (${log.length} lines) ----`)
    for (const line of log) console.error(line)
    console.error('---- end of page output ----')
    return false
  } finally {
    await context.close()
  }
}

let failed = 0
const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] })
try {
  for (const view of VIEWS) {
    if (!(await runView(browser, view))) failed++
  }
} finally {
  await browser.close()
  server.close()
}
console.log(failed ? `boot test: ${failed} of ${VIEWS.length} views failed` : `boot test: ${VIEWS.length} views passed`)
process.exit(failed ? 1 : 0)

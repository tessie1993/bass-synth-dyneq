#!/usr/bin/env node
// Phone-layout regression check. Usage: node scripts/mobile_check.js [app.html] [--json out.json] [--strict]
const fs = require('fs');
const path = require('path');
const { chromium } = require('playwright');

const T = {
  maxChromePctPortrait: 30,
  maxOscScreens360: 1.6,
  maxPageOverflow: 0,
  maxCoveredHeads: 0,
  landscapeKeyboardAtTop: true,
  maxConsoleErrors: 0,
};
const TABS = ['osc', 'mix', 'fx', 'matrix', 'global', 'mod', 'seq', 'eq', 'rec'];
const VIEWPORTS = [
  { name: '360x740', width: 360, height: 740, portrait: true },
  { name: '412x915', width: 412, height: 915, portrait: true },
  { name: '740x360', width: 740, height: 360, portrait: false },
];
const MIN_TAP = 44;
const MIN_FONT = 11;
const GRID = 24;
const KEYS_SEL = '.kb-keys-outer';

const args = process.argv.slice(2);
const strict = args.includes('--strict');
const ji = args.indexOf('--json');
const jsonOut = ji >= 0 ? args[ji + 1] : null;
const fileArg = args.find((a, i) => !a.startsWith('--') && i !== ji + 1);
const root = path.resolve(__dirname, '..');
const FILE = fileArg || [path.join(root, 'dist/bass-synth.html'), path.join(root, 'docs/index.html')].find((f) => fs.existsSync(f));
if (!FILE || !fs.existsSync(FILE)) {
  console.error('app html not found');
  process.exit(2);
}

function measure(cfg) {
  const { MIN_TAP, MIN_FONT, GRID, KEYS_SEL } = cfg;
  const vw = innerWidth;
  const vh = innerHeight;
  const vis = (e) => {
    const r = e.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) return false;
    const s = getComputedStyle(e);
    return s.display !== 'none' && s.visibility !== 'hidden' && s.opacity !== '0';
  };
  const desc = (e) => {
    const cls = String(e.className && e.className.baseVal !== undefined ? e.className.baseVal : e.className)
      .split(/\s+/).filter(Boolean).slice(0, 2).join('.');
    const txt = (e.getAttribute('aria-label') || e.textContent || e.title || e.value || '').trim().replace(/\s+/g, ' ').slice(0, 16);
    return e.tagName.toLowerCase() + (cls ? '.' + cls : '') + (txt ? ' "' + txt + '"' : '');
  };
  const all = [...document.body.querySelectorAll('*')];
  const vp = all.filter(vis);
  const union = (iv) => {
    iv.sort((a, b) => a[0] - b[0]);
    let tot = 0, cs = null, ce = null;
    for (const [s, e] of iv) {
      if (cs === null) { cs = s; ce = e; } else if (s <= ce) ce = Math.max(ce, e); else { tot += ce - cs; cs = s; ce = e; }
    }
    return cs === null ? 0 : tot + ce - cs;
  };
  const chromeEls = () => vp.filter((e) => {
    const s = getComputedStyle(e);
    if (s.position !== 'fixed' && s.position !== 'sticky') return false;
    const r = e.getBoundingClientRect();
    if (r.bottom <= 0 || r.top >= vh || r.width <= 0 || r.height <= 0) return false;
    if (s.position === 'sticky') {
      const t = parseFloat(s.top), b = parseFloat(s.bottom);
      const stuckTop = !isNaN(t) && Math.abs(r.top - t) <= 1;
      const stuckBottom = !isNaN(b) && Math.abs(vh - r.bottom - b) <= 1;
      if (!stuckTop && !stuckBottom) return false;
    }
    return true;
  }).filter((e, _, arr) => !arr.some((o) => o !== e && o.contains(e)));
  const chromeInfo = (withHeader) => {
    const els = chromeEls();
    const iv = els.map((e) => { const r = e.getBoundingClientRect(); return [Math.max(0, r.top), Math.min(vh, r.bottom)]; });
    if (withHeader) {
      const h = document.querySelector('#app-header, .app-header');
      if (h && vis(h)) { const r = h.getBoundingClientRect(); iv.push([Math.max(0, r.top), Math.min(vh, r.bottom)]); }
    }
    const px = Math.round(union(iv));
    return { px, pct: +(100 * px / vh).toFixed(1), els: els.map((e) => ({ el: desc(e), pos: getComputedStyle(e).position, h: Math.round(e.getBoundingClientRect().height) })) };
  };
  const maxScroll = () => Math.max(0, document.scrollingElement.scrollHeight - innerHeight);
  const out = {};

  scrollTo(0, 0);
  const docH = document.scrollingElement.scrollHeight;
  out.pageScreens = +(docH / vh).toFixed(2);
  out.chromeTop = chromeInfo(true);
  scrollTo(0, Math.min(600, maxScroll()));
  out.scrolledTo = Math.round(scrollY);
  out.chromeScrolled = chromeInfo(false);
  scrollTo(0, 0);

  const sel = 'button, select, input:not([type=hidden]), a[href], a, [role=button], [role=slider], .knob-widget, .s2-toggle';
  const inter = [...new Set([...document.body.querySelectorAll(sel)].filter(vis))];
  const small = inter.map((e) => { const r = e.getBoundingClientRect(); return { e, w: Math.round(r.width), h: Math.round(r.height) }; })
    .filter((o) => o.w < MIN_TAP || o.h < MIN_TAP);
  out.tap = { total: inter.length, small: small.length, examples: small.slice(0, 15).map((o) => `${desc(o.e)} ${o.w}x${o.h}`) };

  const texts = vp.filter((e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()));
  const tiny = texts.filter((e) => parseFloat(getComputedStyle(e).fontSize) < MIN_FONT);
  out.text = { total: texts.length, small: tiny.length };

  out.pageOverflowPx = Math.max(0, document.scrollingElement.scrollWidth - innerWidth);
  const scrollsX = (e) => {
    for (let n = e.parentElement; n && n !== document.body; n = n.parentElement) {
      const o = getComputedStyle(n).overflowX;
      if (o === 'auto' || o === 'scroll') return true;
    }
    return false;
  };
  const wide = vp.filter((e) => e.getBoundingClientRect().width > vw + 1 && !scrollsX(e));
  out.wideEls = wide.slice(0, 15).map((e) => `${desc(e)} ${Math.round(e.getBoundingClientRect().width)}w`);
  out.wideCount = wide.length;

  const topChromeBottom = () => {
    let b = 0;
    for (const e of chromeEls()) { const r = e.getBoundingClientRect(); if (r.top <= 1 && r.top < vh / 2) b = Math.max(b, r.bottom); }
    return b;
  };
  const heads = [...new Set([...document.body.querySelectorAll('.s2-panel-head, [aria-controls]')].filter(vis))];
  const covered = [];
  for (const h of heads) {
    const card = h.closest('.s2-panel, .sq-root, section') || h.parentElement;
    scrollTo(0, 0);
    card.scrollIntoView({ block: 'start' });
    const cb = topChromeBottom();
    const top = h.getBoundingClientRect().top;
    if (top < cb - 1) covered.push(`${desc(h)} top=${Math.round(top)} chrome=${Math.round(cb)}`);
  }
  scrollTo(0, 0);
  out.heads = { total: heads.length, covered: covered.length, examples: covered.slice(0, 15) };

  const chromeNow = chromeEls();
  let yMin = 0, yMax = vh;
  for (const e of chromeNow) {
    const r = e.getBoundingClientRect();
    if (r.top <= 1 && r.top < vh / 2) yMin = Math.max(yMin, r.bottom);
    else if (r.bottom >= vh - 1 && r.bottom > vh / 2) yMax = Math.min(yMax, r.top);
  }
  let none = 0, total = 0;
  for (let y = yMin + GRID / 2; y < yMax; y += GRID) {
    for (let x = GRID / 2; x < vw; x += GRID) {
      let n = document.elementFromPoint(x, y);
      if (!n) continue;
      total++;
      for (; n && n.nodeType === 1; n = n.parentElement) {
        if (getComputedStyle(n).touchAction === 'none') { none++; break; }
      }
    }
  }
  out.trap = { samples: total, none, pct: total ? +(100 * none / total).toFixed(1) : 0, area: [Math.round(yMin), Math.round(yMax)] };

  const keys = document.querySelector(KEYS_SEL);
  const kbVis = () => {
    if (!keys) return 0;
    const r = keys.getBoundingClientRect();
    return Math.round(Math.max(0, Math.min(r.bottom, vh) - Math.max(r.top, 0)) * (r.right > 0 && r.left < vw ? 1 : 0));
  };
  scrollTo(0, 0);
  const k0 = kbVis();
  scrollTo(0, maxScroll() / 2);
  const kMid = kbVis();
  scrollTo(0, 0);
  out.keyboard = { found: !!keys, atTopPx: k0, atMidPx: kMid, atTop: k0 > 0, atMid: kMid > 0 };
  return out;
}

const pad = (v, n) => String(v).padEnd(n);
const rpad = (v, n) => String(v).padStart(n);

(async () => {
  const t0 = Date.now();
  const html = fs.readFileSync(FILE);
  const browser = await chromium.launch();
  const errors = [];
  const results = {};
  for (const vp of VIEWPORTS) {
    const ctx = await browser.newContext({ viewport: { width: vp.width, height: vp.height }, deviceScaleFactor: 1, hasTouch: true, isMobile: true });
    const page = await ctx.newPage();
    const is404 = (s) => /404|Failed to load resource/.test(s);
    page.on('pageerror', (e) => errors.push(`${vp.name} pageerror: ${e.message}`));
    page.on('console', (m) => { if (m.type() === 'error' && !is404(m.text())) errors.push(`${vp.name} console: ${m.text()}`); });
    await page.route('http://localhost/**', (r) => {
      const u = new URL(r.request().url());
      if (u.pathname === '/' || u.pathname === '/index.html') return r.fulfill({ body: html, contentType: 'text/html' });
      return r.fulfill({ status: 404, body: '' });
    });
    await page.goto('http://localhost/index.html');
    await page.waitForSelector('.app-nav .synth-subtab-btn');
    await page.waitForTimeout(700);
    const rows = {};
    for (const tab of TABS) {
      await page.evaluate((t) => { scrollTo(0, 0); document.querySelector(`.app-nav .synth-subtab-btn[data-tab="${t}"]`).click(); }, tab);
      await page.waitForTimeout(350);
      rows[tab] = await page.evaluate(measure, { MIN_TAP, MIN_FONT, GRID, KEYS_SEL });
    }
    results[vp.name] = rows;
    await ctx.close();
  }
  await browser.close();

  const checks = [];
  const ck = (name, pass, detail) => checks.push({ name, pass, detail });
  const portraits = VIEWPORTS.filter((v) => v.portrait);
  for (const v of portraits) {
    const worst = Math.max(...TABS.map((t) => results[v.name][t].chromeScrolled.pct));
    ck(`fixed chrome scrolled <= ${T.maxChromePctPortrait}% @${v.name}`, worst <= T.maxChromePctPortrait, `worst ${worst}%`);
  }
  const osc = results['360x740'].osc.pageScreens;
  ck(`OSC length <= ${T.maxOscScreens360} screens @360x740`, osc <= T.maxOscScreens360, `${osc}`);
  const ovf = VIEWPORTS.flatMap((v) => TABS.filter((t) => results[v.name][t].pageOverflowPx > T.maxPageOverflow).map((t) => `${v.name}/${t}`));
  ck('no page-level horizontal overflow', ovf.length === 0, ovf.length ? ovf.join(' ') : 'none');
  const cov = VIEWPORTS.reduce((s, v) => s + TABS.reduce((a, t) => a + results[v.name][t].heads.covered, 0), 0);
  ck('no covered card heads', cov <= T.maxCoveredHeads, `${cov} covered`);
  const kbBad = TABS.filter((t) => !results['740x360'][t].keyboard.atTop);
  ck('landscape keyboard visible at scroll 0', kbBad.length === 0, kbBad.length ? 'hidden on ' + kbBad.join(',') : 'all tabs');
  ck('zero console errors', errors.length <= T.maxConsoleErrors, `${errors.length}`);

  for (const vp of VIEWPORTS) {
    console.log(`\n== ${vp.name} (${vp.portrait ? 'portrait' : 'landscape'}) ==`);
    console.log([pad('tab', 7), rpad('chr@0', 10), rpad('chrScr', 10), rpad('pages', 6), rpad('tap<44', 10), rpad('txt<11', 9), rpad('ovfPg', 6), rpad('wide', 5), rpad('hdCov', 6), rpad('trap%', 6), rpad('kb0', 5), rpad('kbMid', 6)].join(' '));
    const tot = { tapS: 0, tapT: 0, txS: 0, txT: 0, cov: 0, wide: 0 };
    for (const tab of TABS) {
      const r = results[vp.name][tab];
      tot.tapS += r.tap.small; tot.tapT += r.tap.total; tot.txS += r.text.small; tot.txT += r.text.total; tot.cov += r.heads.covered; tot.wide += r.wideCount;
      console.log([
        pad(tab, 7), rpad(`${r.chromeTop.px}/${r.chromeTop.pct}%`, 10), rpad(`${r.chromeScrolled.px}/${r.chromeScrolled.pct}%`, 10), rpad(r.pageScreens, 6),
        rpad(`${r.tap.small}/${r.tap.total}`, 10), rpad(`${r.text.small}/${r.text.total}`, 9), rpad(r.pageOverflowPx, 6), rpad(r.wideCount, 5),
        rpad(`${r.heads.covered}/${r.heads.total}`, 6), rpad(r.trap.pct, 6), rpad(r.keyboard.atTop ? 'Y' : 'n', 5), rpad(r.keyboard.atMid ? 'Y' : 'n', 6),
      ].join(' '));
    }
    console.log(`total: tap<44 ${tot.tapS}/${tot.tapT}, text<11 ${tot.txS}/${tot.txT}, covered heads ${tot.cov}, wide els ${tot.wide}`);
  }

  console.log('\n== thresholds ==');
  for (const c of checks) console.log(`${c.pass ? 'PASS' : 'FAIL'}  ${c.name}  (${c.detail})`);
  console.log('\n== errors ==');
  if (errors.length) errors.slice(0, 20).forEach((e) => console.log(e)); else console.log('none');
  const secs = ((Date.now() - t0) / 1000).toFixed(1);
  console.log(`\nfile: ${FILE}\nruntime: ${secs}s`);

  if (jsonOut) fs.writeFileSync(jsonOut, JSON.stringify({ file: FILE, thresholds: T, results, checks, errors, runtimeSec: +secs }, null, 1));
  const failed = checks.some((c) => !c.pass);
  process.exit(strict && failed ? 1 : 0);
})();

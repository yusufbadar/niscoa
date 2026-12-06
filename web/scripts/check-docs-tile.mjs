#!/usr/bin/env node
/**
 * Render check of the FluxLines tile on the docs index (template.ts,
 * index-visual.ts, docs.css), in the installed Google Chrome.
 *
 *   node scripts/check-docs-tile.mjs [--base http://localhost:5180] [--out .hallmark/shots/v5/page-b] [--prefix fix1-]
 *
 * At 1440x900 and 1024x768 it checks three paths:
 *   normal     the tile keeps its 16rem by 14rem box from first paint to
 *              "ready", and nothing on the page shifts
 *   no-webgl   WebGL2 returns null: the island ends as fallback, the tile is
 *              gone and the header is the title alone (no reserved ground)
 *   no-loader  the island loader cannot be fetched: the same collapse
 * At 1023x768 the tile is not shown and no island code loads.
 * It saves a capture of each path and exits 1 if any check fails.
 */
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(name);
  return at === -1 ? fallback : (args[at + 1] ?? fallback);
};
const BASE = option('--base', 'http://localhost:5180').replace(/\/$/, '');
const OUT = resolve(option('--out', join(webRoot, '.hallmark', 'shots', 'v5', 'page-b')));
const PREFIX = option('--prefix', '');

const failures = [];
const expect = (ok, label) => {
  console.log(`  ${ok ? 'ok  ' : 'FAIL'} ${label}`);
  if (!ok) failures.push(label);
};

/** Layout shifts from the very start, and the tile's box at first paint. */
function observe() {
  window.__shifts = [];
  new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) if (!entry.hadRecentInput) window.__shifts.push(entry.value);
  }).observe({ type: 'layout-shift', buffered: true });
  const first = () => {
    const tile = document.querySelector('.docs-index__visual');
    if (!tile) return requestAnimationFrame(first);
    const box = tile.getBoundingClientRect();
    window.__firstTile = { width: box.width, height: box.height, top: box.top };
  };
  requestAnimationFrame(first);
}

function noWebGL() {
  const original = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function getContext(type, ...rest) {
    if (/webgl/i.test(String(type))) return null;
    return original.call(this, type, ...rest);
  };
}

async function settle(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await document.fonts.load('400 16px "Albert Sans Variable"');
  });
}

async function state(page) {
  return page.evaluate(() => {
    const head = document.querySelector('.docs-index__head');
    const title = head.querySelector('.docs-title');
    const tile = head.querySelector('.docs-index__visual');
    const navFirst = document.querySelector('.docs-nav a, .docs-nav li');
    const box = (el) => {
      if (!el || el.getClientRects().length === 0) return null;
      const r = el.getBoundingClientRect();
      return { top: Math.round(r.top), height: Math.round(r.height * 10) / 10, width: Math.round(r.width * 10) / 10 };
    };
    return {
      island: tile?.dataset.island ?? null,
      reason: tile?.dataset.islandReason ?? null,
      headDisplay: getComputedStyle(head).display,
      tileDisplay: tile ? getComputedStyle(tile).display : null,
      head: box(head),
      title: box(title),
      tile: box(tile),
      navFirst: box(navFirst),
      canvas: Boolean(tile?.querySelector('canvas')),
      firstTile: window.__firstTile ?? null,
      shift: Math.round((window.__shifts ?? []).reduce((a, b) => a + b, 0) * 10000) / 10000,
      islandScripts: performance.getEntriesByType('resource').filter((e) => /\/src\/landing\/islands|\/assets\/(?:islands|flux-lines|react)-|flux|react-dom/i.test(e.name)).length,
    };
  });
}

async function run(browser, { width, height, path: mode }) {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.setViewport({ width, height, deviceScaleFactor: 1 });
  await page.evaluateOnNewDocument(observe);
  if (mode === 'no-webgl') await page.evaluateOnNewDocument(noWebGL);
  if (mode === 'no-loader') {
    await page.setRequestInterception(true);
    page.on('request', (request) => {
      // The loader module: its source path in dev, its chunk in a build.
      if (/^\/(?:src\/landing\/islands\.ts|assets\/islands-[\w-]+\.js)$/.test(new URL(request.url()).pathname)) void request.abort();
      else void request.continue();
    });
  }
  await page.goto(`${BASE}/docs/`, { waitUntil: 'networkidle0', timeout: 60000 });
  await settle(page);
  const wide = width >= 1024;
  if (wide) {
    const want = mode === 'normal' ? 'ready' : 'fallback';
    await page.waitForFunction((w) => document.querySelector('.docs-index__visual')?.dataset.island === w, { timeout: 30000 }, want);
    await new Promise((done) => setTimeout(done, mode === 'normal' ? 1200 : 300));
  } else {
    await new Promise((done) => setTimeout(done, 800));
  }
  const s = await state(page);
  console.log(`${width}x${height} ${mode}: ${JSON.stringify(s)}`);
  if (!wide) {
    expect(s.tileDisplay === 'none' && s.headDisplay === 'block', `${width}: tile hidden, header is the title`);
    expect(s.islandScripts === 0 && s.island === null, `${width}: no island code loaded`);
  } else if (mode === 'normal') {
    expect(s.headDisplay === 'grid' && s.tile?.width === 256 && s.tile?.height === 224, `${width} normal: tile 256x224 in the grid`);
    expect(s.firstTile?.width === 256 && s.firstTile?.height === 224 && Math.round(s.firstTile.top) === s.tile?.top, `${width} normal: same box at first paint`);
    expect(s.canvas, `${width} normal: canvas mounted`);
    expect(s.shift === 0, `${width} normal: no layout shift (${s.shift})`);
  } else {
    expect(s.tileDisplay === 'none' && s.tile === null, `${width} ${mode}: tile gone (${s.reason})`);
    expect(s.headDisplay === 'block' && Math.abs(s.head.height - s.title.height) < 1, `${width} ${mode}: header is the title alone (${s.head?.height} vs ${s.title?.height})`);
  }
  if (width === 1440 || mode !== 'normal') {
    const file = join(OUT, `${PREFIX}docs-${width}${mode === 'normal' ? '' : `-${mode}`}.png`);
    await page.screenshot({ path: file });
    console.log(`  saved ${file}`);
  }
  for (const error of errors) console.log(`  page error: ${error}`);
  await page.close();
}

await mkdir(OUT, { recursive: true });
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  protocolTimeout: 120000,
  args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--hide-scrollbars'],
});
try {
  {
    const page = await browser.newPage();
    const renderer = await page.evaluate(() => {
      const gl = document.createElement('canvas').getContext('webgl2');
      if (!gl) return 'no WebGL2';
      const info = gl.getExtension('WEBGL_debug_renderer_info');
      return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    });
    console.log(`webgl renderer: ${renderer}`);
    await page.close();
  }
  for (const [width, height] of [[1440, 900], [1024, 768]]) {
    for (const mode of ['normal', 'no-webgl', 'no-loader']) await run(browser, { width, height, path: mode });
  }
  await run(browser, { width: 1023, height: 768, path: 'normal' });
} finally {
  await browser.close();
}
console.log(failures.length ? `\n${failures.length} failed` : '\nall passed');
process.exit(failures.length ? 1 : 0);

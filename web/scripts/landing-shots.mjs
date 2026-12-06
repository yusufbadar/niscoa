#!/usr/bin/env node
/**
 * Captures of the landing page, one PNG per viewport and per section, in the
 * installed Google Chrome (puppeteer-core). Also reports console errors.
 *
 *   node scripts/landing-shots.mjs                       every section and the full page
 *   node scripts/landing-shots.mjs --only hero --frames 3   three frames of the hero, 2 s apart
 *   node scripts/landing-shots.mjs --reduced-motion
 *
 * Options:
 *   --url <url>          default http://localhost:5180/
 *   --only <names>       comma-separated section names (see SECTIONS), or "full"
 *   --viewports <list>   default 1440x900,1024x768,390x844@2
 *   --frames <n>         captures per section, 2 s apart (default 1)
 *   --reduced-motion     emulate prefers-reduced-motion: reduce
 *   --tag <text>         added to file names
 *   --chrome-arg <flag>  extra Chrome flag, repeatable
 *   --out <dir>          output folder, relative to web/ (default .hallmark/shots/v4/page)
 *
 * Files go to the output folder as landing-<section>-<viewport>[-<tag>][-f<n>].png.
 * Before a section is captured it is scrolled into view, the fonts are loaded,
 * and every island in view has left "pending" (up to 10 s) plus 2.5 s for intros
 * (--wait <ms> changes the 2.5 s). Chrome runs with the GPU on; the WebGL
 * renderer string is printed once so a run on software rendering is obvious.
 */
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

/** Section name to the element scrolled to the top of the screen (null for the page top). */
const SECTIONS = {
  hero: null,
  how: '#how',
  security: '#security',
  wallets: '#wallets',
  trading: '#trading',
  source: '#open-source',
  footer: '.site-footer',
};

const options = { url: 'http://localhost:5180/', only: '', viewports: '1440x900,1024x768,390x844@2', frames: 1, reduced: false, tag: '', chromeArgs: [], wait: 2500, out: '.hallmark/shots/v4/page' };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  const next = () => argv[++i] ?? '';
  const arg = argv[i];
  if (arg === '--url') options.url = next();
  else if (arg === '--only') options.only = next();
  else if (arg === '--viewports') options.viewports = next();
  else if (arg === '--frames') options.frames = Number(next());
  else if (arg === '--reduced-motion') options.reduced = true;
  else if (arg === '--tag') options.tag = next();
  else if (arg === '--chrome-arg') options.chromeArgs.push(next());
  else if (arg === '--wait') options.wait = Number(next());
  else if (arg === '--out') options.out = next();
  else throw new Error(`unknown option ${arg}`);
}

const OUT = resolve(webRoot, options.out);
const wanted = options.only ? options.only.split(',') : [...Object.keys(SECTIONS), 'full'];
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

function parseViewport(text) {
  const match = /^(\d+)x(\d+)(?:@(\d+(?:\.\d+)?))?$/.exec(text.trim());
  if (!match) throw new Error(`bad viewport ${text}`);
  const width = Number(match[1]);
  return { width, height: Number(match[2]), deviceScaleFactor: match[3] ? Number(match[3]) : 1, isMobile: width < 768, hasTouch: width < 768 };
}

async function settleVisible(page) {
  await page
    .waitForFunction(
      () =>
        [...document.querySelectorAll('[data-island]')]
          .filter((el) => {
            const box = el.getBoundingClientRect();
            return box.bottom > 0 && box.top < window.innerHeight;
          })
          .every((el) => el.dataset.island !== 'pending'),
      { timeout: 10000 },
    )
    .catch(() => {});
  await sleep(options.wait);
}

await mkdir(OUT, { recursive: true });
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--hide-scrollbars', ...options.chromeArgs],
});
try {
  {
    const probe = await browser.newPage();
    const renderer = await probe.evaluate(() => {
      const gl = document.createElement('canvas').getContext('webgl2');
      if (!gl) return 'no WebGL2';
      const debug = gl.getExtension('WEBGL_debug_renderer_info');
      return String(debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER));
    });
    console.log(`WebGL renderer: ${renderer}`);
    await probe.close();
  }
  for (const viewport of options.viewports.split(',').map(parseViewport)) {
    const page = await browser.newPage();
    const errors = [];
    page.on('console', (message) => {
      if (message.type() === 'error' || message.type() === 'warn') errors.push(`${message.type()}: ${message.text()}`);
    });
    page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
    await page.setViewport(viewport);
    if (options.reduced) await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
    await page.goto(options.url, { waitUntil: 'networkidle0', timeout: 60000 });
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const size = `${viewport.width}x${viewport.height}${viewport.deviceScaleFactor !== 1 ? `@${viewport.deviceScaleFactor}x` : ''}`;
    const suffix = options.tag ? `-${options.tag}` : '';

    for (const name of wanted) {
      if (name === 'full') {
        // Bring every island within range, then capture the whole page from the top.
        await page.evaluate(async () => {
          for (let y = 0; y < document.body.scrollHeight; y += window.innerHeight / 2) {
            window.scrollTo(0, y);
            await new Promise((done) => setTimeout(done, 400));
          }
          window.scrollTo(0, 0);
        });
        await sleep(3000);
        const file = join(OUT, `landing-full-${size}${suffix}.png`);
        await page.screenshot({ path: file, fullPage: true });
        console.log(`shot ${file}`);
        continue;
      }
      if (!(name in SECTIONS)) throw new Error(`unknown section ${name}`);
      const selector = SECTIONS[name];
      await page.evaluate((sel) => {
        const target = sel ? document.querySelector(sel) : null;
        const header = document.querySelector('.site-header')?.getBoundingClientRect().height ?? 0;
        window.scrollTo(0, target ? target.getBoundingClientRect().top + window.scrollY - header : 0);
      }, selector);
      await settleVisible(page);
      for (let frame = 0; frame < options.frames; frame++) {
        if (frame > 0) await sleep(2000);
        const file = join(OUT, `landing-${name}-${size}${suffix}${options.frames > 1 ? `-f${frame + 1}` : ''}.png`);
        await page.screenshot({ path: file });
        console.log(`shot ${file}`);
      }
    }

    const states = await page.evaluate(() =>
      [...document.querySelectorAll('[data-island]')].map(
        (el) => `${el.dataset.islandName}: ${el.dataset.island}${el.dataset.islandReason ? ` (${el.dataset.islandReason})` : ''}`,
      ),
    );
    console.log(`  ${size} islands: ${states.join(', ')}`);
    console.log(`  ${size} console errors and warnings: ${errors.length ? `\n    ${errors.join('\n    ')}` : 'none'}`);
    await page.close();
  }
} finally {
  await browser.close();
}

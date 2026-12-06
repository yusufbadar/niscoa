#!/usr/bin/env node
/**
 * Screenshots of a page in the installed Google Chrome (puppeteer-core).
 *
 *   pnpm shots --url http://localhost:5180/dev/react-bits.html --name gallery
 *   pnpm shots --url http://localhost:5180/ --name landing --viewports 1440x900,390x844@2 --full
 *
 * Options:
 *   --url <url>          page to load (required)
 *   --name <name>        file name prefix (default "shot")
 *   --viewports <list>   WIDTHxHEIGHT[@scale], comma separated
 *                        (default 1440x900,1024x768,390x844@2)
 *   --full               capture the full page, not only the first screen
 *   --scroll-to <css>    scroll this element to the top of the screen first
 *   --settle <ms>        wait after the islands settle, for intros (default 2500)
 *   --reduced-motion     emulate prefers-reduced-motion: reduce
 *   --out <dir>          output folder (default .hallmark/shots/v4)
 *   --chrome-arg <flag>  extra Chrome flag, repeatable (for example --disable-webgl to see fallbacks)
 *
 * Before each capture it waits for document.fonts.ready, then for every
 * [data-island] placeholder to leave "pending" (up to 15 s), then --settle ms.
 * It prints each island's state and any console errors. Chrome is started
 * with the flags that enable WebGPU where the machine allows it. Set CHROME_PATH
 * to use another Chrome.
 */
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

function parseArgs(argv) {
  const options = {
    url: '',
    name: 'shot',
    viewports: '1440x900,1024x768,390x844@2',
    full: false,
    scrollTo: '',
    settle: 2500,
    reducedMotion: false,
    out: join(webRoot, '.hallmark', 'shots', 'v4'),
    chromeArgs: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const next = () => argv[++i] ?? '';
    if (arg === '--url') options.url = next();
    else if (arg === '--name') options.name = next();
    else if (arg === '--viewports') options.viewports = next();
    else if (arg === '--full') options.full = true;
    else if (arg === '--scroll-to') options.scrollTo = next();
    else if (arg === '--settle') options.settle = Number(next());
    else if (arg === '--reduced-motion') options.reducedMotion = true;
    else if (arg === '--out') options.out = resolve(next());
    else if (arg === '--chrome-arg') options.chromeArgs.push(next());
    else throw new Error(`unknown option ${arg}`);
  }
  if (!options.url) throw new Error('--url is required');
  return options;
}

function parseViewport(text) {
  const match = /^(\d+)x(\d+)(?:@(\d+(?:\.\d+)?))?$/.exec(text.trim());
  if (!match) throw new Error(`bad viewport ${text}`);
  const width = Number(match[1]);
  const height = Number(match[2]);
  const deviceScaleFactor = match[3] ? Number(match[3]) : 1;
  return { width, height, deviceScaleFactor, isMobile: width < 768, hasTouch: width < 768 };
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  await mkdir(options.out, { recursive: true });
  const browser = await puppeteer.launch({
    executablePath: CHROME,
    headless: true,
    args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU', '--use-angle=metal', '--hide-scrollbars', ...options.chromeArgs],
  });
  try {
    for (const viewport of options.viewports.split(',').map(parseViewport)) {
      const page = await browser.newPage();
      const errors = [];
      page.on('console', (message) => {
        if (message.type() === 'error' || message.type() === 'warn') errors.push(`${message.type()}: ${message.text()}`);
      });
      page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
      await page.setViewport(viewport);
      if (options.reducedMotion) await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
      await page.goto(options.url, { waitUntil: 'networkidle0', timeout: 60000 });
      await page.evaluate(() => document.fonts.ready.then(() => undefined));
      if (options.full) {
        // Bring every "visible" island within range, then come back to the top.
        await page.evaluate(async () => {
          for (let y = 0; y < document.body.scrollHeight; y += window.innerHeight / 2) {
            window.scrollTo(0, y);
            await new Promise((done) => setTimeout(done, 120));
          }
          window.scrollTo(0, 0);
        });
      }
      if (options.scrollTo) {
        await page.evaluate((selector) => {
          const target = document.querySelector(selector);
          if (target) window.scrollTo(0, target.getBoundingClientRect().top + window.scrollY - 24);
        }, options.scrollTo);
      }
      await page
        .waitForFunction(() => [...document.querySelectorAll('[data-island]')].every((el) => el.dataset.island !== 'pending'), {
          timeout: 15000,
        })
        .catch(() => errors.push('timeout: some islands were still pending after 15 s'));
      await new Promise((done) => setTimeout(done, options.settle));
      const states = await page.evaluate(() =>
        [...document.querySelectorAll('[data-island]')].map(
          (el) =>
            `${el.dataset.islandName ?? el.dataset.gallery ?? el.className}: ${el.dataset.island}${el.dataset.islandReason ? ` (${el.dataset.islandReason})` : ''}`,
        ),
      );
      const gpu = await page.evaluate(async () => {
        if (!('gpu' in navigator)) return 'navigator.gpu missing';
        try {
          const adapter = await navigator.gpu.requestAdapter();
          return adapter ? 'adapter available' : 'requestAdapter returned null';
        } catch (error) {
          return `requestAdapter threw: ${error}`;
        }
      });
      const file = join(options.out, `${options.name}-${viewport.width}x${viewport.height}${viewport.deviceScaleFactor !== 1 ? `@${viewport.deviceScaleFactor}x` : ''}.png`);
      await page.screenshot({ path: file, fullPage: options.full });
      console.log(`shots: ${file}`);
      console.log(`  webgpu: ${gpu}`);
      for (const state of states) console.log(`  island ${state}`);
      for (const error of errors) console.log(`  ${error}`);
      await page.close();
    }
  } finally {
    await browser.close();
  }
}

main().catch((error) => {
  console.error(`shots: ${error.message}`);
  process.exit(1);
});

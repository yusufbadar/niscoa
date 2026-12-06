#!/usr/bin/env node
/**
 * Walks a page with the Tab key in the installed Google Chrome and reports the
 * keyboard focus order. For each stop it prints the element, its accessible text
 * and its outline, and saves a screenshot with the focus ring showing.
 *
 *   node scripts/focus-walk.mjs --url http://localhost:5180/app/wallet/create --name account-entry
 *
 * Options:
 *   --url <url>         page to load (required)
 *   --name <name>       file name prefix (default "focus")
 *   --viewport <WxH>    viewport (default 1440x900)
 *   --stops <n>         how many Tab presses (default 14)
 *   --shots <list>      which stops to capture, comma separated (default all)
 *   --out <dir>         output folder (default .hallmark/shots/v4)
 *
 * Set CHROME_PATH to use another Chrome.
 */
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

function parseArgs(argv) {
  const options = { url: '', name: 'focus', viewport: '1440x900', stops: 14, shots: null, out: join(webRoot, '.hallmark', 'shots', 'v4') };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const next = () => argv[++i] ?? '';
    if (arg === '--url') options.url = next();
    else if (arg === '--name') options.name = next();
    else if (arg === '--viewport') options.viewport = next();
    else if (arg === '--stops') options.stops = Number(next());
    else if (arg === '--shots') options.shots = new Set(next().split(',').map(Number));
    else if (arg === '--out') options.out = resolve(next());
    else throw new Error(`unknown option ${arg}`);
  }
  if (!options.url) throw new Error('--url is required');
  return options;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const [width, height] = options.viewport.split('x').map(Number);
  await mkdir(options.out, { recursive: true });
  const browser = await puppeteer.launch({ executablePath: CHROME, headless: true, args: ['--hide-scrollbars'] });
  try {
    const page = await browser.newPage();
    const errors = [];
    page.on('console', (message) => {
      if (message.type() === 'error' || message.type() === 'warn') errors.push(`${message.type()}: ${message.text()}`);
    });
    page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
    await page.setViewport({ width, height });
    await page.goto(options.url, { waitUntil: 'networkidle0', timeout: 60000 });
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    for (let stop = 1; stop <= options.stops; stop++) {
      await page.keyboard.press('Tab');
      const info = await page.evaluate(() => {
        const el = document.activeElement;
        if (!el || el === document.body) return null;
        const style = getComputedStyle(el);
        const text = (el.getAttribute('aria-label') || el.textContent || '').trim().replace(/\s+/g, ' ');
        return {
          tag: el.tagName.toLowerCase(),
          href: el.getAttribute('href'),
          text,
          outline: `${style.outlineWidth} ${style.outlineStyle} ${style.outlineColor} offset ${style.outlineOffset}`,
          focusVisible: el.matches(':focus-visible'),
        };
      });
      if (!info) {
        console.log(`${stop}. (body)`);
        continue;
      }
      console.log(`${stop}. <${info.tag}${info.href ? ` href="${info.href}"` : ''}> "${info.text}"  outline: ${info.outline}  focus-visible: ${info.focusVisible}`);
      if (!options.shots || options.shots.has(stop)) {
        const file = join(options.out, `${options.name}-focus-${stop}.png`);
        await page.screenshot({ path: file });
        console.log(`   ${file}`);
      }
    }
    for (const error of errors) console.log(`  ${error}`);
    if (errors.length === 0) console.log('no console errors or warnings');
  } finally {
    await browser.close();
  }
}

main().catch((error) => {
  console.error(`focus-walk: ${error.message}`);
  process.exit(1);
});

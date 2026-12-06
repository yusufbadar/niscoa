#!/usr/bin/env node
/**
 * Captures and measurements of the docs pages in the installed Google Chrome.
 *
 *   node scripts/docs-shots.mjs [--base http://localhost:5180] [--out .hallmark/shots/v5/docs]
 *
 * For the docs index and the Protocol page at 1440x900, 1024x768 and 390x844
 * it saves the first screen, then a long table and a code block on a phone.
 * It prints, per page and width: horizontal overflow, which navigation shows,
 * where a heading lands after an anchor jump (its gap under the sticky
 * header), and whether the page reads with JavaScript off. It also checks the
 * landing page header with the Docs link for overflow. Pages are opened with
 * JavaScript off unless stated, because the docs need none.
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
const OUT = resolve(option('--out', join(webRoot, '.hallmark', 'shots', 'v5', 'docs')));

const VIEWPORTS = [
  { width: 1440, height: 900, deviceScaleFactor: 1 },
  { width: 1024, height: 768, deviceScaleFactor: 1 },
  { width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true },
];
const PAGES = [
  { name: 'index', path: '/docs/' },
  { name: 'protocol', path: '/docs/protocol/' },
];

const tag = (viewport) => `${viewport.width}x${viewport.height}${viewport.deviceScaleFactor !== 1 ? `@${viewport.deviceScaleFactor}x` : ''}`;

async function ready(page) {
  await page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all([
      document.fonts.load('400 16px "Albert Sans Variable"'),
      document.fonts.load('400 13px "JetBrains Mono Variable"'),
    ]);
  });
}

async function measure(page) {
  return page.evaluate(() => {
    const visible = (selector) => {
      const el = document.querySelector(selector);
      return Boolean(el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden');
    };
    const prose = document.querySelector('.docs-prose');
    const body = prose ? getComputedStyle(prose) : null;
    return {
      overflowX: document.documentElement.scrollWidth - window.innerWidth,
      leftNav: visible('.docs-nav'),
      menu: visible('.docs-menu'),
      rightToc: visible('.docs-toc'),
      inlineToc: visible('.docs-toc-inline'),
      proseWidth: prose ? Math.round(prose.getBoundingClientRect().width) : null,
      fontSize: body?.fontSize ?? null,
      lineHeight: body?.lineHeight ?? null,
      slot: (() => {
        const el = document.querySelector('[data-docs-visual]');
        if (!el) return null;
        const box = el.getBoundingClientRect();
        return `${Math.round(box.width)}x${Math.round(box.height)}`;
      })(),
    };
  });
}

async function main() {
  await mkdir(OUT, { recursive: true });
  const browser = await puppeteer.launch({
    executablePath: CHROME,
    headless: true,
    protocolTimeout: 120000,
    args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--hide-scrollbars'],
  });
  try {
    // Renderer string, once.
    {
      const page = await browser.newPage();
      await page.goto('about:blank');
      const renderer = await page.evaluate(() => {
        const gl = document.createElement('canvas').getContext('webgl2') ?? document.createElement('canvas').getContext('webgl');
        if (!gl) return 'no WebGL';
        const info = gl.getExtension('WEBGL_debug_renderer_info');
        return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
      });
      console.log(`webgl renderer: ${renderer}`);
      await page.close();
    }

    for (const viewport of VIEWPORTS) {
      for (const target of PAGES) {
        const page = await browser.newPage();
        const errors = [];
        page.on('pageerror', (error) => errors.push(error.message));
        page.on('console', (message) => {
          if (message.type() === 'error') errors.push(message.text());
        });
        await page.setJavaScriptEnabled(false);
        await page.setViewport(viewport);
        const response = await page.goto(`${BASE}${target.path}`, { waitUntil: 'networkidle0', timeout: 60000 });
        await ready(page);
        const file = join(OUT, `${target.name}-${tag(viewport)}.png`);
        await page.screenshot({ path: file });
        console.log(`${target.name} ${tag(viewport)}: HTTP ${response?.status()} ${JSON.stringify(await measure(page))}`);
        console.log(`  saved ${file}`);

        if (target.name === 'protocol') {
          // Anchor jump: where does the heading land under the sticky header?
          await page.goto(`${BASE}${target.path}#31-message-representative`, { waitUntil: 'networkidle0' });
          await ready(page);
          const landing = await page.evaluate(() => {
            const header = document.querySelector('.site-header').getBoundingClientRect();
            const heading = document.getElementById('31-message-representative').getBoundingClientRect();
            return { headerBottom: Math.round(header.bottom), headingTop: Math.round(heading.top), gap: Math.round(heading.top - header.bottom) };
          });
          console.log(`  anchor #31-message-representative: ${JSON.stringify(landing)}`);
          if (viewport.width === 1440) {
            const anchorFile = join(OUT, `protocol-anchor-${tag(viewport)}.png`);
            await page.screenshot({ path: anchorFile });
            console.log(`  saved ${anchorFile}`);
          }
        }
        for (const error of errors) console.log(`  error: ${error}`);
        await page.close();
      }
    }

    // Phone: a long table and a code block.
    const phone = VIEWPORTS[2];
    const page = await browser.newPage();
    await page.setJavaScriptEnabled(false);
    await page.setViewport(phone);
    await page.goto(`${BASE}/docs/protocol/`, { waitUntil: 'networkidle0' });
    await ready(page);
    const table = await page.evaluate(() => {
      // The widest table: the one that scrolls furthest.
      const boxes = [...document.querySelectorAll('.docs-table')];
      let best = null;
      for (const box of boxes) if (!best || box.scrollWidth - box.clientWidth > best.scrollWidth - best.clientWidth) best = box;
      best.id ||= 'shot-table';
      window.scrollTo(0, best.getBoundingClientRect().top + window.scrollY - 120);
      return { id: best.id, label: best.getAttribute('aria-labelledby'), rows: best.querySelectorAll('tr').length, scrollWidth: best.scrollWidth, clientWidth: best.clientWidth, pageOverflow: document.documentElement.scrollWidth - window.innerWidth };
    });
    await page.screenshot({ path: join(OUT, `table-${tag(phone)}.png`) });
    console.log(`phone table: ${JSON.stringify(table)}`);
    console.log(`  saved ${join(OUT, `table-${tag(phone)}.png`)}`);
    await page.evaluate((id) => {
      const box = document.getElementById(id);
      box.scrollLeft = Math.min(box.scrollWidth - box.clientWidth, box.clientWidth * 0.6);
    }, table.id);
    await page.screenshot({ path: join(OUT, `table-scrolled-${tag(phone)}.png`) });
    console.log(`  saved ${join(OUT, `table-scrolled-${tag(phone)}.png`)}`);

    await page.goto(`${BASE}/docs/build/`, { waitUntil: 'networkidle0' });
    await ready(page);
    const code = await page.evaluate(() => {
      const blocks = [...document.querySelectorAll('.docs-code')];
      const block = blocks.find((el) => el.textContent.includes('pnpm build:wasm')) ?? blocks[0];
      window.scrollTo(0, block.getBoundingClientRect().top + window.scrollY - 140);
      const style = getComputedStyle(block);
      return {
        font: getComputedStyle(block.querySelector('code')).fontFamily.split(',')[0],
        background: style.backgroundColor,
        border: style.borderTopColor,
        scrollWidth: block.scrollWidth,
        clientWidth: block.clientWidth,
        pageOverflow: document.documentElement.scrollWidth - window.innerWidth,
      };
    });
    await page.screenshot({ path: join(OUT, `code-${tag(phone)}.png`) });
    console.log(`phone code block: ${JSON.stringify(code)}`);
    console.log(`  saved ${join(OUT, `code-${tag(phone)}.png`)}`);

    // The phone menu, open.
    await page.goto(`${BASE}/docs/protocol/`, { waitUntil: 'networkidle0' });
    await ready(page);
    await page.evaluate(() => document.querySelector('.docs-menu').setAttribute('open', ''));
    await page.screenshot({ path: join(OUT, `menu-open-${tag(phone)}.png`) });
    console.log(`  saved ${join(OUT, `menu-open-${tag(phone)}.png`)}`);
    await page.close();

    // A design page (its label) and the footer, at 1440.
    {
      const wide = await browser.newPage();
      await wide.setJavaScriptEnabled(false);
      await wide.setViewport(VIEWPORTS[0]);
      await wide.goto(`${BASE}/docs/live-trading/`, { waitUntil: 'networkidle0' });
      await ready(wide);
      await wide.screenshot({ path: join(OUT, 'live-trading-1440x900.png') });
      console.log(`  saved ${join(OUT, 'live-trading-1440x900.png')}`);
      await wide.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      await wide.screenshot({ path: join(OUT, 'footer-1440x900.png') });
      console.log(`  saved ${join(OUT, 'footer-1440x900.png')}`);
      await wide.close();
    }

    // Landing page header with the Docs link (scripts on, as visitors see it).
    for (const width of [768, 820, 832, 900, 1024, 1280, 1440]) {
      const landing = await browser.newPage();
      await landing.setViewport({ width, height: 800 });
      // A still hero frame: the header is what is measured here.
      await landing.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
      await landing.goto(`${BASE}/`, { waitUntil: 'domcontentloaded' });
      await ready(landing);
      const header = await landing.evaluate(() => {
        const inner = document.querySelector('.site-header__inner');
        const links = [...document.querySelectorAll('.site-nav__link')];
        const docs = links.find((link) => link.textContent.trim() === 'Docs');
        const actions = document.querySelector('.site-header__actions').getBoundingClientRect();
        const last = links.at(-1)?.getBoundingClientRect();
        return {
          innerOverflow: inner.scrollWidth - inner.clientWidth,
          docsVisible: Boolean(docs && docs.getClientRects().length > 0),
          navToActionsGap: last ? Math.round(actions.left - last.right) : null,
          docsHref: docs?.getAttribute('href') ?? null,
        };
      });
      console.log(`landing header ${width}px: ${JSON.stringify(header)}`);
      if (width === 768 || width === 1440) {
        await landing.screenshot({ path: join(OUT, `landing-header-${width}.png`), clip: { x: 0, y: 0, width, height: 72 } });
        console.log(`  saved ${join(OUT, `landing-header-${width}.png`)}`);
      }
      await landing.close();
    }
  } finally {
    await browser.close();
  }
}

main().catch((error) => {
  console.error(`docs-shots: ${error.stack ?? error.message}`);
  process.exit(1);
});

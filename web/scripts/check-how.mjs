#!/usr/bin/env node
/**
 * Checks and captures the "How it works" section (section#how) of the landing
 * page, in the installed Google Chrome (puppeteer-core).
 *
 *   node scripts/check-how.mjs [--url http://127.0.0.1:5180/] [--out <dir>] [--no-shots]
 *
 * 1. The section in dev/how-row.html must be the same markup as in index.html.
 * 2. At 360x740, 390x844, 768x1024, 1024x768, 1280x800, 1440x900 and 1920x1080
 *    it reports horizontal overflow, the section's height and column count,
 *    the smallest text outside the frames, the smallest text inside them, the
 *    frame and view sizes, whether each route is whole, anything in a
 *    miniature that spills out of its view or out of its own box, and anything
 *    focusable inside a frame. Any of these that fails sets the exit code.
 * 3. It saves live-<w>x<h>.png (the whole section) and live-<w>x<h>-view.png
 *    (the screen after a jump to #how) per viewport, a 2x close-up of each
 *    frame at 1440, and the focus and hover states.
 *
 * Files go to web/.hallmark/shots/v5/how/ unless --out says otherwise.
 * Chrome runs with the GPU on. The WebGL renderer string is printed once.
 */
import { mkdir, readFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';

const argv = process.argv.slice(2);
const option = (name, fallback) => {
  const at = argv.indexOf(name);
  return at === -1 ? fallback : argv[at + 1];
};
const url = option('--url', 'http://127.0.0.1:5180/');
const out = resolve(webRoot, option('--out', '.hallmark/shots/v5/how'));
const shots = !argv.includes('--no-shots');

const VIEWPORTS = [
  [360, 740, 2],
  [390, 844, 2],
  [768, 1024, 1],
  [1024, 768, 1],
  [1280, 800, 1],
  [1440, 900, 1],
  [1920, 1080, 1],
];

/** Smallest text allowed outside the frames, and inside them at 1440. */
const MIN_TEXT = 12;
const MIN_MINI_TEXT_1440 = 10;

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let failures = 0;
const fail = (message) => {
  failures++;
  console.log(`  FAIL ${message}`);
};

/** The section's markup, with runs of white space folded. */
function sectionOf(html, file) {
  const start = html.indexOf('<section class="section how" id="how"');
  const end = html.indexOf('</section>', start);
  if (start === -1 || end === -1) throw new Error(`no section#how in ${file}`);
  return html.slice(start, end).replace(/\s+/g, ' ');
}

async function checkSync() {
  const live = sectionOf(await readFile(join(webRoot, 'index.html'), 'utf8'), 'index.html');
  const dev = sectionOf(await readFile(join(webRoot, 'dev/how-row.html'), 'utf8'), 'dev/how-row.html');
  if (live === dev) {
    console.log('sync: dev/how-row.html has the same section as index.html');
  } else {
    let at = 0;
    while (at < live.length && live[at] === dev[at]) at++;
    fail(`dev/how-row.html differs from index.html at "${live.slice(Math.max(0, at - 40), at + 40)}"`);
  }
}

async function open(browser, width, height, deviceScaleFactor) {
  const page = await browser.newPage();
  const errors = [];
  page.on('console', (m) => (m.type() === 'error' || m.type() === 'warn') && errors.push(`${m.type()}: ${m.text()}`));
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  await page.setViewport({ width, height, deviceScaleFactor, isMobile: width < 768, hasTouch: width < 768 });
  await page.goto(url, { waitUntil: 'load', timeout: 60000 });
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  return { page, errors };
}

/** Jumps to #how as a header link would, and returns the section's span. */
async function jump(page) {
  return page.evaluate(() => {
    document.querySelector('#how').scrollIntoView({ block: 'start' });
    const head = document.querySelector('#how .section__head').getBoundingClientRect();
    const list = document.querySelector('#how .how-steps').getBoundingClientRect();
    return { head: head.top + window.scrollY, bottom: list.bottom + window.scrollY };
  });
}

async function measure(page) {
  return page.evaluate(() => {
    const doc = document.documentElement;
    const section = document.querySelector('#how');
    const textNodes = (root) => {
      const nodes = [];
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      while (walker.nextNode()) if (walker.currentNode.textContent.trim()) nodes.push(walker.currentNode);
      return nodes;
    };
    const size = (node) => parseFloat(getComputedStyle(node.parentElement).fontSize);

    let outside = Infinity;
    for (const node of textNodes(section)) {
      if (node.parentElement.closest('.how-frame')) continue;
      outside = Math.min(outside, size(node));
    }

    const frames = [...section.querySelectorAll('.how-frame')].map((frame) => {
      const view = frame.querySelector('.how-frame__view').getBoundingClientRect();
      const mini = frame.querySelector('.how-mini');
      const spill = [];
      for (const el of mini.querySelectorAll('*')) {
        if (el.closest('svg') && el.tagName.toLowerCase() !== 'svg') continue;
        const r = el.getBoundingClientRect();
        if (r.width === 0 && r.height === 0) continue;
        if (r.left < view.left - 0.5 || r.right > view.right + 0.5 || r.top < view.top - 0.5 || r.bottom > view.bottom + 0.5) {
          spill.push(String(el.className.baseVal ?? el.className));
        }
      }
      // Text that runs out of its own box (cut or overlapping its neighbour).
      const overrun = [];
      let smallest = Infinity;
      let smallestText = '';
      for (const node of textNodes(mini)) {
        const parent = node.parentElement;
        const box = parent.getBoundingClientRect();
        const range = document.createRange();
        range.selectNodeContents(node);
        const r = range.getBoundingClientRect();
        if (r.left < box.left - 0.5 || r.right > box.right + 0.5) overrun.push(node.textContent.trim());
        if (r.left < view.left || r.right > view.right || r.top < view.top || r.bottom > view.bottom) overrun.push(`${node.textContent.trim()} (outside the view)`);
        const px = size(node);
        if (px < smallest) {
          smallest = px;
          smallestText = node.textContent.trim();
        }
      }
      const start = frame.querySelector('.how-frame__start');
      const focusable = frame.querySelectorAll('a, area, button, input, select, textarea, iframe, summary, [tabindex], [contenteditable]').length;
      const fr = frame.getBoundingClientRect();
      return {
        frame: `${fr.width.toFixed(1)}x${fr.height.toFixed(1)}`,
        ratio: view.width / view.height,
        view: `${view.width.toFixed(1)}x${view.height.toFixed(1)}`,
        route: frame.querySelector('.how-frame__address').textContent,
        routeWhole: start.scrollWidth <= start.clientWidth,
        smallest,
        smallestText,
        spill,
        overrun,
        focusable,
        hidden: frame.getAttribute('aria-hidden') === 'true',
        inert: frame.inert === true,
      };
    });

    const tops = [...section.querySelectorAll('.how-step')].map((s) => Math.round(s.getBoundingClientRect().top));
    const columns = new Set(tops).size === 1 ? tops.length : 1;
    const links = [...section.querySelectorAll('.how-step__link')].map((a) => a.getAttribute('href'));
    return {
      overflow: doc.scrollWidth - doc.clientWidth,
      height: Math.round(section.getBoundingClientRect().height),
      columns,
      outside,
      frames,
      links,
    };
  });
}

async function webglRenderer(browser) {
  const page = await browser.newPage();
  const renderer = await page.evaluate(() => {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return 'no WebGL2';
    const info = gl.getExtension('WEBGL_debug_renderer_info');
    return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  });
  await page.close();
  return renderer;
}

async function viewport(browser, [width, height, scale]) {
  const { page, errors } = await open(browser, width, height, scale);
  const span = await jump(page);
  await sleep(400);
  const m = await measure(page);
  console.log(`${width}x${height}@${scale}: overflow ${m.overflow}px, section ${m.height}px, ${m.columns} column(s), smallest text outside frames ${m.outside}px, links ${m.links.join(' ')}`);
  if (m.overflow > 0) fail(`horizontal overflow ${m.overflow}px`);
  if (m.outside < MIN_TEXT) fail(`text outside the frames at ${m.outside}px`);
  for (const [i, f] of m.frames.entries()) {
    console.log(`  frame ${i + 1}: ${f.frame}, view ${f.view} (${f.ratio.toFixed(3)}), route "${f.route}" ${f.routeWhole ? 'whole' : 'truncated'}, smallest mini text ${f.smallest.toFixed(1)}px ("${f.smallestText}")`);
    if (Math.abs(f.ratio - 4 / 3) > 0.01) fail(`frame ${i + 1} view ratio ${f.ratio.toFixed(3)}`);
    if (!f.hidden || !f.inert) fail(`frame ${i + 1} aria-hidden ${f.hidden}, inert ${f.inert}`);
    if (f.focusable) fail(`frame ${i + 1} holds ${f.focusable} focusable element(s)`);
    if (f.spill.length) fail(`frame ${i + 1} spills: ${f.spill.join(', ')}`);
    if (f.overrun.length) fail(`frame ${i + 1} text out of its box: ${f.overrun.join(', ')}`);
    if (width === 1440 && f.smallest < MIN_MINI_TEXT_1440) fail(`frame ${i + 1} text at ${f.smallest.toFixed(1)}px at 1440`);
  }
  for (const error of errors) console.log(`  ${error}`);

  if (shots) {
    // What a visitor sees after the jump.
    const view = join(out, `live-${width}x${height}-view.png`);
    await page.screenshot({ path: view });
    // The whole section, from just above its heading to just below the steps.
    const header = await page.evaluate(() => document.querySelector('[data-site-header]').getBoundingClientRect().height);
    const top = Math.max(0, Math.round(span.head - 40));
    const clipHeight = Math.ceil(span.bottom + 40 - top);
    await page.evaluate((y) => window.scrollTo(0, y), top - header);
    await sleep(200);
    const file = join(out, `live-${width}x${height}.png`);
    await page.screenshot({ path: file, clip: { x: 0, y: top, width, height: clipHeight }, captureBeyondViewport: clipHeight > height - header });
    console.log(`  shots ${file} (${width}x${clipHeight}@${scale}), ${view}`);
  }
  await page.close();
}

async function closeUps(browser) {
  const { page } = await open(browser, 1440, 900, 2);
  await jump(page);
  await sleep(300);
  const frames = await page.$$('#how .how-frame');
  for (const [i, frame] of frames.entries()) {
    const file = join(out, `live-1440-frame-${i + 1}@2x.png`);
    await frame.screenshot({ path: file });
    console.log(`shot ${file}`);
  }
  await page.close();
}

/** The first step's link with keyboard focus, and the pointer on the third step. */
async function states(browser) {
  const { page } = await open(browser, 1440, 900, 1);
  let focused = false;
  for (let i = 0; i < 60 && !focused; i++) {
    await page.keyboard.press('Tab');
    focused = await page.evaluate(() => document.activeElement?.classList.contains('how-step__link') ?? false);
  }
  if (!focused) fail('keyboard focus never reached the first step');
  const visible = await page.evaluate(() => document.activeElement.matches(':focus-visible'));
  await jump(page);
  const box = await page.evaluate(() => {
    const r = document.querySelectorAll('#how .how-frame')[2].getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
  });
  await page.mouse.move(box.x, box.y);
  await sleep(300);
  const hovered = await page.evaluate((p) => document.elementFromPoint(p.x, p.y)?.closest('.how-step__link')?.getAttribute('href') ?? null, box);
  console.log(`states: focus on step 1 (focus-visible ${visible}), pointer over frame 3 hits link ${hovered}`);
  if (hovered !== '#trading') fail(`a click on frame 3 would hit ${hovered}`);
  const file = join(out, 'live-1440-focus-hover.png');
  await page.screenshot({ path: file });
  console.log(`shot ${file}`);
  await page.close();
}

async function main() {
  await mkdir(out, { recursive: true });
  await checkSync();
  const browser = await puppeteer.launch({
    executablePath: CHROME,
    headless: true,
    args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--hide-scrollbars'],
  });
  try {
    console.log(`webgl renderer: ${await webglRenderer(browser)}`);
    for (const vp of VIEWPORTS) await viewport(browser, vp);
    if (shots) {
      await closeUps(browser);
      await states(browser);
    }
  } finally {
    await browser.close();
  }
  console.log(failures ? `check-how: ${failures} failure(s)` : 'check-how: all checks passed');
  process.exit(failures ? 1 : 0);
}

main().catch((error) => {
  console.error(`check-how: ${error.message}`);
  process.exit(2);
});

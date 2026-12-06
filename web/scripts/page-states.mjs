#!/usr/bin/env node
/**
 * Captures of small states on the landing page, and a contrast table.
 *
 *   node scripts/page-states.mjs [url]
 *
 * - each "How it works" browser frame at pixel ratio 1 and 2,
 * - hover and keyboard focus of one step (its heading link stretches over the
 *   frame), one button and one wallet tile (wallet tiles are not links, so
 *   they have no focus state),
 * - every visible text element below the hero with its colour, the colour
 *   really behind it (the first opaque background up the tree) and the ratio.
 *   Text of 24px and larger, or 18.66px bold, needs 3:1, the rest 4.5:1.
 *
 * PNGs go to .hallmark/shots/v5/page-a/states/.
 */
import { mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const url = process.argv[2] ?? 'http://localhost:5180/';
const OUT = join(webRoot, '.hallmark/shots/v5/page-a/states');
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

await mkdir(OUT, { recursive: true });
const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--hide-scrollbars'],
});

async function open(deviceScaleFactor) {
  const page = await browser.newPage();
  await page.setViewport({ width: 1440, height: 900, deviceScaleFactor });
  await page.goto(url, { waitUntil: 'networkidle0' });
  await page.evaluate(() => document.fonts.ready.then(() => undefined));
  return page;
}

/** Scrolls `selector` to the middle of the screen and returns its box with `pad` around it. */
async function boxOf(page, selector, pad = 16) {
  return page.evaluate(
    (sel, p) => {
      const el = document.querySelector(sel);
      el.scrollIntoView({ block: 'center' });
      const r = el.getBoundingClientRect();
      // Page coordinates: puppeteer reads a clip against the whole document.
      return { x: Math.max(0, r.left + window.scrollX - p), y: Math.max(0, r.top + window.scrollY - p), width: r.width + 2 * p, height: r.height + 2 * p };
    },
    selector,
    pad,
  );
}

try {
  // The step frames at both ratios.
  for (const dpr of [1, 2]) {
    const page = await open(dpr);
    for (let i = 1; i <= 3; i++) {
      const clip = await boxOf(page, `.how-step:nth-child(${i}) .how-frame`, 4);
      await sleep(200);
      await page.screenshot({ path: join(OUT, `frame-${i}@${dpr}x.png`), clip });
    }
    await page.close();
  }

  // Hover and focus.
  const page = await open(2);
  const targets = [
    { name: 'step', selector: '.how-step:nth-child(1) .how-step__link', focusable: true, clip: '.how-step:nth-child(1)' },
    { name: 'button', selector: '.source__plate .button--ink', focusable: true },
    { name: 'button-outline', selector: '.site-header .button--github', focusable: true },
    { name: 'wallet', selector: '.chain:nth-child(1)', focusable: false },
  ];
  for (const target of targets) {
    // A step's link stretches over the whole step, so its captures show the step.
    const clip = await boxOf(page, target.clip ?? target.selector, 12);
    await page.mouse.move(5, 5);
    await sleep(300);
    await page.screenshot({ path: join(OUT, `${target.name}-rest.png`), clip });
    const box = await page.evaluate((sel) => {
      const r = document.querySelector(sel).getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    }, target.selector);
    await page.mouse.move(box.x, box.y);
    await sleep(400);
    await page.screenshot({ path: join(OUT, `${target.name}-hover.png`), clip });
    await page.mouse.move(5, 5);
    if (!target.focusable) continue;
    // Keyboard focus: Tab from the top until the target has focus.
    await page.evaluate(() => {
      document.activeElement?.blur();
      window.scrollTo(0, 0);
    });
    await page.mouse.click(2, 300);
    let found = false;
    for (let i = 0; i < 60 && !found; i++) {
      await page.keyboard.press('Tab');
      found = await page.evaluate((sel) => document.activeElement === document.querySelector(sel), target.selector);
    }
    if (!found) {
      console.log(`${target.name}: not reached by Tab`);
      continue;
    }
    const focusClip = await boxOf(page, target.clip ?? target.selector, 12);
    await sleep(300);
    const visible = await page.evaluate((sel) => document.querySelector(sel).matches(':focus-visible'), target.selector);
    await page.screenshot({ path: join(OUT, `${target.name}-focus.png`), clip: focusClip });
    console.log(`${target.name}: focus-visible ${visible}`);
  }

  // Contrast of every visible text node below the hero.
  const rows = await page.evaluate(() => {
    const parse = (text) => {
      const m = /rgba?\(([^)]+)\)/.exec(text);
      if (!m) return null;
      const [r, g, b, a = 1] = m[1].split(/[\s,/]+/).filter(Boolean).map(Number);
      return { r, g, b, a };
    };
    const lum = ({ r, g, b }) => {
      const f = (c) => {
        c /= 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      };
      return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
    };
    const behind = (el) => {
      for (let node = el; node; node = node.parentElement) {
        const c = parse(getComputedStyle(node).backgroundColor);
        if (c && c.a > 0.99) return c;
      }
      return parse(getComputedStyle(document.body).backgroundColor);
    };
    const hex = ({ r, g, b }) => `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
    const hero = document.querySelector('.hero');
    const out = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    const seen = new Set();
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const el = node.parentElement;
      if (!node.textContent.trim() || seen.has(el) || !el || hero?.contains(el)) continue;
      if (el.closest('.visually-hidden, .sprite, header, [aria-hidden="true"]')) continue;
      const style = getComputedStyle(el);
      if (style.display === 'none' || style.visibility === 'hidden' || Number(style.opacity) === 0) continue;
      seen.add(el);
      const fg = parse(style.color);
      const bg = behind(el);
      const l1 = lum(fg);
      const l2 = lum(bg);
      const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
      const size = parseFloat(style.fontSize);
      const large = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
      out.push({ text: node.textContent.trim().slice(0, 40), fg: hex(fg), bg: hex(bg), size, ratio: Math.round(ratio * 100) / 100, need: large ? 3 : 4.5 });
    }
    return out;
  });
  const fails = rows.filter((row) => row.ratio < row.need);
  const pairs = new Map();
  for (const row of rows) {
    const key = `${row.fg} on ${row.bg}`;
    const prev = pairs.get(key);
    if (!prev || row.size < prev.size) pairs.set(key, row);
  }
  console.log('text colour pairs below the hero (smallest size of each):');
  for (const [key, row] of pairs) console.log(`  ${key}  ${row.ratio}:1  ${row.size}px  need ${row.need}  e.g. "${row.text}"`);
  console.log(`text elements checked: ${rows.length}, below the bar: ${fails.length}`);
  for (const row of fails) console.log(`  FAIL ${row.fg} on ${row.bg} ${row.ratio}:1 ${row.size}px "${row.text}"`);
  await page.close();
} finally {
  await browser.close();
}

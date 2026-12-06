#!/usr/bin/env node
/**
 * Loads the landing page in the installed Chrome at 1440 and 390 wide, scrolls to the
 * bottom, and prints: the JS requested by DOMContentLoaded, the JS loaded before any
 * scrolling, the island states, horizontal overflow, and every console error.
 *
 *   node scripts/check-landing.mjs http://localhost:4180/
 */
import puppeteer from 'puppeteer-core';
const url = process.argv[2] ?? 'http://localhost:5180/';
const browser = await puppeteer.launch({ executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true, args: ['--enable-unsafe-webgpu','--enable-features=Vulkan,WebGPU','--use-angle=metal'] });
for (const vp of [{ width: 1440, height: 900 }, { width: 390, height: 844, deviceScaleFactor: 2, isMobile: true, hasTouch: true }]) {
  const page = await browser.newPage();
  await page.setViewport(vp);
  const errors = []; const requests = [];
  page.on('console', (m) => { if (['error', 'warn'].includes(m.type())) errors.push(`${m.type()}: ${m.text()}`); });
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('requestfailed', (r) => errors.push(`requestfailed: ${r.url()}`));
  page.on('response', (r) => { if (r.status() >= 400) errors.push(`http ${r.status()}: ${r.url()}`); });


  page.on('request', (r) => requests.push({ url: r.url(), t: Date.now() }));

  await page.goto(url, { waitUntil: 'domcontentloaded' });
  const atDcl = requests.map((r) => r.url.replace(url, '/'));
  await page.waitForNetworkIdle({ idleTime: 1500 });
  const beforeScroll = requests.map((r) => r.url.replace(url, '/')).filter((u) => u.includes('/assets/'));
  await page.evaluate(async () => { for (let y = 0; y <= document.body.scrollHeight; y += 300) { window.scrollTo(0, y); await new Promise((d) => setTimeout(d, 150)); } });
  await new Promise((d) => setTimeout(d, 4000));
  const states = await page.evaluate(() => [...document.querySelectorAll('[data-island]')].map((e) => `${e.dataset.islandName}:${e.dataset.island}${e.dataset.islandReason ? '(' + e.dataset.islandReason + ')' : ''}`));
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  console.log(`== ${vp.width}`);
  console.log('JS at DOMContentLoaded:', atDcl.filter((u) => u.endsWith('.js')).join(' '));
  console.log('assets after first idle, before scrolling:', beforeScroll.filter((u) => u.endsWith('.js')).join(' '));
  console.log('islands after scrolling to bottom:', states.join(' '));
  console.log('horizontal overflow px:', overflow);
  console.log('errors:', errors.length ? errors.join('\n  ') : 'none');
  await page.close();
}
await browser.close();

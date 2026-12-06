#!/usr/bin/env node
/**
 * Frame rate of the hero grains in the installed Google Chrome with the GPU,
 * at 1440x900 with device pixel ratio 2.
 *
 *   node scripts/hero-perf.mjs
 *   node scripts/hero-perf.mjs --seconds 3 --url http://localhost:5180/
 *   node scripts/hero-perf.mjs --url "http://localhost:5180/dev/hero.html?third=plume"
 *
 * For dev/hero.html (the piece alone) and the landing page, and for each
 * picture held, the middle of each travel (every picture to the next, the
 * last back to the first) and each picture with the pointer moving through
 * it, it prints:
 * - fps: frames per second with the frame limit off
 *   (--disable-frame-rate-limit --disable-gpu-vsync),
 * - dt p50, p95 and p99: ms between frames, same run,
 * - js p50 and p95: ms of script in the piece's frame callback at the normal
 *   frame rate (a second run with the limit on). With the limit off the GPU
 *   is never idle, so the draw call waits for it inside the callback and the
 *   script time measured there is mostly that wait: it is printed as
 *   "js off" for reference,
 * - the grains shown and the WebGL renderer.
 * A first row, "bare canvas (floor)", is a WebGL2 canvas of the same size
 * that draws one flat triangle per frame on a blank page in the same
 * browser: the frame times the browser and the machine give with nearly no
 * GPU work. On a busy machine its p95 and p99 show how much of the piece's
 * tail is the machine's. Needs the dev server (window.__hero is set in
 * development only).
 *
 * Options:
 *   --url <url>       page(s) to measure, repeatable (default dev/hero.html and /)
 *   --seconds <s>     measuring time per case (default 2)
 *   --headed          a visible window, placed off to the side, for machines
 *                     where headless Chrome only has software rendering
 */
import { loadavg } from 'node:os';
import puppeteer from 'puppeteer-core';

const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const options = { urls: [], seconds: 2, headed: false };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  const arg = argv[i];
  const next = () => argv[++i] ?? '';
  if (arg === '--url') options.urls.push(next());
  else if (arg === '--seconds') options.seconds = Number(next());
  else if (arg === '--headed') options.headed = true;
  else throw new Error(`unknown option ${arg}`);
}
if (options.urls.length === 0) options.urls = ['http://localhost:5180/dev/hero.html', 'http://localhost:5180/'];

const GPU_FLAGS = ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist', '--enable-unsafe-webgpu', '--enable-features=Vulkan,WebGPU'];
const UNLIMITED = ['--disable-frame-rate-limit', '--disable-gpu-vsync'];

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const quantile = (values, q) => {
  if (values.length === 0) return NaN;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(q * (sorted.length - 1) + 0.5))];
};
const fixed = (value, digits = 2) => (Number.isFinite(value) ? value.toFixed(digits) : '-');

async function launch(unlimited) {
  return puppeteer.launch({
    executablePath: CHROME,
    headless: !options.headed,
    defaultViewport: null,
    args: [
      ...GPU_FLAGS,
      ...(unlimited ? UNLIMITED : []),
      '--disable-background-timer-throttling',
      '--disable-renderer-backgrounding',
      '--disable-backgrounding-occluded-windows',
      '--hide-scrollbars',
      ...(options.headed ? ['--window-position=2400,80', '--window-size=1440,1000'] : []),
    ],
  });
}

/** Frames per second and timings over `seconds`, from the piece's own frame records. */
async function measure(page, seconds, during) {
  const before = await page.evaluate(() => ({ frames: window.__hero.hooks.state.frames, at: performance.now() }));
  const work = during ? during() : Promise.resolve();
  await sleep(seconds * 1000);
  await work;
  return page.evaluate((before) => {
    const hooks = window.__hero.hooks;
    const now = performance.now();
    const count = hooks.state.frames - before.frames;
    const { intervals, script } = hooks.timings();
    return {
      fps: (count * 1000) / (now - before.at),
      intervals: intervals.slice(-Math.min(count, intervals.length)),
      script: script.slice(-Math.min(count, script.length)),
    };
  }, before);
}

/**
 * The floor: a canvas as large as the stage that clears and draws one flat
 * full-canvas triangle per frame, on a blank page in the same browser.
 * Returns { fps, intervals }.
 */
async function floor(browser, size, seconds) {
  const page = await browser.newPage();
  await page.setViewport({ width: 1440, height: 900, deviceScaleFactor: 2 });
  const result = await page.evaluate(
    (size, seconds) =>
      new Promise((done) => {
        const canvas = document.createElement('canvas');
        canvas.style.cssText = `position:fixed;left:0;top:0;width:${size.width}px;height:${size.height}px`;
        document.body.append(canvas);
        canvas.width = Math.round(size.width * devicePixelRatio);
        canvas.height = Math.round(size.height * devicePixelRatio);
        const gl = canvas.getContext('webgl2', { antialias: false, depth: false, stencil: false });
        const shader = (type, source) => {
          const s = gl.createShader(type);
          gl.shaderSource(s, source);
          gl.compileShader(s);
          return s;
        };
        const program = gl.createProgram();
        gl.attachShader(program, shader(gl.VERTEX_SHADER, '#version 300 es\nvoid main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));gl_Position=vec4(p*2.0-1.0,0,1);}'));
        gl.attachShader(program, shader(gl.FRAGMENT_SHADER, '#version 300 es\nprecision mediump float;uniform float t;out vec4 o;void main(){o=vec4(0.02+0.01*sin(t),0.02,0.03,1);}'));
        gl.linkProgram(program);
        gl.useProgram(program);
        gl.bindVertexArray(gl.createVertexArray());
        const time = gl.getUniformLocation(program, 't');
        const intervals = [];
        let last = -1;
        let start = -1;
        const step = (now) => {
          if (start < 0) start = now + 500; // half a second to settle
          if (last >= 0 && now > start) intervals.push(now - last);
          last = now;
          gl.clear(gl.COLOR_BUFFER_BIT);
          gl.uniform1f(time, now / 1000);
          gl.drawArrays(gl.TRIANGLES, 0, 3);
          if (now - start < seconds * 1000) requestAnimationFrame(step);
          else done({ fps: (intervals.length * 1000) / intervals.reduce((a, b) => a + b, 0), intervals });
        };
        requestAnimationFrame(step);
      }),
    size,
    seconds,
  );
  await page.close();
  return result;
}

/** Waits until picture `index` is held and no travel runs. On a timeout the error carries the piece's state. */
async function settleOn(page, index) {
  try {
    await page.waitForFunction(
      (index) => !window.__hero.hooks.state.travelling && window.__hero.hooks.state.picture === index,
      { timeout: 20000 },
      index,
    );
  } catch (error) {
    const state = await page.evaluate(() => {
      const { time, picture, travelling, progress, particles, frames } = window.__hero.hooks.state;
      return { time, picture, travelling, progress, particles, frames, hidden: document.hidden };
    });
    throw new Error(`${page.url()}: picture ${index} not held after 20 s, state ${JSON.stringify(state)}`, { cause: error });
  }
}

/** Every case on one page. Returns { info, floor, cases: [{ name, grains, result }], errors }. */
async function runPage(browser, url) {
  const page = await browser.newPage();
  await page.setViewport({ width: 1440, height: 900, deviceScaleFactor: 2 });
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  await page.goto(url, { waitUntil: 'networkidle0', timeout: 60000 });
  await page.waitForFunction(
    () => window.__hero?.hooks?.state.ready && window.__hero.hooks.state.built === window.__hero.hooks.pictures.length,
    { timeout: 30000 },
  );
  const info = await page.evaluate(() => ({
    renderer: window.__hero.handle.info.renderer,
    pictures: window.__hero.hooks.pictures,
    stage: window.__hero.hooks.state.stage,
    shown: window.__hero.hooks.state.shown,
  }));
  const cases = [];

  await page.evaluate(() => window.__hero.handle.setPaused(true));
  const bare = await floor(browser, { width: info.stage.width, height: info.stage.height }, options.seconds);
  await page.bringToFront();
  await page.evaluate(() => window.__hero.handle.setPaused(false));

  for (let index = 0; index < info.pictures.length; index++) {
    await page.evaluate((index) => {
      window.__hero.hooks.pin(null);
      window.__hero.hooks.show(index);
    }, index);
    await settleOn(page, index);
    await sleep(500);
    cases.push({ name: `held ${info.pictures[index]}`, grains: info.shown[index], result: await measure(page, options.seconds) });
  }

  // The middle of every travel, held there (the clock is frozen, every frame
  // is drawn in full): each picture to the next, and the last back to the first.
  const count = info.pictures.length;
  for (let from = 0; count > 1 && from < count; from++) {
    const to = (from + 1) % count;
    if (count === 2 && from === 1) break;
    await page.evaluate((from, to) => window.__hero.hooks.travel(from, to, 0.5), from, to);
    await sleep(300);
    cases.push({
      name: `travel ${info.pictures[from]} to ${info.pictures[to]}`,
      grains: Math.max(info.shown[from], info.shown[to]),
      result: await measure(page, options.seconds),
    });
    await page.evaluate(() => window.__hero.hooks.pin(null));
  }

  // Each picture with the pointer moving through it: the push loop runs.
  const stage = await page.evaluate(() => {
    const canvas = document.querySelector('canvas[data-hero], canvas[data-hero-dev]');
    const box = canvas.getBoundingClientRect();
    const s = window.__hero.hooks.state.stage;
    return { x: box.left + s.cx, y: box.top + s.cy, r: s.unit * 0.62 };
  });
  for (let index = 0; index < count; index++) {
    await page.evaluate((index) => window.__hero.hooks.show(index), index);
    await settleOn(page, index);
    let moving = true;
    const sweep = async () => {
      for (let k = 0; moving; k++) {
        const t = k / 30;
        await page.mouse.move(stage.x + Math.cos(t * 2.1) * stage.r * 1.1, stage.y + Math.sin(t * 2.9) * stage.r * 0.9);
        await sleep(8);
      }
    };
    const result = await measure(page, options.seconds, () => {
      const done = sweep();
      setTimeout(() => (moving = false), options.seconds * 1000 - 50);
      return done;
    });
    cases.push({ name: `${info.pictures[index]} + pointer`, grains: info.shown[index], result });
    await page.mouse.move(4, 4);
    await sleep(300);
  }
  await page.close();
  return { info, floor: bare, cases, errors };
}

const runs = { off: new Map(), on: new Map() };
for (const mode of ['off', 'on']) {
  const browser = await launch(mode === 'off');
  try {
    for (const url of options.urls) runs[mode].set(url, await runPage(browser, url));
  } finally {
    await browser.close();
  }
}

for (const url of options.urls) {
  const off = runs.off.get(url);
  const on = runs.on.get(url);
  const { info } = off;
  const software = /swiftshader|software|llvmpipe/i.test(info.renderer);
  console.log(`\n${url}  1440x900 @2x  stage ${Math.round(info.stage.width)}x${Math.round(info.stage.height)} CSS px, unit ${info.stage.unit.toFixed(1)} px`);
  console.log(`WebGL renderer: ${info.renderer}${software ? '  (SOFTWARE RENDERING: numbers do not reflect the GPU)' : ''}`);
  console.log(
    ['case'.padEnd(24), 'fps'.padStart(6), 'dt p50'.padStart(8), 'dt p95'.padStart(8), 'dt p99'.padStart(8), 'js p50'.padStart(8), 'js p95'.padStart(8), 'js off'.padStart(8), 'grains'.padStart(8)].join(''),
  );
  console.log(
    [
      'bare canvas (floor)'.padEnd(24),
      fixed(off.floor.fps, 0).padStart(6),
      fixed(quantile(off.floor.intervals, 0.5)).padStart(8),
      fixed(quantile(off.floor.intervals, 0.95)).padStart(8),
      fixed(quantile(off.floor.intervals, 0.99)).padStart(8),
    ].join(''),
  );
  off.cases.forEach((item, i) => {
    const normal = on.cases[i]?.result;
    console.log(
      [
        item.name.padEnd(24),
        fixed(item.result.fps, 0).padStart(6),
        fixed(quantile(item.result.intervals, 0.5)).padStart(8),
        fixed(quantile(item.result.intervals, 0.95)).padStart(8),
        fixed(quantile(item.result.intervals, 0.99)).padStart(8),
        fixed(normal ? quantile(normal.script, 0.5) : NaN, 3).padStart(8),
        fixed(normal ? quantile(normal.script, 0.95) : NaN, 3).padStart(8),
        fixed(quantile(item.result.script, 0.5), 2).padStart(8),
        String(item.grains).padStart(8),
      ].join(''),
    );
  });
  const errors = [...off.errors, ...on.errors];
  if (errors.length) console.log(`console errors: ${errors.join(' | ')}`);
}
console.log(
  '\nfps, dt: frames per second and ms between frames with the frame limit off. js: ms of script per frame at the normal frame rate.' +
    '\njs off: the same with the limit off, where the draw call waits for the busy GPU.' +
    `\nLoad average at the end (1, 5, 15 min): ${loadavg().map((v) => v.toFixed(1)).join(', ')}. Other work on the machine lowers every number.`,
);

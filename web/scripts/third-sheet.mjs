#!/usr/bin/env node
/**
 * Captures of the hero's third picture, in the installed Google Chrome with
 * the GPU. Needs the dev server (window.__hero is set in development only).
 *
 *   node scripts/third-sheet.mjs            the three choices, as below
 *   node scripts/third-sheet.mjs --final    the landing page captures, as below
 *   node scripts/third-sheet.mjs --clear    the clear zone, measured
 *   node scripts/third-sheet.mjs --travel   moments of every travel and of the opening gather, as below
 *
 * Default: for each choice (ring, ribbon, plume), from dev/hero-third.html
 * (one picture alone, held, at its size and place on the landing page), into
 * .hallmark/shots/v5/third/<key>/:
 *   held.png           1440x900 at pixel ratio 2, the picture held
 *   held-390.png       390x844 at pixel ratio 2
 *   motion-1..6.png    six frames 500 ms apart on the piece's clock while the dust drifts off
 *   pointer-1.png      a pointer pass through the picture, as the pointer leaves it
 *   pointer-2.png      0.6 s later, the grains easing home
 * and in .hallmark/shots/v5/third/:
 *   sequence-<key>.png the sphere, the symbol and the choice side by side at the same scale
 *   sheet.png          the sphere, the symbol and the three choices at the same scale
 *
 * --final: into .hallmark/shots/v5/third/final/:
 *   <picture>-<w>x<h>.png   each picture held on the landing page at 390x844,
 *                           1440x900 and 1440x600 (pixel ratio 2)
 *   travel-<from>-<to>.png  two moments of travel on the landing page at 1440x900
 *   pointer-1.png, pointer-2.png  a pointer pass through the ring on the landing page
 *   option-<key>.png        each choice held at 1440x900 with the header and
 *                           the words, from dev/hero-third.html?words
 *
 * --travel: into .hallmark/shots/v5/third/final/travel/: the object at
 * several moments of each travel on the landing page (sphere to symbol,
 * symbol to ring, ring to sphere) and of the opening gather, one PNG per
 * moment and one sheet per travel (sheet-<from>-<to>.png, sheet-gather.png),
 * and the same travels with the ribbon and the plume as the third picture
 * (dev/hero-third.html?cycle). The Threads horizon behind the object is
 * hidden, so only the grains show.
 *
 * --clear: on the landing page at every viewport the brief lists, with each
 * picture held at three moments of its spray, the middle of every travel and
 * a pointer pass through each picture, finds the visible grain nearest to
 * the header, the words (the hero title, the buttons are under it) and the
 * canvas edges, from the captured pixels. Prints the distances in CSS px and
 * fails when any is under 24. The Threads horizon that runs across the hero
 * is hidden for this, so only the grains are measured.
 *
 * The piece's clock is pinned for every still, so each one is exactly what a
 * visitor sees at that moment. Prints the WebGL renderer once.
 *
 * Options:
 *   --base <url>     dev server (default http://localhost:5180)
 *   --only <keys>    comma separated choices (default all three)
 *   --headed         a visible window, placed off to the side, where headless
 *                    Chrome only has software rendering
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import puppeteer from 'puppeteer-core';

const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const CHOICES = ['ring', 'ribbon', 'plume'];
const OUT = resolve(dirname(fileURLToPath(import.meta.url)), '../.hallmark/shots/v5/third');
const HELD_AT = 9; // s on the piece's clock: well after the opening gather
const CROP = 1.25; // half side of a crop, in picture units around the object's centre
const CLEAR = 24; // CSS px the brief keeps empty (part E point 2)
const VIEWPORTS = [
  [360, 740],
  [390, 844],
  [768, 1024],
  [1024, 768],
  [1280, 720],
  [1440, 600],
  [1440, 900],
  [1920, 1080],
  [2560, 1440],
];

const options = { base: 'http://localhost:5180', only: CHOICES, headed: false, mode: 'sheet' };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  const arg = argv[i];
  const next = () => argv[++i] ?? '';
  if (arg === '--base') options.base = next().replace(/\/$/, '');
  else if (arg === '--only') options.only = next().split(',').filter(Boolean);
  else if (arg === '--headed') options.headed = true;
  else if (arg === '--final') options.mode = 'final';
  else if (arg === '--clear') options.mode = 'clear';
  else if (arg === '--travel') options.mode = 'travel';
  else throw new Error(`unknown option ${arg}`);
}
for (const key of options.only) if (!CHOICES.includes(key)) throw new Error(`unknown choice ${key}`);

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: !options.headed,
  defaultViewport: null,
  args: [
    '--use-angle=metal',
    '--enable-gpu',
    '--ignore-gpu-blocklist',
    '--enable-unsafe-webgpu',
    '--enable-features=Vulkan,WebGPU',
    '--hide-scrollbars',
    '--disable-background-timer-throttling',
    '--disable-renderer-backgrounding',
    '--disable-backgrounding-occluded-windows',
    ...(options.headed ? ['--window-position=2400,80', '--window-size=1440,1000'] : []),
  ],
});

let renderer = '';
const errors = [];

/** Opens `path` at a viewport and waits until every picture is built and gathered. */
async function openPage(path, width, height, scale = 2) {
  const page = await browser.newPage();
  page.on('pageerror', (error) => errors.push(`${path} ${width}: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(`${path} ${width}: ${message.text()}`);
  });
  await page.setViewport({ width, height, deviceScaleFactor: scale });
  await page.goto(`${options.base}${path}`, { waitUntil: 'networkidle0', timeout: 60000 });
  await page.waitForFunction(
    () => window.__hero?.hooks?.state.ready && window.__hero.hooks.state.built === window.__hero.hooks.pictures.length,
    { timeout: 60000 },
  );
  await page.evaluate(() => document.fonts.ready);
  await sleep(200);
  if (!renderer) renderer = await page.evaluate(() => window.__hero.handle.info.renderer);
  return page;
}

/** Opens one picture alone on dev/hero-third.html, pinned at HELD_AT. */
async function open(kind, width, height, extra = '') {
  const page = await openPage(`/dev/hero-third.html?pick=${kind}${extra}`, width, height);
  await pin(page, HELD_AT);
  return page;
}

/** Freezes the piece's clock and waits for two frames, so the canvas shows that moment. */
async function pin(page, seconds) {
  await page.evaluate((seconds) => window.__hero.hooks.pin(seconds), seconds);
  await frames(page);
}

const frames = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));

/** Sends the piece to picture `index`, waits until it is held, then pins the clock at `seconds` past that. */
async function hold(page, index, seconds = 0) {
  await page.evaluate((index) => {
    window.__hero.hooks.pin(null);
    window.__hero.hooks.show(index);
  }, index);
  try {
    await page.waitForFunction(
      (index) => !window.__hero.hooks.state.travelling && window.__hero.hooks.state.picture === index,
      { timeout: 30000 },
      index,
    );
  } catch (error) {
    const state = await page.evaluate(() => {
      const { time, picture, travelling, progress, frames } = window.__hero.hooks.state;
      return { time, picture, travelling, progress, frames, hidden: document.hidden, size: [innerWidth, innerHeight] };
    });
    throw new Error(`picture ${index} not held after 30 s, state ${JSON.stringify(state)}`, { cause: error });
  }
  const now = await page.evaluate(() => window.__hero.hooks.state.time);
  await pin(page, now + 0.5 + seconds);
}

/** The object's centre and one picture unit, in page CSS px. */
async function stageOf(page) {
  return page.evaluate(() => {
    const box = document.querySelector('canvas[data-hero]').getBoundingClientRect();
    const s = window.__hero.hooks.state;
    return { x: box.left + s.stage.cx, y: box.top + s.stage.cy, unit: s.stage.unit, shown: s.shown };
  });
}

/** A square around the object, the same size in picture units for every picture. */
async function crop(page) {
  const stage = await stageOf(page);
  const half = CROP * stage.unit;
  return page.screenshot({ clip: { x: stage.x - half, y: stage.y - half, width: 2 * half, height: 2 * half }, encoding: 'base64' });
}

/**
 * Moves the pointer once through the picture, about half a second from side
 * to side through its centre, then pins the clock `after` seconds past the
 * end of the pass for each capture in turn. `shoot(k)` captures moment k.
 */
async function pointerPass(page, after, shoot) {
  const stage = await stageOf(page);
  await page.evaluate(() => window.__hero.hooks.pin(null));
  await sleep(400);
  const r = 0.62 * stage.unit;
  const from = { x: stage.x - 1.15 * r, y: stage.y + 0.3 * r };
  const to = { x: stage.x + 1.15 * r, y: stage.y - 0.2 * r };
  await page.mouse.move(from.x - 30, from.y + 8);
  await sleep(120);
  const start = await page.evaluate(() => window.__hero.hooks.state.time);
  const steps = 24;
  for (let k = 0; k <= steps; k++) {
    await page.mouse.move(from.x + ((to.x - from.x) * k) / steps, from.y + ((to.y - from.y) * k) / steps);
  }
  const end = await page.evaluate(() => window.__hero.hooks.state.time);
  await page.mouse.move(to.x + 400, to.y - 400); // off the stage, still
  // The pinned clock freezes every push at that moment of its rise and settle.
  let pushing = 0;
  for (let k = 0; k < after.length; k++) {
    await pin(page, end + after[k]);
    if (k === 0) pushing = await page.evaluate(() => window.__hero.hooks.state.pushing);
    await shoot(k);
  }
  return { seconds: end - start, pushing };
}

/** Lays square images side by side on the page ground, `size` CSS px each, and saves one PNG. */
async function compose(path, tiles, columns, scale, size) {
  const page = await browser.newPage();
  await page.setViewport({ width: columns * (size + 16) + 16, height: 200, deviceScaleFactor: scale });
  const cells = tiles
    .map(({ label, data }) => `<figure><img src="data:image/png;base64,${data}" alt=""><figcaption>${label}</figcaption></figure>`)
    .join('');
  await page.setContent(
    `<!doctype html><style>
      body{margin:0;padding:16px;background:#050508;color:#b9b9bb;font:13px/1.4 system-ui,sans-serif}
      main{display:grid;grid-template-columns:repeat(${columns},${size}px);gap:16px}
      figure{margin:0}img{display:block;width:${size}px;height:${size}px;outline:1px solid #2c3038}
      figcaption{margin-top:6px}
    </style><main>${cells}</main>`,
    { waitUntil: 'load' },
  );
  await page.screenshot({ path, fullPage: true });
  await page.close();
}

// --- The three choices --------------------------------------------------------

async function sheet() {
  mkdirSync(OUT, { recursive: true });
  const crops = {};
  const report = [];
  for (const kind of ['sphere', 'symbol']) {
    const page = await open(kind, 1440, 900);
    crops[kind] = await crop(page);
    await page.close();
  }
  for (const key of options.only) {
    const dir = `${OUT}/${key}`;
    mkdirSync(dir, { recursive: true });
    const page = await open(key, 1440, 900);
    const stage = await stageOf(page);
    await page.screenshot({ path: `${dir}/held.png` });
    crops[key] = await crop(page);
    for (let k = 0; k < 6; k++) {
      await pin(page, HELD_AT + 0.5 * k);
      await page.screenshot({ path: `${dir}/motion-${k + 1}.png` });
    }
    const pass = await pointerPass(page, [0.1, 0.7], (k) => page.screenshot({ path: `${dir}/pointer-${k + 1}.png` }));
    await page.close();

    const phone = await open(key, 390, 844);
    await phone.screenshot({ path: `${dir}/held-390.png` });
    await phone.close();

    await compose(
      `${OUT}/sequence-${key}.png`,
      ['sphere', 'symbol', key].map((label) => ({ label, data: crops[label] })),
      3,
      2,
      Math.round(2 * CROP * stage.unit), // the crops' own size: one device px per captured px
    );
    report.push(`${key.padEnd(7)} grains ${String(stage.shown[0]).padStart(6)}  unit ${stage.unit.toFixed(1)} px  pointer pass ${pass.seconds.toFixed(2)} s, ${pass.pushing} samples pushing`);
  }
  if (options.only.length === CHOICES.length) {
    await compose(
      `${OUT}/sheet.png`,
      ['sphere', 'symbol', ...CHOICES].map((label) => ({ label, data: crops[label] })),
      5,
      1,
      300,
    );
  }
  writeFileSync(`${OUT}/renderer.txt`, `${renderer}\n`);
  for (const line of report) console.log(line);
  console.log(`saved under ${OUT}`);
}

// --- The landing page -----------------------------------------------------------

async function final() {
  const dir = `${OUT}/final`;
  mkdirSync(dir, { recursive: true });
  const saved = [];
  const shot = async (page, name) => {
    await page.screenshot({ path: `${dir}/${name}` });
    saved.push(name);
  };
  for (const [width, height] of [
    [390, 844],
    [1440, 900],
    [1440, 600],
  ]) {
    const page = await openPage('/', width, height);
    const pictures = await page.evaluate(() => window.__hero.hooks.pictures);
    for (let index = 0; index < pictures.length; index++) {
      await hold(page, index, 4);
      await shot(page, `${pictures[index]}-${width}x${height}.png`);
    }
    if (width === 1440 && height === 900) {
      // Two moments of travel: the symbol giving way to the ring, and the ring to the sphere.
      for (const [from, to, progress] of [
        [1, 2, 0.4],
        [2, 0, 0.4],
      ]) {
        await page.evaluate((from, to, progress) => window.__hero.hooks.travel(from, to, progress), from, to, progress);
        await frames(page);
        await shot(page, `travel-${pictures[from]}-${pictures[to]}.png`);
      }
      await hold(page, pictures.indexOf('ring'), 2);
      await pointerPass(page, [0.1, 0.7], (k) => shot(page, `pointer-${k + 1}.png`));
    }
    await page.close();
  }
  for (const key of CHOICES) {
    const page = await open(key, 1440, 900, '&words');
    await shot(page, `option-${key}.png`);
    await page.close();
  }
  writeFileSync(`${dir}/renderer.txt`, `${renderer}\n`);
  console.log(`saved under ${dir}:\n  ${saved.join('\n  ')}`);
}

// --- Travel and gather -------------------------------------------------------------

const MOMENTS = [0.15, 0.2, 0.3, 0.4, 0.45, 0.5, 0.6, 0.75];
const GATHER_MOMENTS = [0.1, 0.25, 0.5, 0.75];

async function travels() {
  const dir = `${OUT}/final/travel`;
  mkdirSync(dir, { recursive: true });
  const saved = [];
  const sheets = [
    { path: '/', thirds: null },
    ...options.only.filter((key) => key !== 'ring').map((key) => ({ path: `/dev/hero-third.html?pick=${key}&cycle`, thirds: key })),
  ];
  for (const { path, thirds } of sheets) {
    const page = await openPage(path, 1440, 900);
    await page.addStyleTag({ content: '.hero__horizon{display:none !important}' });
    await page.mouse.move(2, 890);
    const pictures = await page.evaluate(() => window.__hero.hooks.pictures);
    const unit = (await stageOf(page)).unit;
    const size = Math.round(2 * CROP * unit);
    const run = async (name, moments, set) => {
      const tiles = [];
      for (const progress of moments) {
        const ok = await set(progress);
        if (!ok) throw new Error(`${path}: could not hold ${name} at ${progress}`);
        await frames(page);
        const data = await crop(page);
        const file = `${name}-${String(progress).replace('.', '')}.png`;
        writeFileSync(`${dir}/${file}`, Buffer.from(data, 'base64'));
        tiles.push({ label: `${name} ${progress}`, data });
      }
      await compose(`${dir}/sheet-${name}.png`, tiles, 4, 1, Math.min(size, 420));
      saved.push(`sheet-${name}.png`);
    };
    if (!thirds) {
      await run('gather', GATHER_MOMENTS, (progress) => page.evaluate((progress) => window.__hero.hooks.gather(progress), progress));
    }
    for (let from = 0; from < pictures.length; from++) {
      const to = (from + 1) % pictures.length;
      // With another third picture only the travels to and from it.
      if (thirds && pictures[from] !== thirds && pictures[to] !== thirds) continue;
      await run(`${pictures[from]}-${pictures[to]}`, MOMENTS, (progress) =>
        page.evaluate((from, to, progress) => window.__hero.hooks.travel(from, to, progress), from, to, progress),
      );
    }
    await page.close();
  }
  writeFileSync(`${OUT}/final/renderer.txt`, `${renderer}\n`);
  console.log(`saved under ${dir}:\n  ${saved.join('\n  ')}`);
}

// --- The clear zone -------------------------------------------------------------

/**
 * The visible grain nearest to each line, from a capture of the canvas. A
 * pixel counts as a visible grain when any channel is more than `above`
 * levels over the ground (#050508). Distances in CSS px, Infinity when no
 * grain is visible.
 */
async function nearest(page, above = 4) {
  const lines = await page.evaluate(() => {
    const canvas = document.querySelector('canvas[data-hero]').getBoundingClientRect();
    const header = document.querySelector('[data-site-header]').getBoundingClientRect();
    const title = document.querySelector('#hero-title').getBoundingClientRect();
    return {
      canvas: { x: canvas.left, y: canvas.top, width: canvas.width, height: canvas.height },
      header: header.bottom,
      title: title.top,
    };
  });
  const { canvas } = lines;
  const data = await page.screenshot({ clip: canvas, encoding: 'base64' });
  return page.evaluate(
    async (data, lines, above) => {
      const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
      const surface = new OffscreenCanvas(image.width, image.height);
      const context = surface.getContext('2d');
      context.drawImage(image, 0, 0);
      const pixels = context.getImageData(0, 0, image.width, image.height).data;
      const scale = image.width / lines.canvas.width;
      const ground = [5, 5, 8];
      const out = { header: Infinity, words: Infinity, left: Infinity, right: Infinity, top: Infinity, bottom: Infinity, lit: 0 };
      for (let row = 0; row < image.height; row++) {
        for (let col = 0; col < image.width; col++) {
          const o = (row * image.width + col) * 4;
          if (pixels[o] - ground[0] <= above && pixels[o + 1] - ground[1] <= above && pixels[o + 2] - ground[2] <= above) continue;
          out.lit++;
          // The pixel's own edges, in page CSS px.
          const x0 = lines.canvas.x + col / scale;
          const x1 = lines.canvas.x + (col + 1) / scale;
          const y0 = lines.canvas.y + row / scale;
          const y1 = lines.canvas.y + (row + 1) / scale;
          out.header = Math.min(out.header, y0 - lines.header);
          out.words = Math.min(out.words, lines.title - y1);
          out.left = Math.min(out.left, x0 - lines.canvas.x);
          out.right = Math.min(out.right, lines.canvas.x + lines.canvas.width - x1);
          out.top = Math.min(out.top, y0 - lines.canvas.y);
          out.bottom = Math.min(out.bottom, lines.canvas.y + lines.canvas.height - y1);
        }
      }
      return out;
    },
    data,
    lines,
    above,
  );
}

async function clear() {
  const rows = [];
  let worst = Infinity;
  for (const [width, height] of VIEWPORTS) {
    const scale = width <= 400 ? 2 : 1;
    const page = await openPage('/', width, height, scale);
    await page.addStyleTag({ content: '.hero__horizon{display:none !important}' });
    const pictures = await page.evaluate(() => window.__hero.hooks.pictures);
    const unit = await page.evaluate(() => window.__hero.hooks.state.stage.unit);
    const cases = [];
    const measure = async (name) => cases.push({ name, ...(await nearest(page)) });
    for (let index = 0; index < pictures.length; index++) {
      for (const seconds of [0, 4, 8]) {
        await hold(page, index, seconds);
        await measure(`${pictures[index]} held +${seconds} s`);
      }
    }
    for (let from = 0; from < pictures.length; from++) {
      const to = (from + 1) % pictures.length;
      for (const progress of [0.3, 0.5, 0.7]) {
        await page.evaluate((from, to, progress) => window.__hero.hooks.travel(from, to, progress), from, to, progress);
        await frames(page);
        await measure(`${pictures[from]} to ${pictures[to]} ${progress}`);
      }
      await page.evaluate(() => window.__hero.hooks.pin(null));
    }
    for (let index = 0; index < pictures.length; index++) {
      await hold(page, index, 1);
      await pointerPass(page, [0.15], () => measure(`${pictures[index]} + pointer`));
    }
    await page.close();
    const keys = ['header', 'words', 'left', 'right', 'top', 'bottom'];
    const least = Object.fromEntries(keys.map((key) => [key, Math.min(...cases.map((item) => item[key]))]));
    const low = Math.min(...Object.values(least));
    worst = Math.min(worst, low);
    const tight = cases.filter((item) => keys.some((key) => item[key] < CLEAR)).map((item) => item.name);
    rows.push(
      `${`${width}x${height}`.padEnd(10)} @${scale}  unit ${unit.toFixed(1).padStart(5)}  nearest visible grain, CSS px: ` +
        keys.map((key) => `${key} ${least[key].toFixed(1)}`).join('  ') +
        (tight.length ? `  UNDER ${CLEAR} in: ${tight.join(', ')}` : ''),
    );
  }
  for (const row of rows) console.log(row);
  console.log(`\nA visible grain is a pixel more than 4 levels over the ground (#050508) in any channel.`);
  console.log(`Least distance over every viewport and case: ${worst.toFixed(1)} CSS px (the brief asks for ${CLEAR}).`);
  if (worst < CLEAR) process.exitCode = 1;
}

if (options.mode === 'final') await final();
else if (options.mode === 'clear') await clear();
else if (options.mode === 'travel') await travels();
else await sheet();
await browser.close();

console.log(`WebGL renderer: ${renderer}${/swiftshader|software|llvmpipe/i.test(renderer) ? '  (SOFTWARE RENDERING)' : ''}`);
if (errors.length) {
  console.log(`console errors:\n  ${errors.join('\n  ')}`);
  process.exitCode = 1;
}

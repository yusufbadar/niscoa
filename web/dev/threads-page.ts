/**
 * Threads placements on a copy of the landing page, so they can be judged
 * side by side. Development only. Each dev/threads-<key>.html names its
 * placements on the html element (data-threads="horizon thread" and so on):
 *
 *   horizon  one bundle straight across the hero at the height of the grain
 *            object, tight at both edges of the page, opening gently around
 *            the object in the middle. It sits over the grain canvas with a
 *            lighten blend, so lit grains win and the threads read as passing
 *            behind and through the object.
 *   under    a band under the two hero buttons, tight in the middle and
 *            fraying out toward both edges, in the space above the fold.
 *   thread   the under motif again, smaller and quieter, as a divider in the
 *            gap above a section.
 *
 * The page is the live index.html from the dev server (its body, scripts
 * left out) with the real landing.css and the real main.ts, so the hero, the
 * islands and every section are what the landing page has today. Threads is
 * mounted by the page's own island loader (src/landing/islands.ts) from
 * placeholders added here, the way the page would declare them.
 *
 * Each strand is two mirrored halves: the component is tight at one end and
 * frays toward the other, so two halves make a bundle that is tight at both
 * edges (horizon) or in the middle (under, thread). One island draws one half
 * and the browser reflects it (see strand()). Pointer effects are off,
 * because the mirrored half would show them on the wrong side, and calm
 * comes first.
 *
 * Query: ?threads=off  the same page with no Threads (for timing).
 *        ?halves=2     two canvases per strand even where one would do.
 *        ?blend=off    no lighten blend over the grains (for timing).
 *        ?mask=off     no CSS masks and no blend (for timing).
 */
import type { HeroDevHooks, HeroHandle } from '../src/landing/hero';
import { stageFor, type Stage } from '../src/landing/hero/layout';
import { BOX } from '../src/landing/hero/pictures';
import type { ThreadsIslandConfig } from '../src/landing/islands/motion';

declare global {
  interface Window {
    __hero?: { handle: HeroHandle; hooks?: HeroDevHooks };
  }
}

type Placement = 'horizon' | 'under' | 'thread';
const PLACEMENTS: readonly Placement[] = ['horizon', 'under', 'thread'];

const params = new URLSearchParams(window.location.search);

/** One canvas per strand, mirrored by the browser (?halves=2 forces two canvases). */
const REFLECT = CSS.supports('-webkit-box-reflect', 'right') && params.get('halves') !== '2';

/** CSS px kept clear of words and buttons (as the hero's clear zone). */
const CLEAR = 24;

/* --- Settings ---------------------------------------------------------------
   The owner's pasted values are the start (#ffffff, 81 lines, thickness 0.9,
   softness 1, amplitude 1, distance 0.1, waves 1.1, speed 1, split 0.06,
   fray 0.4, angle -1, taper 1, brightness 1, parting 0, fade 0.25, pointer
   on). Changed for calm, monochrome threads in the page palette: #f5f5f7
   with the outer threads toward #b9b9bb or #707684, slow, fewer lines,
   straight (angle 0), no pointer.

   The component sizes its lines from the box's shape (a short wide box
   gives thin lines, a tall narrow one thick lines), so thickness and
   softness are not fixed here. Each look names a line width and a blur in
   CSS px, and weigh() turns them into thickness and softness for the box. */

interface Look {
  props: Omit<ThreadsIslandConfig, 'thickness' | 'softness'>;
  /** Half width of the brightest thread, CSS px. */
  line: number;
  /** Extra half width of the outer threads where they fray, CSS px. */
  blur: number;
}

const HORIZON: Look = {
  line: 1.6,
  blur: 1.8,
  props: {
    color: '#f5f5f7',
    accentColor: '#b9b9bb',
    lineCount: 28,
    amplitude: 0.8,
    distance: 0.025,
    waves: 0.8,
    speed: 0.22,
    split: 0.2,
    fray: 0.45,
    angle: 0,
    taper: 0.75,
    brightness: 1.3,
    parting: 0,
    enableMouseInteraction: false,
    fade: 0.3,
    opacity: 0.7,
  },
};

const UNDER: Look = {
  line: 0.75,
  blur: 0.4,
  props: {
    color: '#f5f5f7',
    accentColor: '#b9b9bb',
    lineCount: 32,
    amplitude: 1.8,
    distance: 0.02,
    waves: 0.8,
    speed: 0.22,
    split: 0.12,
    fray: 0.5,
    angle: 0,
    taper: 0.5,
    brightness: 1.5,
    parting: 0,
    enableMouseInteraction: false,
    fade: 0,
    opacity: 0.85,
  },
};

const DIVIDER: Look = {
  line: 0.65,
  blur: 0.4,
  props: {
    ...UNDER.props,
    accentColor: '#707684',
    lineCount: 24,
    amplitude: 1.6,
    speed: 0.16,
    split: 0.18,
    taper: 0.55,
    opacity: 0.65,
  },
};

/**
 * Sections that get a divider in the gap above their heading. One: a second
 * one above #wallets would share the window with the first (they are about
 * 620 px apart at 1440x900), and lower down the candle chart and the footer
 * wordmark already move. At most one moving thing in view besides the hero.
 */
const DIVIDER_HOSTS = ['#security'];

/* --- Markup -------------------------------------------------------------- */

/**
 * A strand. `tight` says where the bundle is gathered: at both outer edges,
 * or in the middle. Where the browser can reflect a box (-webkit-box-reflect:
 * Chrome, Edge, Safari), one Threads island draws one half and the browser
 * shows its mirror image as the other half: one canvas, one WebGL context.
 * Elsewhere two islands sit side by side, one mirrored with a transform, with
 * different seeds. Props are written by weigh() once the box has its size.
 */
function strand(kind: Placement, tight: 'edges' | 'middle'): HTMLElement {
  const box = document.createElement('div');
  box.className = `threads-strand threads-strand--${kind}`;
  box.dataset.tight = tight;
  box.dataset.mode = REFLECT ? 'reflect' : 'halves';
  box.setAttribute('aria-hidden', 'true');
  const island = (side: 'start' | 'end'): HTMLElement => {
    const half = document.createElement('div');
    half.className = `island threads-strand__half threads-strand__half--${side}`;
    half.dataset.islandName = 'threads';
    return half;
  };
  if (REFLECT) {
    // The component is tight at its left end: that end goes to the edge
    // (edges) or to the middle (middle), and the reflection fills the rest.
    const cell = document.createElement('div');
    cell.className = 'threads-strand__cell';
    cell.append(island(tight === 'edges' ? 'start' : 'end'));
    box.append(cell);
  } else {
    box.append(island('start'), island('end'));
  }
  return box;
}

/**
 * Writes each half's props for its present size. Threads draws a line
 * 3.5 * thickness device px wide (half width) for every
 * min(1, height / width) of its canvas, and blurs it by 10 * softness for
 * the same, at up to 2 device px per CSS px and at most 1920 device px on
 * the long side. Only before the island mounts: the loader reads props once.
 */
function weigh(box: HTMLElement, look: Look): void {
  if (box.dataset.placed === undefined) return;
  box.querySelectorAll<HTMLElement>('.threads-strand__half').forEach((half, index) => {
    if (half.dataset.island !== undefined) return;
    const width = Math.max(1, half.clientWidth);
    const height = Math.max(1, half.clientHeight);
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const longest = Math.max(width, height) * ratio;
    const scale = longest > 1920 ? (ratio * 1920) / longest : ratio;
    const across = Math.min(1, height / width);
    const props: ThreadsIslandConfig = {
      ...look.props,
      thickness: (look.line * scale) / (3.5 * across),
      softness: (look.blur * scale) / (10 * across),
      seed: index === 0 ? 0 : 3,
    };
    half.dataset.islandProps = JSON.stringify(props);
  });
}

/** Copies the landing page's body (without its scripts) from the dev server. */
async function copyLandingPage(): Promise<void> {
  const response = await fetch('/', { headers: { accept: 'text/html' } });
  if (!response.ok) throw new Error(`threads dev page: index.html answered ${response.status}`);
  const page = new DOMParser().parseFromString(await response.text(), 'text/html');
  const fragment = document.createDocumentFragment();
  for (const node of [...page.body.childNodes]) {
    if (node.nodeName === 'SCRIPT') continue;
    fragment.append(document.importNode(node, true));
  }
  document.body.prepend(fragment);
}

/* --- Layout -------------------------------------------------------------- */

const readNumber = (style: CSSStyleDeclaration, name: string, fallback: number): number => {
  const value = Number.parseFloat(style.getPropertyValue(name));
  return Number.isFinite(value) ? value : fallback;
};

/**
 * The hero's stage in canvas CSS px: from the running hero when its
 * development hooks are there, else with the same function and inputs the
 * hero uses (src/landing/hero/layout.ts).
 */
function heroStage(): Stage | undefined {
  const live = window.__hero?.hooks?.state.stage;
  if (live) return live;
  const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-hero]');
  if (!canvas) return undefined;
  const rect = canvas.getBoundingClientRect();
  const header = document.querySelector('[data-site-header]');
  const title = document.querySelector('#hero-title');
  const style = getComputedStyle(canvas);
  let headerEdge = 0;
  if (header) {
    const box = header.getBoundingClientRect();
    headerEdge = window.scrollY > 0 ? box.height : box.bottom + window.scrollY;
  }
  return stageFor({
    width: rect.width,
    height: rect.height,
    top: headerEdge - (rect.top + window.scrollY),
    bottom: title ? title.getBoundingClientRect().top - rect.top : rect.height,
    unitShare: readNumber(style, '--hero-unit', 0.36),
    place: readNumber(style, '--hero-place', 0.5),
  });
}

/** Horizon: centred on the object, as tall as the stage allows around it. */
function placeHorizon(box: HTMLElement): void {
  const stage = heroStage();
  if (!stage || stage.unit <= 0) return;
  const radius = BOX * stage.unit;
  const half = Math.max(0, Math.min(radius * 1.7, stage.cy - stage.top, stage.bottom - stage.cy));
  box.style.setProperty('--threads-top', `${stage.cy - half}px`);
  box.style.setProperty('--threads-height', `${2 * half}px`);
  box.style.setProperty('--threads-radius', `${radius}px`);
  box.dataset.placed = '';
}

/**
 * Under: in the space between the buttons and the bottom of the hero, so it
 * shows above the fold, a little past the middle of that space, never
 * closer than 12 px to the buttons and, where there is room, inside the hero.
 */
function placeUnder(box: HTMLElement): void {
  const hero = document.querySelector('.hero');
  const actions = document.querySelector('.hero__actions');
  if (!hero || !actions) return;
  const heroBox = hero.getBoundingClientRect();
  const below = actions.getBoundingClientRect().bottom - heroBox.top;
  const centre = below + Math.max(36, (heroBox.height - below) / 2 + 12);
  const half = Math.min(48, centre - below - 12, Math.max(24, heroBox.height - centre));
  box.style.setProperty('--threads-top', `${centre - half}px`);
  box.style.setProperty('--threads-height', `${2 * half}px`);
  box.dataset.placed = '';
}

/** Thread: centred in the gap above the host section's heading, 24 px clear of both sides. */
function placeDivider(box: HTMLElement): void {
  const host = box.parentElement;
  if (!host) return;
  const gap = Number.parseFloat(getComputedStyle(host).paddingBlockStart) || 0;
  const height = Math.max(0, Math.min(72, gap - 2 * CLEAR));
  box.style.setProperty('--threads-top', `${(gap - height) / 2}px`);
  box.style.setProperty('--threads-height', `${height}px`);
  box.dataset.placed = '';
}

/* --- Start --------------------------------------------------------------- */

const declared = (document.documentElement.dataset.threads ?? '').split(/\s+/);
if (params.get('blend') === 'off') document.documentElement.dataset.threadsBlend = 'off';
if (params.get('mask') === 'off') document.documentElement.dataset.threadsMask = 'off';
const placements = params.get('threads') === 'off' ? [] : PLACEMENTS.filter((name) => declared.includes(name));

await copyLandingPage();

const layouts: Array<() => void> = [];

if (placements.includes('horizon')) {
  const stage = document.querySelector('.hero__stage');
  if (stage) {
    const box = strand('horizon', 'edges');
    stage.append(box);
    layouts.push(() => {
      placeHorizon(box);
      weigh(box, HORIZON);
    });
  }
}

if (placements.includes('under')) {
  const hero = document.querySelector<HTMLElement>('.hero');
  if (hero) {
    hero.classList.add('threads-host');
    const box = strand('under', 'middle');
    hero.append(box);
    layouts.push(() => {
      placeUnder(box);
      weigh(box, UNDER);
    });
  }
}

if (placements.includes('thread')) {
  for (const selector of DIVIDER_HOSTS) {
    const host = document.querySelector<HTMLElement>(selector);
    if (!host) continue;
    host.classList.add('threads-host');
    const box = strand('thread', 'middle');
    host.prepend(box);
    layouts.push(() => {
      placeDivider(box);
      weigh(box, DIVIDER);
    });
  }
}

const layout = (): void => {
  for (const run of layouts) run();
};

// The words move when their font arrives, so the first layout waits for the
// fonts (at most a second): the line weights are fixed when Threads mounts.
await Promise.race([document.fonts?.ready, new Promise((done) => window.setTimeout(done, 1000))]);
layout();

// The page's own script: header, hero, candles and the island loader, which
// mounts the Threads placeholders above with the footer's ShapeWaves.
await import('../src/landing/main');

// Lay out again when anything that moves the lines changes size and once
// the hero is running (its stage is then exact).
const observer = new ResizeObserver(() => requestAnimationFrame(layout));
for (const selector of ['.hero', '.hero__stage', '.hero__actions', '#hero-title', '[data-site-header]']) {
  const element = document.querySelector(selector);
  if (element) observer.observe(element);
}
const waitForHero = (tries: number): void => {
  if (window.__hero?.hooks || tries <= 0) layout();
  else window.setTimeout(() => waitForHero(tries - 1), 100);
};
waitForHero(100);

document.documentElement.dataset.threadsReady = placements.join(' ') || 'none';

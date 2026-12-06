/**
 * Landing page entry. No framework: the page is static HTML and its text
 * works with scripting off. This file only adds small behaviours on top:
 *
 * - the header hairline once the page has scrolled,
 * - the hero's grain piece, loaded after first paint (./hero),
 * - the live candle chart and its colour swatches, loaded when the trading
 *   section nears the screen (./candles),
 * - the React Bits islands (./islands): the Threads horizon through the
 *   hero's object, the Threads divider above the security section and the
 *   footer wordmark.
 *
 * Every heavy part is a dynamic import, so the first load stays small and
 * free of React.
 */
import { mountDeclaredIslands } from './islands';

// Also set by the inline script in index.html, before first paint.
document.documentElement.classList.add('js');

// The header gets its hairline once the page has scrolled.
const header = document.querySelector<HTMLElement>('[data-site-header]');
if (header) {
  const sync = (): void => {
    header.toggleAttribute('data-scrolled', window.scrollY > 0);
  };
  sync();
  window.addEventListener('scroll', sync, { passive: true });
}

/** Runs `run` after the first paint, in idle time when the browser offers it. */
function afterFirstPaint(run: () => void): void {
  requestAnimationFrame(() => {
    if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(run, { timeout: 600 });
    else window.setTimeout(run, 1);
  });
}

// --- Hero --------------------------------------------------------------------

const heroCanvas = document.querySelector<HTMLCanvasElement>('canvas[data-hero]');
if (heroCanvas) {
  afterFirstPaint(() => {
    void import('./hero').then(({ createHero, drawFallback, heroDevHooks }) => {
      // The grains keep clear of the header and of the words under the stage.
      // The stage is written on .hero__stage, where the Threads horizon reads it.
      const avoid = { above: document.querySelector('[data-site-header]'), below: document.querySelector('#hero-title') };
      const hero = createHero(heroCanvas, { avoid, publish: heroCanvas.parentElement });
      if (hero) {
        heroCanvas.dataset.hero = 'live';
        if (import.meta.env.DEV) {
          Object.assign(window, { __hero: { handle: hero, hooks: heroDevHooks.get(hero) } });
          import.meta.hot?.dispose(() => hero.destroy());
        }
      } else {
        heroCanvas.dataset.hero = drawFallback(heroCanvas, { avoid }) ? 'still' : 'empty';
      }
    });
  });
}

// --- Trading -----------------------------------------------------------------

const chartRoot = document.querySelector<HTMLElement>('[data-candles]');
const swatches = [...document.querySelectorAll<HTMLButtonElement>('[data-swatches] button[data-preset]')];
if (chartRoot) {
  const start = (): void => {
    void import('./candles').then(({ createCandleChart, CANDLE_PRESETS }) => {
      const chart = createCandleChart(chartRoot);
      for (const button of swatches) {
        button.addEventListener('click', () => {
          const preset = CANDLE_PRESETS.find((item) => item.id === button.dataset.preset);
          if (!preset) return;
          chart.setTheme(preset.theme);
          for (const other of swatches) other.setAttribute('aria-pressed', String(other === button));
        });
      }
      if (import.meta.env.DEV) Object.assign(window, { __candles: chart });
    });
  };
  // Load the chart's code a screen and a half ahead. The chart opens its
  // Bitfinex socket a screen ahead and draws only near the screen, while the
  // tab is visible.
  if (typeof IntersectionObserver === 'function') {
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        observer.disconnect();
        start();
      },
      { rootMargin: '150% 0px' },
    );
    observer.observe(chartRoot);
  } else {
    afterFirstPaint(start);
  }
}

// --- Islands -----------------------------------------------------------------

// The Threads divider draws one half and the browser reflects it
// (-webkit-box-reflect). Where boxes cannot be reflected (Firefox), a second
// island with the same props, seed included, draws the other half and CSS
// flips it, so both sides match what the reflection draws.
if (typeof CSS !== 'undefined' && !CSS.supports('-webkit-box-reflect', 'left')) {
  for (const half of document.querySelectorAll<HTMLElement>('.threads-divider__half')) {
    const mirror = half.cloneNode(true) as HTMLElement;
    mirror.classList.add('threads-divider__half--mirror');
    half.after(mirror);
  }
}

// The hero horizon is drawn only where the browser reflects it: a second
// canvas over the grains costs too much, so elsewhere there is no horizon.
if (typeof CSS === 'undefined' || !CSS.supports('-webkit-box-reflect', 'right')) {
  document.querySelector('[data-hero-horizon]')?.remove();
}

// Canvases declared in the HTML with data-island-name: the Threads horizon,
// the Threads divider and the footer wordmark. Each one loads React and its
// component only when it is needed (see islands.ts).
mountDeclaredIslands();

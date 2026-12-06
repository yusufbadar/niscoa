/**
 * Development entry for dev/hero-third.html: one picture alone, held, at the
 * size and place it has on the landing page. The page's own header and hero
 * are copied from / and laid out by the page's own CSS, so the grains have
 * exactly the stage they have on the landing page at any window size. The
 * header and the words are not drawn unless asked for. Query options:
 *   ?pick=<kind>   ring (the default), ribbon or plume: the three choices for
 *                  a third picture. Also sphere or symbol, to compare at the
 *                  same scale.
 *   ?cycle         three pictures in a loop: sphere, symbol, then the pick,
 *                  about six seconds each (the page loops the sphere, the
 *                  symbol, the ring and the ribbon)
 *   ?words         draws the header, the words and the buttons as on the page
 *   ?max=<n>       upper limit on the grain count
 *   ?still         reduced motion (a still finished frame)
 * window.__hero holds the handle and the development hooks for scripts.
 */
import { createHero, heroDevHooks, isPictureKind, isThirdPicture, type PictureKind } from '../src/landing/hero';

const params = new URLSearchParams(window.location.search);
const wanted = params.get('pick');
const pick: PictureKind = isPictureKind(wanted) ? wanted : 'ring';
const max = Number(params.get('max'));

async function mount(): Promise<void> {
  const html = await (await fetch('/')).text();
  const page = new DOMParser().parseFromString(html, 'text/html');
  const header = page.querySelector('[data-site-header]');
  const hero = page.querySelector('section.hero');
  // The page's shared marks (the symbol and the GitHub mark), for the header and the buttons.
  const sprite = page.querySelector('svg.sprite');
  if (!header || !hero) throw new Error('hero-third: the landing page has no header or hero');
  if (params.has('words')) document.documentElement.classList.add('hero-third--words');
  const main = document.createElement('main');
  main.append(document.importNode(hero, true));
  if (sprite) document.body.append(document.importNode(sprite, true));
  document.body.append(document.importNode(header, true), main);
  const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-hero]');
  if (!canvas) throw new Error('hero-third: the hero has no canvas');
  const avoid = { above: document.querySelector('[data-site-header]'), below: document.querySelector('#hero-title') };
  const cycle = params.has('cycle') && isThirdPicture(pick);
  const handle = createHero(canvas, {
    avoid,
    ...(cycle ? { third: pick } : { pictures: [pick] }),
    maxParticles: Number.isFinite(max) && max > 0 ? max : undefined,
    reducedMotion: params.has('still') ? true : undefined,
  });
  document.title = `Hero picture: ${pick}${cycle ? ' in the cycle' : ''} (development only)`;
  if (!handle) {
    canvas.dataset.hero = 'empty';
    return;
  }
  canvas.dataset.hero = 'live';
  Object.assign(window, { __hero: { handle, hooks: heroDevHooks.get(handle) } });
  import.meta.hot?.dispose(() => handle.destroy());
}

void mount();

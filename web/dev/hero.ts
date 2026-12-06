/**
 * Development entry for dev/hero.html: the page's four pictures in a loop,
 * full screen. Open it with the dev server running. Query options:
 *   ?third=<key>   three pictures instead: the sphere, the symbol and ring,
 *                  ribbon or plume
 *   ?max=<n>       upper limit on the grain count
 *   ?still         reduced motion (a still finished frame)
 *   ?nogl          the still fallback, as without WebGL2
 * One picture alone, at its size on the landing page: dev/hero-third.html.
 * window.__hero holds the handle and the development hooks for scripts.
 */
import { createHero, drawFallback, heroDevHooks, isThirdPicture } from '../src/landing/hero';

const canvas = document.querySelector<HTMLCanvasElement>('canvas[data-hero-dev]');
const params = new URLSearchParams(window.location.search);
const third = params.get('third');
const max = Number(params.get('max'));

if (canvas) {
  const hero = params.has('nogl')
    ? null
    : createHero(canvas, {
        third: isThirdPicture(third) ? third : undefined,
        maxParticles: Number.isFinite(max) && max > 0 ? max : undefined,
        reducedMotion: params.has('still') ? true : undefined,
      });
  if (hero) {
    canvas.dataset.hero = 'live';
    Object.assign(window, { __hero: { handle: hero, hooks: heroDevHooks.get(hero) } });
    import.meta.hot?.dispose(() => hero.destroy());
  } else {
    canvas.dataset.hero = drawFallback(canvas) ? 'still' : 'empty';
  }
}

/**
 * Shared code for the FluxLines dev pages: flux-source.html, flux-footer.html
 * and flux-docs.html. Development only, never built into the site.
 *
 * Each page marks its FluxLines boxes with data-flux="<box>" and passes one
 * config per variant and box. This file picks the variant from ?v=, writes
 * data-island-name and data-island-props on the boxes the variant uses, hides
 * the others, and mounts every island on the page with the landing page's own
 * loader (src/landing/islands.ts), so pausing, reduced motion and the WebGL2
 * check are exactly the page's.
 *
 * Query:
 *   ?v=<variant>      one of the page's variants
 *   ?props=<json>     extra FluxLines props, merged last, for tuning
 *   ?shot             hides the variant switcher (for captures)
 */
import { mountDeclaredIslands, type IslandHandle } from '../src/landing/islands';
import type { FluxLinesIslandConfig } from '../src/landing/islands/motion';

/**
 * The page ramp along the lines. FluxLines picks a colour from how two fluid
 * layers differ, which sits near the middle of the list most of the time: so
 * most lines are #b9b9bb to #f5f5f7, some #d0d0d2, and the far ends of the
 * field fall to #4b4b4f.
 */
export const FLUX_COLOURS = ['#4b4b4f', '#b9b9bb', '#f5f5f7', '#d0d0d2', '#4b4b4f'] as const;

/**
 * Calm settings shared by every placement: slow, larger shapes, unbroken
 * crisp lines with a small, tight glow, no click swirl, no pointer magnet.
 * Placements change opacity and, where no text sits on the lines, allow a
 * very soft magnet.
 *
 * FluxLines sizes its shapes by the height of its box, so a short box needs
 * a larger scale to keep shapes of the same size: scale 1.8 suits a box
 * about 750 CSS px tall.
 */
export const FLUX_CALM = {
  colors: [...FLUX_COLOURS],
  speed: 0.12,
  scale: 1.8,
  turbulence: 0.8,
  shimmer: 0.5,
  glow: 1.6,
  sharpness: 3.5,
  rimWidth: 0.2,
  lineWidth: 1,
  flowDirection: 'down',
  mouseInteraction: false,
  clickSwirl: false,
  reducedMotion: 'still',
} as const satisfies FluxLinesIslandConfig;

/**
 * Pixel ratio for the large boxes. FluxLines' cost grows with the canvas's
 * pixels: a full width band took about 10 ms of GPU per frame at ratio 2 on
 * this machine and about 2.6 ms at ratio 1, and the soft lines look nearly
 * the same.
 */
export const FLUX_DPR = 1;

export interface FluxVariant {
  /** Name in the switcher. */
  label: string;
  /** Config per data-flux box. A box the variant leaves out is hidden. */
  boxes: Record<string, FluxLinesIslandConfig>;
}

export interface FluxPage {
  variant: string;
  configs: Record<string, FluxLinesIslandConfig>;
  handles: IslandHandle[];
}

function readExtra(params: URLSearchParams): FluxLinesIslandConfig {
  const text = params.get('props');
  if (!text) return {};
  try {
    const value: unknown = JSON.parse(text);
    return value && typeof value === 'object' ? (value as FluxLinesIslandConfig) : {};
  } catch {
    console.warn('flux dev page: ?props is not JSON');
    return {};
  }
}

function switcher(variants: Record<string, FluxVariant>, current: string): void {
  const nav = document.createElement('nav');
  nav.className = 'flux-switch';
  nav.setAttribute('aria-label', 'Variants');
  for (const [key, variant] of Object.entries(variants)) {
    const link = document.createElement('a');
    const url = new URL(location.href);
    url.searchParams.set('v', key);
    link.href = url.search;
    link.textContent = variant.label;
    if (key === current) link.setAttribute('aria-current', 'page');
    nav.append(link);
  }
  document.body.append(nav);
}

/** Configures the page for the variant in ?v= and mounts its islands. */
export function startFluxPage(variants: Record<string, FluxVariant>, fallback: string): FluxPage {
  const params = new URLSearchParams(location.search);
  const asked = params.get('v');
  const variant = asked !== null && Object.hasOwn(variants, asked) ? asked : fallback;
  const chosen = variants[variant];
  if (!chosen) throw new Error(`flux dev page: no variant ${variant}`);
  document.documentElement.dataset.variant = variant;

  const extra = readExtra(params);
  const configs: Record<string, FluxLinesIslandConfig> = {};
  for (const box of document.querySelectorAll<HTMLElement>('[data-flux]')) {
    const name = box.dataset.flux ?? '';
    const config = chosen.boxes[name];
    if (!config) {
      box.hidden = true;
      continue;
    }
    configs[name] = { ...config, ...extra };
    box.dataset.islandName = 'flux-lines';
    box.dataset.islandProps = JSON.stringify(configs[name]);
  }

  const handles = mountDeclaredIslands(document);
  if (!params.has('shot')) switcher(variants, variant);

  const page: FluxPage = { variant, configs, handles };
  // For the capture scripts.
  Object.assign(window, { __flux: page });
  return page;
}

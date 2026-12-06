/**
 * Island loader for the static landing page.
 *
 * Mounts one React component into one placeholder element. Nothing here
 * imports React: React, react-dom/client and the component are fetched with
 * dynamic import() only when the island is asked for, so the landing page's
 * first load stays free of React.
 *
 * The placeholder contract (see islands.css):
 *
 *   <div class="island my-size-class">
 *     <span class="island__fallback">optional static content</span>
 *   </div>
 *
 * - The placeholder has its final size in CSS. The loader never sizes it, so
 *   mounting cannot shift the layout.
 * - The loader adds one child, `.island__root`, absolutely placed over the
 *   whole box, and renders the component into it.
 * - It sets data-island on the placeholder: "pending" while it waits and loads,
 *   "ready" once the component has painted, "fallback" when a feature check
 *   fails or anything throws. With "fallback" the root is removed and only the
 *   static content is left. data-island-reason says why.
 * - An island that becomes ready while it is off screen also gets
 *   data-island-fade="none": it shows at once, so its fade never runs where
 *   nobody sees it or is still running when it scrolls in (islands.css).
 */
import type { ShapeWavesProps } from '../vendor/react-bits/ShapeWaves/ShapeWaves';
import type { FluxLinesIslandConfig, ThreadsIslandConfig } from './islands/motion';
import type { IslandComponent } from './islands/runtime';

/**
 * Props for each island, by name. Another island is added with one entry
 * here and one in the registry below.
 */
export interface IslandProps {
  /** The footer wordmark (see islands/shape-waves.tsx). */
  'shape-waves': Omit<ShapeWavesProps, 'onError'> & { onError?: (error: Error) => void; letters?: 'holes' | 'fill'; smallCellSize?: number };
  /** The hero horizon and the divider above the security section (see islands/threads.tsx). */
  threads: ThreadsIslandConfig;
  /** The tile in the docs index header (see islands/flux-lines.tsx and src/docs/index-visual.ts). */
  'flux-lines': FluxLinesIslandConfig;
}

export type IslandName = keyof IslandProps;

/** What the browser must support for an island to start. */
export type IslandFeature = 'webgl2' | 'webgpu' | 'none';

/** When to start: right after first paint, or when the box nears the viewport. */
export type IslandWhen = 'idle' | 'visible';

export type IslandState = 'pending' | 'ready' | 'fallback';

export type IslandFallbackReason = 'no-webgl2' | 'no-webgpu' | 'media' | 'save-data' | 'error';

export interface IslandOptions {
  /** Default 'visible'. 'idle' starts right after first paint. */
  when?: IslandWhen;
  /** IntersectionObserver margin for 'visible'. Default '100% 0px' (one screen ahead). */
  rootMargin?: string;
  /**
   * A media query that must match at mount time, for example '(min-width: 48rem)'.
   * When it does not match the island is not loaded and the fallback stays.
   */
  media?: string;
  /** Called once with the final state. */
  onSettle?: (state: Exclude<IslandState, 'pending'>, reason?: IslandFallbackReason) => void;
}

export interface IslandHandle {
  readonly element: HTMLElement;
  /** Resolves with "ready" or "fallback". Never rejects. */
  readonly settled: Promise<Exclude<IslandState, 'pending'>>;
  /** Unmounts the component and stops any pending load. The fallback is shown again. */
  destroy(): void;
}

interface IslandEntry {
  feature: IslandFeature;
  /** The component signals readiness and failure itself (see islands/runtime.tsx). */
  managed: boolean;
  /** The canvas never takes pointer events. The component reads the pointer from window. */
  passThrough?: boolean;
  load: () => Promise<{ default: IslandComponent }>;
}

// Each load() is a separate dynamic import, so each component is its own chunk.
const registry: Record<IslandName, IslandEntry> = {
  'shape-waves': {
    feature: 'webgpu',
    managed: true,
    load: () => import('./islands/shape-waves') as Promise<{ default: IslandComponent }>,
  },
  threads: {
    feature: 'webgl2',
    managed: true,
    passThrough: true,
    load: () => import('./islands/threads') as Promise<{ default: IslandComponent }>,
  },
  'flux-lines': {
    feature: 'webgl2',
    managed: true,
    passThrough: true,
    load: () => import('./islands/flux-lines') as Promise<{ default: IslandComponent }>,
  },
};

/* --- Feature checks (each runs at most once per page) --------------------- */

let webgl2: boolean | undefined;

/** True when a WebGL2 context can be created. The test context is released at once. */
export function hasWebGL2(): boolean {
  if (webgl2 === undefined) {
    try {
      const gl = document.createElement('canvas').getContext('webgl2');
      webgl2 = gl !== null;
      gl?.getExtension('WEBGL_lose_context')?.loseContext();
    } catch {
      webgl2 = false;
    }
  }
  return webgl2;
}

interface GpuLike {
  requestAdapter(options?: { powerPreference?: 'low-power' | 'high-performance' }): Promise<unknown>;
}

let webgpu: Promise<boolean> | undefined;

/** True when navigator.gpu exists and an adapter request succeeds. */
export function hasWebGPU(): Promise<boolean> {
  webgpu ??= (async () => {
    try {
      const gpu = (navigator as Navigator & { gpu?: GpuLike }).gpu;
      if (!gpu) return false;
      const adapter = await gpu.requestAdapter({ powerPreference: 'low-power' });
      return adapter !== null && adapter !== undefined;
    } catch {
      return false;
    }
  })();
  return webgpu;
}

function saveData(): boolean {
  return (navigator as Navigator & { connection?: { saveData?: boolean } }).connection?.saveData === true;
}

async function check(feature: IslandFeature): Promise<IslandFallbackReason | undefined> {
  if (feature === 'webgl2') return hasWebGL2() ? undefined : 'no-webgl2';
  if (feature === 'webgpu') return (await hasWebGPU()) ? undefined : 'no-webgpu';
  return undefined;
}

/* --- Timing ---------------------------------------------------------------- */

/** Runs `run` after the first paint, in idle time when the browser offers it. */
function afterFirstPaint(run: () => void): () => void {
  let cancelled = false;
  let idle = 0;
  let timer = 0;
  const frame = requestAnimationFrame(() => {
    if (cancelled) return;
    if (typeof window.requestIdleCallback === 'function') {
      idle = window.requestIdleCallback(() => !cancelled && run(), { timeout: 1500 });
    } else {
      timer = window.setTimeout(() => !cancelled && run(), 1);
    }
  });
  return () => {
    cancelled = true;
    cancelAnimationFrame(frame);
    if (idle) window.cancelIdleCallback(idle);
    if (timer) window.clearTimeout(timer);
  };
}

/** How long scrolling must pause before an island's first render may run. */
const QUIET_MS = 160;

/**
 * Runs `run` once scrolling has paused for QUIET_MS and the browser is idle,
 * or at once when `element` is in view. A component's first render (WebGPU
 * setup, React) is one long task: this keeps it out of a scroll in progress.
 */
function whenQuiet(element: Element, run: () => void): () => void {
  let done = false;
  let timer = 0;
  let idle = 0;
  const finish = (): void => {
    if (done) return;
    done = true;
    stop();
    run();
  };
  const wait = (): void => {
    if (done) return;
    if (idle) window.cancelIdleCallback(idle);
    idle = 0;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      if (inView(element) || typeof window.requestIdleCallback !== 'function') return finish();
      idle = window.requestIdleCallback(finish, { timeout: 600 });
    }, QUIET_MS);
  };
  const onScroll = (): void => (inView(element) ? finish() : wait());
  const stop = (): void => {
    window.removeEventListener('scroll', onScroll);
    window.clearTimeout(timer);
    if (idle) window.cancelIdleCallback(idle);
  };
  window.addEventListener('scroll', onScroll, { passive: true });
  if (inView(element)) finish();
  else wait();
  return () => {
    done = true;
    stop();
  };
}

/** Runs `run` once when `element` comes within `rootMargin` of the viewport. */
function whenNear(element: Element, rootMargin: string, run: () => void): () => void {
  if (typeof IntersectionObserver !== 'function') return afterFirstPaint(run);
  const observer = new IntersectionObserver(
    (entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      observer.disconnect();
      run();
    },
    { rootMargin },
  );
  observer.observe(element);
  return () => observer.disconnect();
}

/* --- Mounting -------------------------------------------------------------- */

/** True when some part of `element` is inside the viewport. */
function inView(element: Element): boolean {
  const box = element.getBoundingClientRect();
  if (box.width === 0 || box.height === 0) return false;
  return box.bottom > 0 && box.right > 0 && box.top < window.innerHeight && box.left < window.innerWidth;
}

/**
 * Mounts island `name` into `element` with `props`.
 *
 *   mountIsland(document.querySelector('.closing')!, 'shape-waves', { text: 'Niscoa' }, { media: '(min-width: 48rem)' });
 */
export function mountIsland<N extends IslandName>(
  element: HTMLElement,
  name: N,
  props: IslandProps[N],
  options: IslandOptions = {},
): IslandHandle {
  const entry = registry[name];
  const { when = 'visible', rootMargin = '100% 0px', media, onSettle } = options;

  let destroyed = false;
  let settledState: Exclude<IslandState, 'pending'> | undefined;
  let root: HTMLElement | undefined;
  let unmount: (() => void) | undefined;
  // Cancels a first render that waits for scrolling to pause (see whenQuiet).
  let cancelQuiet: (() => void) | undefined;
  let resolveSettled: (state: Exclude<IslandState, 'pending'>) => void = () => {};
  const settled = new Promise<Exclude<IslandState, 'pending'>>((resolve) => {
    resolveSettled = resolve;
  });

  const settle = (state: Exclude<IslandState, 'pending'>, reason?: IslandFallbackReason): void => {
    if (destroyed || settledState === 'fallback') return;
    if (state === 'fallback') {
      unmount?.();
      unmount = undefined;
      root?.remove();
      root = undefined;
      element.dataset.islandReason = reason ?? 'error';
    }
    // Ready off screen: no fade (see the contract at the top).
    if (state === 'ready' && settledState === undefined && !inView(element)) element.dataset.islandFade = 'none';
    element.dataset.island = state;
    if (settledState === undefined) {
      settledState = state;
      resolveSettled(state);
      onSettle?.(state, reason);
    } else if (state === 'fallback') {
      // A component that failed after it was ready (for example a lost GPU device).
      settledState = state;
      onSettle?.(state, reason);
    }
  };

  const fail = (reason: IslandFallbackReason, error?: unknown): void => {
    if (error !== undefined && import.meta.env.DEV) console.warn(`island ${name}: ${reason}`, error);
    settle('fallback', reason);
  };

  const start = async (): Promise<void> => {
    try {
      if (media && !window.matchMedia(media).matches) return fail('media');
      if (entry.feature !== 'none' && saveData()) return fail('save-data');
      const missing = await check(entry.feature);
      if (missing) return fail(missing);
      const [runtime, component] = await Promise.all([import('./islands/runtime'), entry.load()]);
      if (destroyed) return;
      if (when === 'visible') {
        await new Promise<void>((resolve) => {
          cancelQuiet = whenQuiet(element, resolve);
        });
        cancelQuiet = undefined;
        if (destroyed) return;
      }
      root = document.createElement('div');
      root.className = 'island__root';
      root.setAttribute('aria-hidden', 'true');
      if (entry.passThrough) root.style.pointerEvents = 'none';
      element.append(root);
      unmount = runtime.render(root, component.default, props as Record<string, unknown>, {
        managed: entry.managed,
        onReady: () => settle('ready'),
        onFail: (error) => fail('error', error),
      });
    } catch (error) {
      fail('error', error);
    }
  };

  element.dataset.island = 'pending';
  delete element.dataset.islandReason;
  delete element.dataset.islandFade;
  const cancel = when === 'idle' ? afterFirstPaint(() => void start()) : whenNear(element, rootMargin, () => void start());

  return {
    element,
    settled,
    destroy(): void {
      if (destroyed) return;
      cancel();
      cancelQuiet?.();
      unmount?.();
      root?.remove();
      destroyed = true;
      delete element.dataset.island;
      delete element.dataset.islandReason;
      delete element.dataset.islandFade;
      if (settledState === undefined) resolveSettled('fallback');
    },
  };
}

/* --- Declared in HTML ------------------------------------------------------ */

function isIslandName(value: string | undefined): value is IslandName {
  return value !== undefined && Object.hasOwn(registry, value);
}

/**
 * Mounts every placeholder under `scope` that names its island in HTML:
 *
 *   <div class="island closing"
 *        data-island-name="shape-waves"
 *        data-island-media="(min-width: 48rem)"
 *        data-island-props='{"text":"Niscoa","speed":0}'></div>
 *
 * data-island-name is required. The others are optional (when defaults to
 * "visible"). Props are JSON, so only plain values: use mountIsland from a
 * script for callbacks. A placeholder with bad JSON is left on its fallback.
 */
export function mountDeclaredIslands(scope: ParentNode = document): IslandHandle[] {
  const handles: IslandHandle[] = [];
  for (const element of scope.querySelectorAll<HTMLElement>('[data-island-name]')) {
    const { islandName, islandWhen, islandMedia, islandProps, islandMargin } = element.dataset;
    if (!isIslandName(islandName)) {
      element.dataset.island = 'fallback';
      element.dataset.islandReason = 'error';
      continue;
    }
    let props: unknown = {};
    try {
      props = islandProps ? JSON.parse(islandProps) : {};
    } catch {
      element.dataset.island = 'fallback';
      element.dataset.islandReason = 'error';
      continue;
    }
    handles.push(
      mountIsland(element, islandName, props as IslandProps[typeof islandName], {
        when: islandWhen === 'idle' ? 'idle' : 'visible',
        ...(islandMedia ? { media: islandMedia } : {}),
        ...(islandMargin ? { rootMargin: islandMargin } : {}),
      }),
    );
  }
  return handles;
}

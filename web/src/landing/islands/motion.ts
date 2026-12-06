/**
 * Shared logic for the Threads and FluxLines islands: brand defaults,
 * presets, and when to pause. The pure functions here are tested in
 * motion.test.ts. The hook at the end feeds them from the browser.
 *
 * Colours are the brand ramp of src/styles/tokens.css. They are written out
 * here because src/app (palette.ts) must never reach the landing page.
 */
import { useEffect, useLayoutEffect, useState, type RefObject } from 'react';
import type { FluxLinesProps } from '../../vendor/react-bits/FluxLines/FluxLines';
import type { ThreadsProps } from '../../vendor/react-bits/Threads/Threads';

/** Brand tones used by the islands (tokens.css). */
export const TONE = {
  lineStrong: '#4b4b4f',
  muted: '#707684',
  dim: '#b9b9bb',
  soft: '#d0d0d2',
  text: '#f5f5f7',
} as const;

/**
 * What an island shows when the visitor prefers reduced motion.
 * - still: one held frame, no pointer effects.
 * - hide: nothing. The canvas is not created.
 * To keep the static fallback instead, give the placeholder
 * data-island-media="(prefers-reduced-motion: no-preference)".
 */
export type ReducedMotionMode = 'still' | 'hide';

/** The browser state that decides whether an island moves. */
export interface MotionEnv {
  /** Some part of the island's box is in the viewport. */
  onScreen: boolean;
  /** document.hidden. */
  tabHidden: boolean;
  /** prefers-reduced-motion: reduce. */
  reducedMotion: boolean;
}

/** Props the islands accept on top of the component's own (JSON friendly). */
export interface MotionConfig<Preset extends string> {
  /** A named set of values. Props given beside it win over it. */
  preset?: Preset;
  /** Default 'still'. */
  reducedMotion?: ReducedMotionMode;
  /** Hold the animation whatever the browser state. Default false. */
  paused?: boolean;
}

/** True when the island must not advance its animation. */
export function shouldPause(env: MotionEnv, requested = false): boolean {
  return requested || env.reducedMotion || env.tabHidden || !env.onScreen;
}

/** True when the island draws nothing at all. */
export function shouldHide(env: MotionEnv, mode: ReducedMotionMode = 'still'): boolean {
  return env.reducedMotion && mode === 'hide';
}

/* --- Threads ----------------------------------------------------------------- */

/** The component's props this island manages itself. */
type ThreadsManaged = 'paused' | 'className' | 'style';

export type ThreadsPreset = 'default' | 'divider';

/**
 * Line weight in CSS px. Threads sizes its lines by the shape of its box (a
 * short wide box gives thin lines), so a fixed thickness looks different at
 * every width. With these set, the island works out thickness and softness
 * from its box and the pixel ratio, again whenever the box changes size (a
 * resize or a rotation), and they win over thickness and softness.
 */
export interface ThreadsWeight {
  /** Half width of the brightest thread, CSS px. */
  lineWidthPx?: number;
  /** Extra half width of the outer threads where they fray, CSS px. */
  blurPx?: number;
}

export type ThreadsIslandConfig = Omit<ThreadsProps, ThreadsManaged> & MotionConfig<ThreadsPreset> & ThreadsWeight;

/**
 * The owner's pasted settings (2026-12-06) in the brand palette: #f5f5f7
 * threads that blend toward #707684 at the outside, and the component's own
 * slower default speed instead of 1.
 */
export const THREADS_DEFAULTS = {
  color: TONE.text,
  accentColor: TONE.muted,
  lineCount: 81,
  thickness: 0.9,
  softness: 1,
  amplitude: 1,
  distance: 0.1,
  waves: 1.1,
  speed: 0.6,
  split: 0.06,
  fray: 0.4,
  angle: -1,
  taper: 1,
  brightness: 1,
  parting: 0,
  enableMouseInteraction: true,
  fade: 0.25,
  opacity: 1,
} as const satisfies Omit<ThreadsProps, ThreadsManaged>;

export const THREADS_PRESETS: Record<ThreadsPreset, Partial<Omit<ThreadsProps, ThreadsManaged>> & ThreadsWeight> = {
  default: {},
  /**
   * The quiet strand in the gap above a section, as the motion judges chose
   * it (2026-12-06): few slow threads, tight in the middle (the page reflects
   * one half), no pointer, a 0.65 px line and a 0.4 px blur.
   */
  divider: {
    lineCount: 24,
    amplitude: 1.6,
    distance: 0.02,
    waves: 0.8,
    speed: 0.16,
    split: 0.18,
    fray: 0.5,
    angle: 0,
    taper: 0.55,
    brightness: 1.5,
    parting: 0,
    enableMouseInteraction: false,
    fade: 0,
    opacity: 0.65,
    seed: 0,
    lineWidthPx: 0.65,
    blurPx: 0.4,
  },
};

/** Threads.jsx's MAX_RENDER_DIM: the canvas's long side never passes it. */
export const THREADS_MAX_RENDER_DIM = 1920;

/**
 * The thickness and softness that give lines `lineWidthPx` and `blurPx` CSS
 * px wide (half widths) in a box of this size. Threads draws a line
 * 3.5 * thickness device px wide, and blurs it by 10 * softness, for every
 * min(1, height / width) of its canvas, at up to 2 device px per CSS px and
 * at most 1920 device px on the canvas's long side (Threads.jsx).
 */
export function threadsWeight(
  box: { width: number; height: number; dpr: number },
  lineWidthPx: number,
  blurPx: number,
): { thickness: number; softness: number } {
  const width = Math.max(1, box.width);
  const height = Math.max(1, box.height);
  const ratio = Math.min(box.dpr || 1, 2);
  const longest = Math.max(width, height) * ratio;
  const scale = longest > THREADS_MAX_RENDER_DIM ? (ratio * THREADS_MAX_RENDER_DIM) / longest : ratio;
  const across = Math.min(1, height / width);
  return { thickness: (lineWidthPx * scale) / (3.5 * across), softness: (blurPx * scale) / (10 * across) };
}

/** The props handed to Threads for this config in this browser state. */
export function resolveThreadsProps(config: ThreadsIslandConfig, env: MotionEnv): ThreadsProps {
  const { preset = 'default', reducedMotion: _mode, paused, lineWidthPx: _line, blurPx: _blur, ...own } = config;
  const { lineWidthPx: _presetLine, blurPx: _presetBlur, ...look } = THREADS_PRESETS[preset] ?? THREADS_PRESETS.default;
  const props: ThreadsProps = {
    ...THREADS_DEFAULTS,
    ...look,
    ...own,
    paused: shouldPause(env, paused),
  };
  if (env.reducedMotion) {
    props.enableMouseInteraction = false;
    props.parting = 0;
  }
  return props;
}

/** The line weight in CSS px this config asks for, its own over its preset's. Empty when none. */
export function threadsWeightOf(config: ThreadsIslandConfig): ThreadsWeight {
  const preset = THREADS_PRESETS[config.preset ?? 'default'] ?? THREADS_PRESETS.default;
  const weight: ThreadsWeight = {};
  const lineWidthPx = config.lineWidthPx ?? preset.lineWidthPx;
  const blurPx = config.blurPx ?? preset.blurPx;
  if (lineWidthPx !== undefined) weight.lineWidthPx = lineWidthPx;
  if (blurPx !== undefined) weight.blurPx = blurPx;
  return weight;
}

/**
 * Thickness and softness for `props` in a box of `box` CSS px at its pixel
 * ratio, from the config's line weight in CSS px. A weight the config does
 * not give leaves the prop as it is.
 */
export function weighThreads(props: ThreadsProps, weight: ThreadsWeight, box: { width: number; height: number; dpr: number }): ThreadsProps {
  if (weight.lineWidthPx === undefined && weight.blurPx === undefined) return props;
  const { thickness, softness } = threadsWeight(box, weight.lineWidthPx ?? 0, weight.blurPx ?? 0);
  return {
    ...props,
    ...(weight.lineWidthPx !== undefined ? { thickness } : {}),
    ...(weight.blurPx !== undefined ? { softness } : {}),
  };
}

/* --- FluxLines --------------------------------------------------------------- */

type FluxLinesManaged = 'paused' | 'className' | 'style' | 'mixBlendMode';

export type FluxLinesPreset = 'default' | 'quiet';

export type FluxLinesIslandConfig = Omit<FluxLinesProps, FluxLinesManaged> & MotionConfig<FluxLinesPreset>;

/**
 * The owner's pasted settings (2026-12-06) with brand colours instead of
 * white and near black: light tones at both ends of the blend, a dark middle,
 * #d0d0d2 highlights. No click swirl and a soft pointer magnet.
 */
export const FLUX_LINES_DEFAULTS = {
  colors: [TONE.text, TONE.lineStrong, TONE.dim, TONE.soft],
  glow: 2,
  rimWidth: 0.2,
  lineWidth: 1,
  flowDirection: 'down',
  speed: 0.3,
  mouseInteraction: true,
  mouseStrength: 0.5,
  mouseRadius: 0.29,
  clickSwirl: false,
  transparent: true,
} as const satisfies Omit<FluxLinesProps, FluxLinesManaged>;

export const FLUX_LINES_PRESETS: Record<FluxLinesPreset, Partial<Omit<FluxLinesProps, FluxLinesManaged>>> = {
  default: {},
  /** Behind text: dimmer, slower, no pointer magnet. */
  quiet: {
    glow: 1.2,
    speed: 0.2,
    opacity: 0.6,
    mouseInteraction: false,
  },
};

/** The props handed to FluxLines for this config in this browser state. */
export function resolveFluxLinesProps(config: FluxLinesIslandConfig, env: MotionEnv): FluxLinesProps {
  const { preset = 'default', reducedMotion: _mode, paused, ...own } = config;
  const props: FluxLinesProps = {
    ...FLUX_LINES_DEFAULTS,
    ...(FLUX_LINES_PRESETS[preset] ?? FLUX_LINES_PRESETS.default),
    ...own,
    paused: shouldPause(env, paused),
  };
  if (env.reducedMotion) {
    props.mouseInteraction = false;
    props.clickSwirl = false;
    props.intro = false;
  }
  return props;
}

/* --- Browser state ----------------------------------------------------------- */

const REDUCE = '(prefers-reduced-motion: reduce)';

/**
 * Tracks whether `target` is on screen, whether the tab is hidden and whether
 * the visitor prefers reduced motion. Starts off screen, so nothing moves
 * until the first intersection report.
 */
export function useMotionEnv(target: RefObject<Element | null>): MotionEnv {
  const [onScreen, setOnScreen] = useState(false);
  const [tabHidden, setTabHidden] = useState(() => document.hidden);
  const [reducedMotion, setReducedMotion] = useState(() => window.matchMedia(REDUCE).matches);

  useEffect(() => {
    const element = target.current;
    if (!element) return undefined;
    if (typeof IntersectionObserver !== 'function') {
      setOnScreen(true);
      return undefined;
    }
    const observer = new IntersectionObserver((entries) => {
      const last = entries[entries.length - 1];
      if (last) setOnScreen(last.isIntersecting);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [target]);

  useEffect(() => {
    const onVisibility = (): void => setTabHidden(document.hidden);
    document.addEventListener('visibilitychange', onVisibility);
    const query = window.matchMedia(REDUCE);
    const onReduce = (): void => setReducedMotion(query.matches);
    query.addEventListener('change', onReduce);
    return () => {
      document.removeEventListener('visibilitychange', onVisibility);
      query.removeEventListener('change', onReduce);
    };
  }, []);

  return { onScreen, tabHidden, reducedMotion };
}

/**
 * Tells the loader when the first frame is on screen, and fails the island
 * when the canvas has no WebGL2 context or loses it later. The vendored
 * components draw their first frame in their mount effect, which runs before
 * this one, so one animation frame later the frame is presented.
 */
export function useCanvasSignals(
  holder: RefObject<HTMLElement | null>,
  active: boolean,
  onReady: () => void,
  onFail: (error: unknown) => void,
): void {
  useEffect(() => {
    if (!active) {
      const frame = requestAnimationFrame(onReady);
      return () => cancelAnimationFrame(frame);
    }
    const canvas = holder.current?.querySelector('canvas');
    if (!canvas) {
      onFail(new Error('island canvas missing'));
      return undefined;
    }
    const gl = canvas.getContext('webgl2');
    if (!gl || gl.isContextLost()) {
      onFail(new Error('island WebGL2 context unavailable'));
      return undefined;
    }
    const onLost = (): void => onFail(new Error('island WebGL2 context lost'));
    canvas.addEventListener('webglcontextlost', onLost);
    const frame = requestAnimationFrame(onReady);
    return () => {
      cancelAnimationFrame(frame);
      canvas.removeEventListener('webglcontextlost', onLost);
    };
  }, [holder, active, onReady, onFail]);
}

/** A box's size in CSS px and the screen's pixel ratio. */
export interface BoxSize {
  width: number;
  height: number;
  dpr: number;
}

/**
 * The size of `target` once it is laid out, and again whenever it changes
 * size (a resize, a rotation, a zoom). Null until measured, while the box has
 * no width or no height (for example the hero horizon before the hero has
 * published its stage), and always null when `enabled` is false. Measured
 * before the browser paints, so a child that waits for it draws its first
 * frame at the right size.
 */
export function useBoxSize(target: RefObject<Element | null>, enabled: boolean): BoxSize | null {
  const [size, setSize] = useState<BoxSize | null>(null);

  useLayoutEffect(() => {
    const element = target.current;
    if (!enabled || !element) return undefined;
    const measure = (): void => {
      const next = { width: element.clientWidth, height: element.clientHeight, dpr: window.devicePixelRatio || 1 };
      if (next.width === 0 || next.height === 0) {
        setSize(null);
        return;
      }
      setSize((last) => (last && last.width === next.width && last.height === next.height && last.dpr === next.dpr ? last : next));
    };
    measure();
    if (typeof ResizeObserver !== 'function') return undefined;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [target, enabled]);

  return enabled ? size : null;
}

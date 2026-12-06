/**
 * Threads as an island. Props come from data-island-props (JSON) and follow
 * ThreadsIslandConfig: any Threads prop, a preset, the reduced motion mode,
 * and the line weight in CSS px (lineWidthPx, blurPx). Brand defaults and
 * presets live in motion.ts.
 *
 * Threads sizes its lines by the shape of its box. With lineWidthPx or
 * blurPx set, this wrapper measures the box before the first frame and works
 * out thickness and softness from it, and again whenever the box changes size
 * (a resize or a rotation), so the lines keep their weight at every width.
 *
 * The threads hold still when the box is off screen, when the tab is hidden
 * and when the visitor prefers reduced motion (one held frame, or nothing
 * with reducedMotion "hide"). The box never takes pointer events: Threads
 * reads the pointer from window, so text and buttons under or over it keep
 * every click.
 *
 *   <div class="island my-threads"
 *        data-island-name="threads"
 *        data-island-props='{"preset":"divider"}'></div>
 */
import { useRef, type CSSProperties, type ReactNode } from 'react';
import Threads from '../../vendor/react-bits/Threads/Threads';
import {
  resolveThreadsProps,
  shouldHide,
  threadsWeightOf,
  useBoxSize,
  useCanvasSignals,
  useMotionEnv,
  weighThreads,
  type ThreadsIslandConfig,
} from './motion';
import type { IslandSignals } from './runtime';

export type ThreadsIslandProps = ThreadsIslandConfig & IslandSignals;

const BOX: CSSProperties = { position: 'absolute', inset: 0, pointerEvents: 'none' };

const nothing = (): void => {};

export default function ThreadsIsland({ onIslandReady, onIslandFail, ...config }: ThreadsIslandProps): ReactNode {
  const holder = useRef<HTMLDivElement>(null);
  const env = useMotionEnv(holder);
  const hidden = shouldHide(env, config.reducedMotion);
  const weight = threadsWeightOf(config);
  const weighs = weight.lineWidthPx !== undefined || weight.blurPx !== undefined;
  const box = useBoxSize(holder, weighs && !hidden);
  // With a line weight, Threads starts only once its box is measured, so its
  // first frame already has the right weight.
  const waiting = weighs && !hidden && box === null;
  useCanvasSignals(holder, !hidden && !waiting, waiting ? nothing : onIslandReady, onIslandFail);

  let threads: ReactNode = null;
  if (!hidden && !waiting) {
    const props = resolveThreadsProps(config, env);
    threads = <Threads {...(box ? weighThreads(props, weight, box) : props)} />;
  }
  return (
    <div ref={holder} style={BOX}>
      {threads}
    </div>
  );
}

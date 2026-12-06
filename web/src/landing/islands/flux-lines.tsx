/**
 * FluxLines as an island. Props come from data-island-props (JSON) and follow
 * FluxLinesIslandConfig: any FluxLines prop, a preset, and the reduced motion
 * mode. Brand colours, defaults and presets live in motion.ts. Not for the
 * hero (brief 0.I point 6).
 *
 * The lines hold still when the box is off screen, when the tab is hidden and
 * when the visitor prefers reduced motion (one held frame, or nothing with
 * reducedMotion "hide"). The box never takes pointer events: FluxLines reads
 * the pointer from window, so text and buttons over it keep every click.
 *
 *   <div class="island my-flux"
 *        data-island-name="flux-lines"
 *        data-island-props='{"preset":"quiet"}'></div>
 */
import { useRef, type CSSProperties, type ReactNode } from 'react';
import FluxLines from '../../vendor/react-bits/FluxLines/FluxLines';
import {
  resolveFluxLinesProps,
  shouldHide,
  useCanvasSignals,
  useMotionEnv,
  type FluxLinesIslandConfig,
} from './motion';
import type { IslandSignals } from './runtime';

export type FluxLinesIslandProps = FluxLinesIslandConfig & IslandSignals;

const BOX: CSSProperties = { position: 'absolute', inset: 0, pointerEvents: 'none' };

export default function FluxLinesIsland({ onIslandReady, onIslandFail, ...config }: FluxLinesIslandProps): ReactNode {
  const holder = useRef<HTMLDivElement>(null);
  const env = useMotionEnv(holder);
  const hidden = shouldHide(env, config.reducedMotion);
  useCanvasSignals(holder, !hidden, onIslandReady, onIslandFail);

  return (
    <div ref={holder} style={BOX}>
      {hidden ? null : <FluxLines {...resolveFluxLinesProps(config, env)} />}
    </div>
  );
}

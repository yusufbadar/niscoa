/**
 * Types for the vendored React Bits FluxLines (FluxLines.jsx), taken from the
 * component's own parameter list. Defaults are the ones in FluxLines.jsx.
 * Needs WebGL2. When WebGL2 or the shader fails it draws nothing and reports
 * nothing: use FluxLinesIsland in src/landing/islands for the feature check,
 * pausing and the reduced motion state.
 *
 * FluxLines stops drawing by itself when its box is off screen or the tab is
 * hidden. With prefers-reduced-motion it holds one frame. It reads the
 * pointer from window, so its box can be pointer-events: none.
 */
import type { CSSProperties, HTMLAttributes, JSX } from 'react';

export type FluxLinesFlow = 'up' | 'down' | 'left' | 'right';

export interface FluxLinesProps extends Omit<HTMLAttributes<HTMLDivElement>, 'className' | 'style'> {
  /** Up to 8 CSS colours blended along the lines. Default ['#ffffff', '#ffffff', '#ffffff']. */
  colors?: readonly string[];
  /** Default 0.5. */
  speed?: number;
  /** Zoom of the pattern. Default 1.6. */
  scale?: number;
  /** Default 1. */
  turbulence?: number;
  /** How smoothly the two layers merge. Default 0.1. */
  fluidity?: number;
  /** Thickness of the glow around each line. Default 0.2. */
  rimWidth?: number;
  /** Falloff of the glow. Default 2.5. */
  sharpness?: number;
  /** How much the lines break into strokes. Default 1.5. */
  shimmer?: number;
  /** Brightness of the lines. Default 2. */
  glow?: number;
  /** Width of the crisp core in CSS pixels. 0 keeps only the glow. Default 1. */
  lineWidth?: number;
  /** Default 'down'. */
  flowDirection?: FluxLinesFlow;
  /** 0 to 1. Default 1. */
  opacity?: number;
  /** The pointer acts as a magnet that curls the lines. Default true. */
  mouseInteraction?: boolean;
  /** Default 1. */
  mouseStrength?: number;
  /** Reach of the magnet as a fraction of the height. Default 0.35. */
  mouseRadius?: number;
  /** Seconds the magnet takes to catch up. Default 0.15. */
  mouseDampening?: number;
  /** A click stirs a swirl. Default true. */
  clickSwirl?: boolean;
  /** Fades the lines in on mount. Default true. */
  intro?: boolean;
  /** Draws the lines as ink for light grounds. Default false. */
  lightMode?: boolean;
  /** Lets the page show through. Default true. */
  transparent?: boolean;
  /** Ground colour when transparent is false. Default '#120f17', white in light mode. */
  backgroundColor?: string;
  /** Freezes the flow. Default false. */
  paused?: boolean;
  /** Highest device pixel ratio, capped at 2. Default: the screen's. */
  dpr?: number;
  /** CSS mix-blend-mode of the container. */
  mixBlendMode?: CSSProperties['mixBlendMode'];
  /** Extra class names for the container. Default ''. */
  className?: string;
  /** Inline styles for the container. */
  style?: CSSProperties;
}

declare function FluxLines(props: FluxLinesProps): JSX.Element;
export default FluxLines;

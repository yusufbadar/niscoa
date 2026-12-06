/**
 * Types for the vendored React Bits Threads (Threads.jsx), taken from the
 * component's own parameter list. Defaults are the ones in Threads.jsx.
 * Needs WebGL2. When WebGL2 or a shader fails it draws nothing and reports
 * nothing: use ThreadsIsland in src/landing/islands for the feature check,
 * pausing and the reduced motion state.
 *
 * Threads stops drawing by itself when its box is off screen or the tab is
 * hidden. With prefers-reduced-motion it holds the first frame. It reads the
 * pointer from window, so its box can be pointer-events: none.
 */
import type { HTMLAttributes, JSX } from 'react';

/** Any CSS colour, or red, green and blue from 0 to 1. */
export type ThreadsColor = string | readonly [number, number, number] | readonly number[];

export interface ThreadsProps extends Omit<HTMLAttributes<HTMLDivElement>, 'color'> {
  /** Colour of the threads. Default [1, 1, 1]. */
  color?: ThreadsColor;
  /** Colour the outer threads blend toward. Default: the same as color. */
  accentColor?: ThreadsColor;
  /** Height of the waves. Default 1.7. */
  amplitude?: number;
  /** Spacing between the threads. 0 starts them all from one line. Default 0.4. */
  distance?: number;
  /** The pointer steers the waves. Default false. */
  enableMouseInteraction?: boolean;
  /** Number of threads, 1 to 400. Default 90. */
  lineCount?: number;
  /** Default 0.6. */
  thickness?: number;
  /** How much the threads soften as they separate. Default 1.3. */
  softness?: number;
  /** 0 holds the threads still. Default 0.6. */
  speed?: number;
  /** Waves along each thread. Default 1.05. */
  waves?: number;
  /** Where the first thread leaves the bundle, 0 to 1. Default 0.04. */
  split?: number;
  /** How gradually the other threads peel away, 0 to 1. Default 0.5. */
  fray?: number;
  /** Direction of the threads in degrees. Default 25. */
  angle?: number;
  /** Changes the wave pattern. Default 0. */
  seed?: number;
  /** How far the threads move aside around the pointer, 0 to 1. Default 0. */
  parting?: number;
  /** How much the outer threads fade, 0 to 1. Default 0.85. */
  taper?: number;
  /** 0.25 to 2. Default 1.4. */
  brightness?: number;
  /** Fades the edges into the page, 0 to 1. Default 0. */
  fade?: number;
  /** 0 to 1. Default 1. */
  opacity?: number;
  /** Freezes the animation. Default false. */
  paused?: boolean;
  /** Extra class names for the container. Default ''. */
  className?: string;
}

declare function Threads(props: ThreadsProps): JSX.Element;
export default Threads;

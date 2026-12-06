/**
 * Types for the vendored React Bits ShapeWaves (ShapeWaves.jsx), taken from
 * the component's own parameter list. Defaults are the ones in ShapeWaves.jsx.
 * Needs WebGPU (the `vgpu` package). When WebGPU is missing or fails it calls
 * `onError` and draws nothing: use ShapeWavesIsland in src/landing/islands
 * for the wordmark fallback.
 */
import type { JSX } from 'react';

export type ShapeWavesShapes = 'mixed' | 'squares' | 'circles' | 'triangles';

export interface ShapeWavesProps {
  /** Text drawn by the shapes. Default ''. */
  text?: string;
  /** CSS font-family list for the text mask. */
  fontFamily?: string;
  /** Default 500. */
  fontWeight?: string | number;
  /** Text height as a fraction of the box height. Default 0.6. */
  textSize?: number;
  /** Default 'mixed'. */
  shapes?: ShapeWavesShapes;
  /** CSS pixels, at least 2. Default 10. */
  cellSize?: number;
  /** 0.1 to 1. Default 0.75. */
  dotSize?: number;
  /** Hex colour (#rgb or #rrggbb only). Default '#929292'. */
  color?: string;
  /** Hex colour. Default '#ffffff'. */
  hoverColor?: string;
  /** Hex colour, also set as the root's CSS background. Default '#000000'. */
  backgroundColor?: string;
  /** Default 1. */
  speed?: number;
  /** Default 1. */
  scale?: number;
  /** Default 1. */
  contrast?: number;
  /** Default 0.4. */
  brightness?: number;
  /** Default 0. */
  flow?: number;
  /** Degrees. Default 0. */
  direction?: number;
  /** Default 0.25. */
  fade?: number;
  /** Ripples follow the pointer. Default true. */
  interactive?: boolean;
  /** Default 40. */
  splashRadius?: number;
  /** Default 0.4. */
  splashStrength?: number;
  /** Default 0.35. */
  glow?: number;
  /** Default true. */
  intro?: boolean;
  /** Seconds. Default 1.6. */
  introDuration?: number;
  /** Change it to replay the intro. Default 0. */
  introKey?: string | number;
  /** Default false. */
  paused?: boolean;
  /** Called once when WebGPU cannot start or the device fails later. */
  onError?: (error: Error) => void;
  /** Default ''. */
  className?: string;
}

declare function ShapeWaves(props: ShapeWavesProps): JSX.Element;
export default ShapeWaves;

/**
 * Colour themes for the candle chart. The default, graphite, uses the brand
 * ramp: rising #f5f5f7, falling #707684, wicks #b9b9bb, grid #2c3038. The
 * others are a few of the presets the trading view offers. Their candle
 * colours come from the trading view design notes. Label text is #b9b9bb on
 * every preset, since #707684 is below 4.5:1 for small text. The chart sits
 * on the surface colour #14151b, where the grid line still shows.
 */

export interface CandleTheme {
  /** Rising candle (close at or above open). */
  up: string;
  /** Falling candle. */
  down: string;
  /** Wicks. */
  wick: string;
  /** Grid lines. */
  grid: string;
  /** Price and time labels. */
  text: string;
}

export interface CandlePreset {
  id: 'graphite' | 'classic' | 'blue-orange' | 'red-up' | 'amber' | 'ice';
  name: string;
  theme: CandleTheme;
}

const GRID = '#2c3038';
const TEXT = '#b9b9bb';

export const CANDLE_PRESETS: readonly CandlePreset[] = [
  { id: 'graphite', name: 'Graphite', theme: { up: '#f5f5f7', down: '#707684', wick: '#b9b9bb', grid: GRID, text: TEXT } },
  { id: 'classic', name: 'Classic', theme: { up: '#26a69a', down: '#ef5350', wick: '#5d6270', grid: GRID, text: TEXT } },
  { id: 'blue-orange', name: 'Blue and orange', theme: { up: '#56b4e9', down: '#e69f00', wick: '#5d6270', grid: GRID, text: TEXT } },
  { id: 'red-up', name: 'Red up', theme: { up: '#f6465d', down: '#0ecb81', wick: '#5d6270', grid: GRID, text: TEXT } },
  { id: 'amber', name: 'Amber', theme: { up: '#ffb000', down: '#707684', wick: '#707684', grid: GRID, text: TEXT } },
  { id: 'ice', name: 'Ice', theme: { up: '#67e8f9', down: '#f472b6', wick: '#5d6270', grid: GRID, text: TEXT } },
];

export const DEFAULT_THEME: CandleTheme = (CANDLE_PRESETS[0] as CandlePreset).theme;

export type Rgba = readonly [number, number, number, number];

/** Parses #rgb, #rrggbb, #rrggbbaa and rgb()/rgba(). Undefined for anything else. */
export function parseColour(text: string): Rgba | undefined {
  const value = text.trim().toLowerCase();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/.exec(value);
  if (hex) {
    let digits = hex[1] as string;
    if (digits.length === 3) digits = [...digits].map((d) => d + d).join('');
    const n = (i: number) => parseInt(digits.slice(i, i + 2), 16);
    return [n(0), n(2), n(4), digits.length === 8 ? n(6) / 255 : 1];
  }
  const rgb = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(value);
  if (rgb) {
    const alphaText = rgb[4];
    const alpha = alphaText === undefined ? 1 : alphaText.endsWith('%') ? parseFloat(alphaText) / 100 : parseFloat(alphaText);
    const channel = (s: string | undefined) => Math.min(255, Math.max(0, parseFloat(s ?? '0')));
    return [channel(rgb[1]), channel(rgb[2]), channel(rgb[3]), Math.min(1, Math.max(0, alpha))];
  }
  return undefined;
}

export function mixColour(from: Rgba, to: Rgba, t: number): Rgba {
  const k = Math.min(1, Math.max(0, t));
  return [
    from[0] + (to[0] - from[0]) * k,
    from[1] + (to[1] - from[1]) * k,
    from[2] + (to[2] - from[2]) * k,
    from[3] + (to[3] - from[3]) * k,
  ];
}

export function cssColour(colour: Rgba, alpha = 1): string {
  return `rgba(${Math.round(colour[0])},${Math.round(colour[1])},${Math.round(colour[2])},${(colour[3] * alpha).toFixed(3)})`;
}

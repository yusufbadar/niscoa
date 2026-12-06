/**
 * The brand palette as JavaScript values, for places CSS custom properties cannot
 * reach: the Astryx theme source and canvas drawing (charts, the order book).
 *
 * src/styles/tokens.css is the source of truth. palette.test.ts fails if the two
 * files disagree.
 */
export const palette = {
  ground: '#050508',
  surface: '#14151b',
  line: '#2c3038',
  lineStrong: '#4b4b4f',
  muted: '#707684',
  dim: '#b9b9bb',
  soft: '#d0d0d2',
  text: '#f5f5f7',
  plate: '#f3f3f3',
  ink: '#050505',
} as const;

export type PaletteName = keyof typeof palette;

/** The CSS custom property that carries each palette colour in tokens.css. */
export const paletteTokens: Record<PaletteName, string> = {
  ground: '--c-ground',
  surface: '--c-surface',
  line: '--c-line',
  lineStrong: '--c-line-strong',
  muted: '--c-muted',
  dim: '--c-dim',
  soft: '--c-soft',
  text: '--c-text',
  plate: '--c-plate',
  ink: '--c-ink',
};

/** `#rrggbb` plus an opacity from 0 to 1, as `#rrggbbaa`. */
export function withAlpha(hex: string, opacity: number): string {
  if (!/^#[0-9a-f]{6}$/i.test(hex)) throw new Error(`withAlpha: expected #rrggbb, got ${hex}`);
  if (!(opacity >= 0 && opacity <= 1)) throw new Error(`withAlpha: opacity ${opacity} is outside 0 to 1`);
  const byte = Math.round(opacity * 255);
  return `${hex}${byte.toString(16).padStart(2, '0')}`;
}

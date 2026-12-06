/**
 * The Niscoa Astryx theme: one fixed dark palette, square corners, Albert Sans.
 *
 * This file is the source. Astryx reads the built files beside it (niscoa.css,
 * niscoa.js, niscoa.d.ts), so after editing this file or upgrading Astryx run
 *
 *   pnpm theme:build
 *
 * The theme only names the font families. The font files are loaded by
 * src/styles/tokens.css.
 */
import { defineTheme } from '@astryxdesign/core/theme';
import { palette, withAlpha } from './palette';

/** Dark only: every token is a single value and the CLI reports `mode: dark`. */
export const colorModes = ['dark'] as const;

export const niscoaTheme = defineTheme({
  name: 'niscoa',
  typography: {
    scale: { base: 14, ratio: 1.2 },
    body: {
      family: 'Albert Sans Variable',
      fallbacks: '"Albert Sans Fallback", ui-sans-serif, system-ui, sans-serif',
    },
    // Only weights 400 and 500 are loaded, so headings are medium, not semibold.
    heading: { weight: 'medium' },
    code: {
      family: 'JetBrains Mono Variable',
      fallbacks: '"JetBrains Mono Fallback", ui-monospace, Menlo, monospace',
    },
  },
  // Square geometry: inner, element, container and page radii are all 0.
  radius: { base: 0, multiplier: 1 },
  motion: { tempo: 0.75, character: 'crisp' },
  tokens: {
    // Surfaces
    '--color-background-body': palette.ground,
    '--color-background-surface': palette.surface,
    '--color-background-card': palette.surface,
    '--color-background-popover': palette.surface,
    '--color-background-muted': withAlpha(palette.text, 0.04),
    '--color-background-inverted': palette.text,
    '--color-overlay': withAlpha(palette.ground, 0.8),
    '--color-overlay-hover': withAlpha(palette.text, 0.05),
    '--color-overlay-pressed': withAlpha(palette.text, 0.1),
    '--color-neutral': withAlpha(palette.text, 0.08),
    '--color-skeleton': palette.line,
    '--color-track': palette.line,
    '--color-shadow': withAlpha(palette.ground, 0.6),
    '--color-tint-hover': palette.text,

    // Monochrome accent: the filled control is near-white with ground-coloured ink.
    '--color-accent': palette.text,
    '--color-on-accent': palette.ground,
    '--color-accent-muted': withAlpha(palette.text, 0.12),
    '--color-text-accent': palette.text,
    '--color-icon-accent': palette.text,

    // Text and icons. Secondary text is #b9b9bb; #707684 is too faint for small text.
    '--color-text-primary': palette.text,
    '--color-text-secondary': palette.dim,
    '--color-text-disabled': palette.muted,
    '--color-icon-primary': palette.text,
    '--color-icon-secondary': palette.dim,
    '--color-icon-disabled': palette.muted,
    '--color-on-dark': palette.text,
    '--color-on-light': palette.ground,

    // Rules. Field edges use the muted grey so they reach 3:1 on both surfaces.
    '--color-border': palette.line,
    '--color-border-emphasized': palette.lineStrong,
    '--color-border-control': palette.muted,

    // Focus
    '--focus-outline-color': palette.text,
    '--focus-outline-width': '2px',
    '--focus-outline-offset': '2px',
    '--shadow-inset-hover': `inset 0 0 0 1px ${withAlpha(palette.text, 0.2)}`,
    '--shadow-inset-selected': `inset 0 0 0 1px ${withAlpha(palette.text, 0.6)}`,

    // Weights: nothing heavier than medium is loaded.
    '--font-weight-semibold': '500',
    '--font-weight-bold': '500',
  },
  components: {
    button: { base: { fontWeight: 'var(--font-weight-medium)' } },
  },
});

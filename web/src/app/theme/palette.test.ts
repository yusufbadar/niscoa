import { describe, expect, it } from 'vitest';
import tokensCss from '../../styles/tokens.css?raw';
import { palette, paletteTokens, withAlpha, type PaletteName } from './palette';

/** The value of a custom property in the first `:root` block of tokens.css. */
function tokenValue(name: string): string | undefined {
  const match = new RegExp(`${name}:\\s*([^;]+);`).exec(tokensCss);
  return match?.[1]?.trim();
}

describe('palette', () => {
  it('matches the colours in tokens.css', () => {
    for (const name of Object.keys(palette) as PaletteName[]) {
      expect(tokenValue(paletteTokens[name]), paletteTokens[name]).toBe(palette[name]);
    }
  });

  it('holds exactly the ten brand colours', () => {
    expect(palette).toEqual({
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
    });
  });

  it('tokens.css declares one dark scheme and no light theme', () => {
    expect(tokensCss).toMatch(/color-scheme:\s*dark;/);
    expect(tokensCss).not.toMatch(/color-scheme:\s*[^;]*light/);
    expect(tokensCss).not.toMatch(/prefers-color-scheme/);
    expect(tokensCss).not.toMatch(/light-dark\(/);
  });
});

describe('withAlpha', () => {
  it('appends the opacity as a hex byte', () => {
    expect(withAlpha('#f5f5f7', 1)).toBe('#f5f5f7ff');
    expect(withAlpha('#f5f5f7', 0)).toBe('#f5f5f700');
    expect(withAlpha('#050508', 0.8)).toBe('#050508cc');
    expect(withAlpha('#f5f5f7', 0.04)).toBe('#f5f5f70a');
  });

  it('rejects anything but #rrggbb and 0 to 1', () => {
    expect(() => withAlpha('#fff', 0.5)).toThrow();
    expect(() => withAlpha('#f5f5f7', 1.5)).toThrow();
    expect(() => withAlpha('#f5f5f7', Number.NaN)).toThrow();
  });
});

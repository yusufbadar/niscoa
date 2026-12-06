import { describe, expect, it } from 'vitest';
import { createSampleWalk, SAMPLE_STEPS, sampleHistory } from './sample';
import { CANDLE_PRESETS, mixColour, parseColour } from './themes';

describe('sample series', () => {
  it('is the same on every run', () => {
    const a = sampleHistory(50, 60_000 * 1000, 60_000);
    const b = sampleHistory(50, 60_000 * 1000, 60_000);
    expect(a).toEqual(b);
  });

  it('is a valid, continuous series around 100', () => {
    const series = sampleHistory(400, 60_000 * 1000, 60_000);
    series.forEach((candle, i) => {
      expect(candle.h).toBeGreaterThanOrEqual(Math.max(candle.o, candle.c));
      expect(candle.l).toBeLessThanOrEqual(Math.min(candle.o, candle.c));
      expect(candle.l).toBeGreaterThan(80);
      expect(candle.h).toBeLessThan(120);
      if (i > 0) {
        expect(candle.t - (series[i - 1]?.t ?? 0)).toBe(60_000);
        expect(candle.o).toBeCloseTo(series[i - 1]?.c ?? 0, 2);
      }
    });
  });

  it('gives each candle a path that ends at its close', () => {
    const { candle, path } = createSampleWalk().next(0);
    expect(path).toHaveLength(SAMPLE_STEPS);
    expect(path[path.length - 1]).toBe(candle.c);
  });
});

describe('themes', () => {
  it('includes graphite first, then the trading view presets', () => {
    expect(CANDLE_PRESETS.map((p) => p.id)).toEqual(['graphite', 'classic', 'blue-orange', 'red-up', 'amber', 'ice']);
    const graphite = CANDLE_PRESETS[0]?.theme;
    expect(graphite).toEqual({ up: '#f5f5f7', down: '#707684', wick: '#b9b9bb', grid: '#2c3038', text: '#b9b9bb' });
  });

  it('uses colours the chart can parse and blend', () => {
    for (const preset of CANDLE_PRESETS) {
      for (const value of Object.values(preset.theme)) expect(parseColour(value)).toBeDefined();
    }
  });

  it('parses hex and rgb colours', () => {
    expect(parseColour('#fff')).toEqual([255, 255, 255, 1]);
    expect(parseColour('#26a69a')).toEqual([38, 166, 154, 1]);
    expect(parseColour('#00000080')?.[3]).toBeCloseTo(0.502, 2);
    expect(parseColour('rgb(1, 2, 3)')).toEqual([1, 2, 3, 1]);
    expect(parseColour('rgba(1,2,3,0.5)')).toEqual([1, 2, 3, 0.5]);
    expect(parseColour('var(--x)')).toBeUndefined();
  });

  it('blends colours', () => {
    expect(mixColour([0, 0, 0, 1], [255, 255, 255, 1], 0.5)).toEqual([127.5, 127.5, 127.5, 1]);
    expect(mixColour([0, 0, 0, 1], [10, 10, 10, 1], 2)).toEqual([10, 10, 10, 1]);
  });
});

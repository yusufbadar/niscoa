import { describe, expect, it } from 'vitest';
import type { Candle } from './feed';
import {
  candleRange,
  formatPrice,
  formatTime,
  layoutColumns,
  niceStep,
  padRange,
  priceDecimals,
  priceTicks,
  snapRange,
  stepTicks,
  priceToY,
  stepDecimals,
  timeTickIndexes,
} from './scale';

const candle = (t: number, l: number, h: number): Candle => ({ t, o: l, c: h, h, l, v: 0 });

describe('candleRange and padRange', () => {
  it('finds the lowest low and highest high in a slice', () => {
    const series = [candle(0, 5, 9), candle(1, 1, 4), candle(2, 6, 12)];
    expect(candleRange(series)).toEqual({ min: 1, max: 12 });
    expect(candleRange(series, 2)).toEqual({ min: 6, max: 12 });
    expect(candleRange(series, 0, 1)).toEqual({ min: 5, max: 9 });
    expect(candleRange([], 0)).toBeUndefined();
  });

  it('pads both sides and opens a flat range', () => {
    expect(padRange({ min: 100, max: 200 }, 0.1)).toEqual({ min: 90, max: 210 });
    const flat = padRange({ min: 100, max: 100 });
    expect(flat.min).toBeLessThan(100);
    expect(flat.max).toBeGreaterThan(100);
  });
});

describe('niceStep and priceTicks', () => {
  it('chooses 1, 2, 2.5 or 5 times a power of ten', () => {
    expect(niceStep(1290, 6)).toBe(250);
    expect(niceStep(800, 5)).toBe(200);
    expect(niceStep(3, 4)).toBe(1);
    expect(niceStep(0.0042, 4)).toBe(0.002);
    expect(niceStep(0.0038, 4)).toBe(0.001);
    expect(niceStep(0, 4)).toBe(1);
  });

  it('lists round prices inside the range', () => {
    expect(priceTicks({ min: 43_850, max: 44_700 }, 4)).toEqual({ step: 250, ticks: [44_000, 44_250, 44_500] });
    expect(priceTicks({ min: 98.7, max: 101.2 }, 3).ticks).toEqual([99, 100, 101]);
  });

  it('keeps decimal ticks free of float noise', () => {
    const { ticks } = priceTicks({ min: 0.1, max: 0.5 }, 4);
    expect(ticks).toEqual([0.1, 0.2, 0.3, 0.4, 0.5]);
  });

  it('includes a tick that lands exactly on either edge', () => {
    expect(priceTicks({ min: 100, max: 200 }, 2).ticks).toEqual([100, 150, 200]);
  });
});

describe('decimals and formatting', () => {
  it('counts the decimals a step needs', () => {
    expect(stepDecimals(250)).toBe(0);
    expect(stepDecimals(0.5)).toBe(1);
    expect(stepDecimals(0.25)).toBe(2);
    expect(stepDecimals(0.001)).toBe(3);
  });

  it('shows five significant figures, as the exchange quotes them', () => {
    expect(priceDecimals(97_123)).toBe(0);
    expect(priceDecimals(3_456.7)).toBe(1);
    expect(priceDecimals(100.28)).toBe(2);
    expect(priceDecimals(0.12345)).toBe(5);
    expect(priceDecimals(250_000)).toBe(0);
  });

  it('groups thousands', () => {
    expect(formatPrice(97_123, 0)).toBe('97,123');
    expect(formatPrice(1_234_567.891, 2)).toBe('1,234,567.89');
    expect(formatPrice(100.2, 2)).toBe('100.20');
    expect(formatPrice(999, 0)).toBe('999');
    expect(formatPrice(-1500, 0)).toBe('-1,500');
  });

  it('formats times on a 24 hour clock', () => {
    expect(formatTime(Date.UTC(2026, 11, 5, 9, 5), true)).toBe('09:05');
    expect(formatTime(Date.UTC(2026, 11, 5, 23, 40), true)).toBe('23:40');
  });
});

describe('priceToY', () => {
  it('puts the top of the range at the top', () => {
    const range = { min: 100, max: 200 };
    expect(priceToY(200, range, 10, 100)).toBe(10);
    expect(priceToY(100, range, 10, 100)).toBe(110);
    expect(priceToY(150, range, 10, 100)).toBe(60);
    expect(priceToY(5, { min: 5, max: 5 }, 0, 100)).toBe(50);
  });
});

describe('timeTickIndexes', () => {
  const minute = 60_000;
  const times = Array.from({ length: 60 }, (_, i) => Date.UTC(2026, 11, 5, 21, 0) + i * minute);

  it('labels round times with at least the given gap', () => {
    const indexes = timeTickIndexes(times, minute, 8);
    expect(indexes).toEqual([0, 10, 20, 30, 40, 50]);
    expect(timeTickIndexes(times, minute, 12)).toEqual([0, 15, 30, 45]);
  });

  it('handles an empty list', () => {
    expect(timeTickIndexes([], minute, 8)).toEqual([]);
  });
});

describe('layoutColumns', () => {
  it('uses whole device pixels and centres the wick in the body', () => {
    for (const [width, dpr] of [
      [1100, 1],
      [1100, 2],
      [358, 2],
      [358, 3],
      [700, 1.5],
    ] as const) {
      const columns = layoutColumns(width, dpr);
      expect(Number.isInteger(columns.spacing)).toBe(true);
      expect(Number.isInteger(columns.body)).toBe(true);
      expect((columns.body - columns.wick) % 2).toBe(0);
      expect(columns.body).toBeLessThan(columns.spacing);
      expect(columns.count * columns.spacing).toBeLessThanOrEqual(width * dpr);
    }
  });

  it('fits about a hundred candles on a laptop and fifty on a phone', () => {
    expect(layoutColumns(1100, 2).count).toBe(110);
    expect(layoutColumns(300, 2).count).toBe(50);
  });
});

describe('snapRange and stepTicks', () => {
  it('puts a labelled line at or past each end of the range', () => {
    for (const [range, maxTicks] of [
      [{ min: 43_912, max: 44_268 }, 4],
      [{ min: 43_850, max: 44_700 }, 3],
      [{ min: 98.71, max: 101.2 }, 6],
      [{ min: 0.1012, max: 0.1043 }, 5],
    ] as const) {
      const snapped = snapRange(range, maxTicks);
      expect(snapped.min).toBeLessThanOrEqual(range.min);
      expect(snapped.max).toBeGreaterThanOrEqual(range.max);
      const ticks = stepTicks(snapped, snapped.step);
      expect(ticks[0]).toBeCloseTo(snapped.min, 9);
      expect(ticks[ticks.length - 1]).toBeCloseTo(snapped.max, 9);
      expect(ticks.length).toBeGreaterThanOrEqual(3);
      expect(ticks.length - 1).toBeLessThanOrEqual(maxTicks);
    }
  });

  it('keeps a range that already sits on its steps', () => {
    expect(snapRange({ min: 43_800, max: 44_400 }, 3)).toEqual({ min: 43_800, max: 44_400, step: 200 });
  });
});

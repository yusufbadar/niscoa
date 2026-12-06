/**
 * Price and time scales for the candle chart. Pure functions, no DOM.
 * Prices here are display values only, so ordinary JavaScript numbers are fine.
 */
import type { Candle } from './feed';

export interface PriceRange {
  min: number;
  max: number;
}

/** Lowest low and highest high of candles[from, to). Undefined when empty. */
export function candleRange(candles: readonly Candle[], from = 0, to = candles.length): PriceRange | undefined {
  let min = Infinity;
  let max = -Infinity;
  for (let i = Math.max(0, from); i < Math.min(candles.length, to); i++) {
    const candle = candles[i] as Candle;
    if (candle.l < min) min = candle.l;
    if (candle.h > max) max = candle.h;
  }
  return min <= max ? { min, max } : undefined;
}

/**
 * Adds a margin above and below so wicks never touch the edge. A flat range
 * (every candle at one price) is opened up around that price.
 */
export function padRange(range: PriceRange, fraction = 0.08): PriceRange {
  const span = range.max - range.min;
  if (span <= 0) {
    const half = Math.max(Math.abs(range.max) * 0.0005, 1e-8);
    return { min: range.min - half, max: range.max + half };
  }
  return { min: range.min - span * fraction, max: range.max + span * fraction };
}

/** A step of 1, 2, 2.5 or 5 times a power of ten, giving at most `maxTicks` lines over `span`. */
export function niceStep(span: number, maxTicks: number): number {
  if (!(span > 0) || !(maxTicks >= 1)) return 1;
  const rough = span / maxTicks;
  const power = 10 ** Math.floor(Math.log10(rough));
  for (const factor of [1, 2, 2.5, 5, 10]) {
    const step = factor * power;
    if (step >= rough) return step;
  }
  return 10 * power;
}

/** Round prices inside the range, spaced by a nice step, lowest first. */
export function priceTicks(range: PriceRange, maxTicks: number): { step: number; ticks: number[] } {
  const step = niceStep(range.max - range.min, maxTicks);
  return { step, ticks: stepTicks(range, step) };
}

/** Every multiple of `step` inside the range, lowest first. */
export function stepTicks(range: PriceRange, step: number): number[] {
  const ticks: number[] = [];
  if (!(step > 0)) return ticks;
  const first = Math.ceil(range.min / step - 1e-9) * step;
  for (let i = 0; ; i++) {
    const value = first + i * step;
    if (value > range.max + step * 1e-9 || i > 100) break;
    // Strip float noise such as 0.30000000000000004.
    ticks.push(Number(value.toPrecision(12)));
  }
  return ticks;
}

/**
 * Widens a range outward to whole multiples of a nice step, so the outermost
 * grid lines sit at the top and the bottom of the plot and no candle is drawn
 * past a labelled line. The step leaves at most `maxTicks` gaps between lines.
 */
export function snapRange(range: PriceRange, maxTicks: number): PriceRange & { step: number } {
  const gaps = Math.max(1, Math.floor(maxTicks));
  let step = niceStep(range.max - range.min, gaps);
  const low = (s: number) => Math.floor(range.min / s + 1e-9) * s;
  const high = (s: number) => Math.ceil(range.max / s - 1e-9) * s;
  // Rounding out can add a gap at each end: take the next nice step until it fits.
  for (let i = 0; i < 20 && Math.round((high(step) - low(step)) / step) > gaps; i++) step = niceStep(step * 1.000001, 1);
  return { min: Number(low(step).toPrecision(12)), max: Number(high(step).toPrecision(12)), step };
}

/** Decimals needed to print every multiple of `step` exactly (capped at 8). */
export function stepDecimals(step: number): number {
  if (!(step > 0)) return 0;
  for (let decimals = 0; decimals <= 8; decimals++) {
    const scaled = step * 10 ** decimals;
    if (Math.abs(scaled - Math.round(scaled)) < 1e-6 * Math.max(1, scaled)) return decimals;
  }
  return 8;
}

/**
 * Decimals for a price shown on its own, matching the exchange's five
 * significant figures: 97,123 has none, 3,456.7 has one, 0.12345 has five.
 */
export function priceDecimals(price: number): number {
  if (!(price > 0)) return 0;
  const integerDigits = Math.floor(Math.log10(price)) + 1;
  return Math.min(8, Math.max(0, 5 - integerDigits));
}

/** Formats a price with thousands separators, for example 97123 to "97,123". */
export function formatPrice(price: number, decimals: number): string {
  const fixed = Math.abs(price).toFixed(decimals);
  const [whole = '0', fraction] = fixed.split('.');
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const sign = price < 0 && Number(fixed) !== 0 ? '-' : '';
  return fraction === undefined ? `${sign}${grouped}` : `${sign}${grouped}.${fraction}`;
}

/** Maps a price to a vertical position: `top` at range.max, `top + height` at range.min. */
export function priceToY(price: number, range: PriceRange, top: number, height: number): number {
  const span = range.max - range.min;
  if (!(span > 0)) return top + height / 2;
  return top + ((range.max - price) / span) * height;
}

const TIME_STEPS_MINUTES = [1, 2, 5, 10, 15, 30, 60, 120, 180, 240, 360, 720, 1440];

/**
 * Chooses which candles get a time label: those whose start falls on a round
 * multiple of a step (5, 10, 15, 30 minutes and so on), with at least
 * `minColumns` columns between labels. Returns indexes into `times`.
 */
export function timeTickIndexes(times: readonly number[], intervalMs: number, minColumns: number): number[] {
  if (times.length === 0 || !(intervalMs > 0)) return [];
  const minimumMs = Math.max(1, minColumns) * intervalMs;
  const stepMs =
    TIME_STEPS_MINUTES.map((minutes) => minutes * 60_000).find((ms) => ms >= minimumMs && ms % intervalMs === 0) ??
    Math.ceil(minimumMs / intervalMs) * intervalMs;
  const indexes: number[] = [];
  times.forEach((t, index) => {
    if (t % stepMs === 0) indexes.push(index);
  });
  return indexes;
}

/** "HH:MM" on a 24 hour clock, local time unless `utc` is set. */
export function formatTime(ms: number, utc = false): string {
  const date = new Date(ms);
  const hours = utc ? date.getUTCHours() : date.getHours();
  const minutes = utc ? date.getUTCMinutes() : date.getMinutes();
  return `${String(hours).padStart(2, '0')}:${String(minutes).padStart(2, '0')}`;
}

export interface Columns {
  /** Number of candle columns that fit. */
  count: number;
  /** Distance between candle centres, whole device pixels. */
  spacing: number;
  /** Body width, whole device pixels, same parity as the wick so the wick sits in the centre. */
  body: number;
  /** Wick width, whole device pixels. */
  wick: number;
}

/**
 * Fits candle columns into a plot `width` CSS pixels wide at device pixel
 * ratio `dpr`. Narrow plots get tighter columns so a phone still shows about
 * an hour of one minute candles.
 */
export function layoutColumns(width: number, dpr: number): Columns {
  const ratio = Math.max(1, dpr);
  const cssSpacing = width < 480 ? 6 : width < 800 ? 8 : 10;
  const spacing = Math.max(3, Math.round(cssSpacing * ratio));
  const wick = Math.max(1, Math.floor(ratio));
  let body = Math.max(wick, Math.round(spacing * 0.68));
  if ((body - wick) % 2 !== 0) body -= 1;
  if (body < wick) body = wick;
  const count = Math.max(8, Math.floor((width * ratio) / spacing));
  return { count, spacing, body, wick };
}

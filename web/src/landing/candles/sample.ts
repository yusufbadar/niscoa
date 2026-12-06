/**
 * The fixed sample series the chart plays when Bitfinex cannot be reached.
 * It is generated from a fixed seed, so every visitor sees the same candles.
 * It is not market data: prices sit around 100 on purpose so nobody mistakes
 * them for a real Bitcoin price, and the caption says "Sample data".
 */
import type { Candle } from './feed';

/** Steps inside one sample candle. The player shows one step per tick. */
export const SAMPLE_STEPS = 8;

const SEED = 0x6e15c0a;
const BASE = 100;

/** mulberry32: small, fast, good enough for drawing. */
function random(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface SampleCandle {
  candle: Candle;
  /** Close after each step, so the player can move the last candle the way a live one moves. */
  path: number[];
}

export interface SampleWalk {
  next(t: number): SampleCandle;
}

/** An endless walk of candles from the fixed seed. Same seed, same candles. */
export function createSampleWalk(seed = SEED): SampleWalk {
  const rand = random(seed);
  const gauss = () => {
    // Box-Muller with a guard against log(0).
    const u = Math.max(rand(), 1e-12);
    const v = rand();
    return Math.sqrt(-2 * Math.log(u)) * Math.cos(2 * Math.PI * v);
  };
  let price = BASE;
  let volatility = 0.0011;
  let trend = 0;
  return {
    next(t: number): SampleCandle {
      // Volatility drifts slowly between calm and busy stretches.
      volatility = Math.min(0.0024, Math.max(0.0005, volatility * Math.exp(gauss() * 0.12)));
      // A slow trend that changes now and then, pulled back towards the base.
      if (rand() < 0.04) trend = gauss() * 0.00035;
      const pull = ((BASE - price) / BASE) * 0.02;
      const open = price;
      let high = open;
      let low = open;
      const path: number[] = [];
      for (let step = 0; step < SAMPLE_STEPS; step++) {
        price *= 1 + trend / SAMPLE_STEPS + pull / SAMPLE_STEPS + (gauss() * volatility) / Math.sqrt(SAMPLE_STEPS);
        const round = Math.round(price * 100) / 100;
        path.push(round);
        // Wicks reach a little past the path, as trades between steps would.
        const reach = Math.abs(gauss()) * volatility * price * 0.25;
        high = Math.max(high, round + reach);
        low = Math.min(low, round - reach);
      }
      const close = path[path.length - 1] as number;
      price = close;
      const candle: Candle = {
        t,
        o: Math.round(open * 100) / 100,
        c: close,
        h: Math.round(Math.max(high, open, close) * 100) / 100,
        l: Math.round(Math.min(low, open, close) * 100) / 100,
        v: 0,
      };
      return { candle, path };
    },
  };
}

/** `count` sample candles ending at `lastT`, one `intervalMs` apart. */
export function sampleHistory(count: number, lastT: number, intervalMs: number, walk = createSampleWalk()): Candle[] {
  const out: Candle[] = [];
  for (let i = 0; i < count; i++) out.push(walk.next(lastT - (count - 1 - i) * intervalMs).candle);
  return out;
}

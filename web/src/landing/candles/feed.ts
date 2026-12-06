/**
 * Bitfinex WebSocket v2 candles channel: message parsing and series merging.
 * Pure functions only. The socket itself lives in chart.ts.
 *
 * Wire facts (from the Bitfinex research notes, observed live):
 * - Endpoint wss://api-pub.bitfinex.com/ws/2. The server greets with
 *   {"event":"info","version":2,"platform":{"status":1}}.
 * - Subscribe with {"event":"subscribe","channel":"candles","key":"trade:1m:tBTCUSD"}.
 *   The reply is {"event":"subscribed","channel":"candles","chanId":N,"key":...}.
 * - Candle fields are [MTS, OPEN, CLOSE, HIGH, LOW, VOLUME] (open, close, high, low order).
 * - The snapshot is [chanId, [[...], [...]]] with up to 240 candles, newest first.
 *   Only the newest MAX_CANDLES of a snapshot are kept, whatever its size.
 *   An unknown timeframe subscribes fine and returns an empty snapshot [chanId, []].
 * - Updates are [chanId, [MTS, ...]]. They re-send the current candle and
 *   sometimes the previous one.
 * - Heartbeats are [chanId, "hb"] every 15 s. A heartbeat can arrive before
 *   the "subscribed" event, so unknown channel ids are tolerated.
 * - Fields may be appended to frames in future (sequence numbers, timestamps),
 *   so array lengths are never fixed.
 * - Info codes: 20051 server restart (reconnect), 20060 maintenance start,
 *   20061 maintenance end (resubscribe). Errors carry a numeric code.
 * - Bitfinex omits minutes with no trades. fillGaps() puts flat candles there.
 */

export interface Candle {
  /** Start of the interval, milliseconds since the epoch. */
  t: number;
  o: number;
  h: number;
  l: number;
  c: number;
  v: number;
}

export type FeedMessage =
  | { kind: 'info'; version: number | undefined; code: number | undefined; platformUp: boolean | undefined }
  | { kind: 'subscribed'; chanId: number; key: string }
  | { kind: 'unsubscribed'; chanId: number }
  | { kind: 'error'; code: number | undefined; message: string }
  | { kind: 'pong' }
  | { kind: 'conf' }
  | { kind: 'heartbeat'; chanId: number }
  | { kind: 'snapshot'; chanId: number; candles: Candle[] }
  | { kind: 'update'; chanId: number; candle: Candle }
  | { kind: 'ignored' };

/** Timeframes the candles channel accepts. Bitfinex does not reject others, so check here. */
export const TIMEFRAMES: Readonly<Record<string, number>> = {
  '1m': 60_000,
  '5m': 300_000,
  '15m': 900_000,
  '30m': 1_800_000,
  '1h': 3_600_000,
  '3h': 10_800_000,
  '6h': 21_600_000,
  '12h': 43_200_000,
  '1D': 86_400_000,
  '1W': 604_800_000,
};

export const INFO_RESTART = 20051;
export const INFO_MAINTENANCE_START = 20060;
export const INFO_MAINTENANCE_END = 20061;

/** Most candles the chart holds, and most kept from one snapshot frame. */
export const MAX_CANDLES = 600;

/**
 * Highest price accepted. Far above any traded price, and low enough that
 * the price scale's padding and grid steps stay finite.
 */
export const MAX_PRICE = 1e15;

const DAY_MS = 86_400_000;

/**
 * What parseCandle checks times against. There is no check against the
 * visitor's clock: it can be hours off, and applyUpdate bounds the work of a
 * far-future time anyway.
 */
export interface ParseContext {
  /** Candle interval. Times must sit on its grid (on a day for weekly candles). */
  intervalMs?: number;
}

const IGNORED: FeedMessage = { kind: 'ignored' };

const isFiniteNumber = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);

/**
 * Reads one candle array. Returns undefined when a field is missing or not a
 * finite number, the time is not a safe integer, or a price is not in
 * (0, MAX_PRICE]. With an interval, the time must also sit on its grid.
 * High and low are widened to contain open and close, so a malformed candle
 * can never draw a body outside its wick.
 */
export function parseCandle(raw: unknown, context: ParseContext = {}): Candle | undefined {
  if (!Array.isArray(raw) || raw.length < 6) return undefined;
  const [t, o, c, h, l, v] = raw as unknown[];
  if (!isFiniteNumber(t) || !isFiniteNumber(o) || !isFiniteNumber(c) || !isFiniteNumber(h) || !isFiniteNumber(l)) {
    return undefined;
  }
  if (!Number.isSafeInteger(t) || t < 0) return undefined;
  for (const price of [o, c, h, l]) if (price <= 0 || price > MAX_PRICE) return undefined;
  const { intervalMs } = context;
  if (intervalMs !== undefined && intervalMs > 0 && t % Math.min(intervalMs, DAY_MS) !== 0) return undefined;
  return {
    t,
    o,
    c,
    h: Math.max(h, o, c),
    l: Math.min(l, o, c),
    v: isFiniteNumber(v) ? v : 0,
  };
}

/** Parses one WebSocket text frame. Never throws. */
export function parseMessage(text: string, context: ParseContext = {}): FeedMessage {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return IGNORED;
  }

  if (Array.isArray(data)) {
    const [chanId, payload] = data as unknown[];
    if (!isFiniteNumber(chanId)) return IGNORED;
    if (payload === 'hb') return { kind: 'heartbeat', chanId };
    if (!Array.isArray(payload)) return IGNORED;
    if (payload.length === 0) return { kind: 'snapshot', chanId, candles: [] };
    if (Array.isArray(payload[0])) {
      const candles: Candle[] = [];
      for (const item of payload) {
        const candle = parseCandle(item, context);
        if (candle) candles.push(candle);
      }
      // Keep the newest only, so a huge frame cannot grow the series.
      return { kind: 'snapshot', chanId, candles: normaliseSeries(candles).slice(-MAX_CANDLES) };
    }
    const candle = parseCandle(payload, context);
    return candle ? { kind: 'update', chanId, candle } : IGNORED;
  }

  if (data === null || typeof data !== 'object') return IGNORED;
  const event = data as Record<string, unknown>;
  switch (event.event) {
    case 'info': {
      const platform = event.platform as Record<string, unknown> | undefined;
      return {
        kind: 'info',
        version: isFiniteNumber(event.version) ? event.version : undefined,
        code: isFiniteNumber(event.code) ? event.code : undefined,
        platformUp: platform && isFiniteNumber(platform.status) ? platform.status === 1 : undefined,
      };
    }
    case 'subscribed':
      if (event.channel !== 'candles' || !isFiniteNumber(event.chanId)) return IGNORED;
      return { kind: 'subscribed', chanId: event.chanId, key: typeof event.key === 'string' ? event.key : '' };
    case 'unsubscribed':
      return isFiniteNumber(event.chanId) ? { kind: 'unsubscribed', chanId: event.chanId } : IGNORED;
    case 'error':
      return {
        kind: 'error',
        code: isFiniteNumber(event.code) ? event.code : undefined,
        message: typeof event.msg === 'string' ? event.msg : '',
      };
    case 'pong':
      return { kind: 'pong' };
    case 'conf':
      return { kind: 'conf' };
    default:
      return IGNORED;
  }
}

/** Sorts by time, oldest first, and keeps the last copy of each duplicate time. */
export function normaliseSeries(candles: readonly Candle[]): Candle[] {
  const byTime = new Map<number, Candle>();
  for (const candle of candles) byTime.set(candle.t, candle);
  return [...byTime.values()].sort((a, b) => a.t - b.t);
}

export type MergeResult = 'appended' | 'replaced-last' | 'replaced-earlier' | 'inserted' | 'ignored';

/**
 * Applies one update to a series sorted oldest first, in place.
 * - Newer than the last candle: appended (the chart slides one step).
 * - Same time as the last candle: the last candle is replaced (it moves).
 * - Same time as an earlier candle: that candle is replaced (a late correction).
 * - Between two candles with no match: inserted in order.
 * - Older than the first candle: ignored.
 */
export function mergeCandle(series: Candle[], candle: Candle): MergeResult {
  const last = series[series.length - 1];
  if (!last || candle.t > last.t) {
    series.push(candle);
    return 'appended';
  }
  if (candle.t === last.t) {
    series[series.length - 1] = candle;
    return 'replaced-last';
  }
  const first = series[0];
  if (!first || candle.t < first.t) return 'ignored';
  let low = 0;
  let high = series.length - 1;
  while (low <= high) {
    const mid = (low + high) >> 1;
    const at = series[mid] as Candle;
    if (at.t === candle.t) {
      series[mid] = candle;
      return 'replaced-earlier';
    }
    if (at.t < candle.t) low = mid + 1;
    else high = mid - 1;
  }
  series.splice(low, 0, candle);
  return 'inserted';
}

/**
 * Fills missing intervals with flat candles at the previous close, so every
 * column of the chart is one interval wide. Input must be sorted oldest first.
 * At most `maxFill` candles are added per gap. The result holds at most
 * `maxOut` candles, the newest, and no more are ever built: the fill runs
 * from the newest candle back and stops when the output is full.
 */
export function fillGaps(candles: readonly Candle[], intervalMs: number, maxFill = 240, maxOut = Infinity): Candle[] {
  const out: Candle[] = []; // newest first until the end
  for (let i = candles.length - 1; i >= 0 && out.length < maxOut; i--) {
    const candle = candles[i] as Candle;
    const newer = candles[i + 1];
    if (newer && intervalMs > 0) {
      const count = Math.min(maxFill, Math.ceil((newer.t - candle.t) / intervalMs) - 1);
      const p = candle.c;
      for (let k = count; k >= 1 && out.length < maxOut; k--) {
        out.push({ t: candle.t + k * intervalMs, o: p, h: p, l: p, c: p, v: 0 });
      }
    }
    if (out.length < maxOut) out.push(candle);
  }
  return out.reverse();
}

export interface ApplyResult {
  /** Candles appended, flat fills included. */
  appended: number;
  /** Result of the last merge. */
  result: MergeResult;
}

/**
 * Applies one live update to a series sorted oldest first, in place, and
 * trims it to `maxCandles`. A gap after the last candle is filled first.
 * The fill is one bounded call: only the newest `maxCandles` can stay, so
 * no more are built, however far ahead the update is.
 */
export function applyUpdate(series: Candle[], candle: Candle, intervalMs: number, maxCandles = MAX_CANDLES): ApplyResult {
  const last = series[series.length - 1];
  let items: Candle[] = [candle];
  if (last && candle.t > last.t + intervalMs) {
    // Bitfinex skips minutes with no trades: fill them so columns stay one interval wide.
    items = fillGaps([last, candle], intervalMs, Infinity, maxCandles).filter((item) => item !== last);
  }
  let appended = 0;
  let result: MergeResult = 'ignored';
  for (const item of items) {
    result = mergeCandle(series, item);
    if (result === 'appended') appended += 1;
  }
  if (series.length > maxCandles) series.splice(0, series.length - maxCandles);
  return { appended, result };
}

/** "tBTCUSD" or "BTCUSD" to "BTC/USD", "tAVAX:USD" to "AVAX/USD". */
export function pairLabel(symbol: string): string {
  const bare = symbol.startsWith('t') ? symbol.slice(1) : symbol;
  const colon = bare.indexOf(':');
  if (colon !== -1) return `${bare.slice(0, colon)}/${bare.slice(colon + 1)}`;
  if (bare.length === 6) return `${bare.slice(0, 3)}/${bare.slice(3)}`;
  return bare;
}

/** The channel key for a symbol and timeframe, for example "trade:1m:tBTCUSD". */
export function candleKey(symbol: string, timeframe: string): string {
  const full = symbol.startsWith('t') ? symbol : `t${symbol}`;
  return `trade:${timeframe}:${full}`;
}

/** "1m" to "1 minute", "15m" to "15 minute", "1h" to "1 hour", "1D" to "1 day". */
export function timeframeWords(timeframe: string): string {
  const match = /^(\d+)([mhDW])$/.exec(timeframe);
  if (!match) return timeframe;
  const unit = { m: 'minute', h: 'hour', D: 'day', W: 'week' }[match[2] as 'm' | 'h' | 'D' | 'W'];
  return `${match[1]} ${unit}`;
}

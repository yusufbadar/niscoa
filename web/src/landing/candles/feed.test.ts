import { describe, expect, it } from 'vitest';
import {
  applyUpdate,
  type Candle,
  candleKey,
  fillGaps,
  MAX_CANDLES,
  MAX_PRICE,
  mergeCandle,
  normaliseSeries,
  pairLabel,
  parseCandle,
  parseMessage,
  timeframeWords,
} from './feed';

const candle = (t: number, o: number, c: number, h: number, l: number, v = 1): Candle => ({ t, o, c, h, l, v });

describe('parseMessage', () => {
  it('reads the info greeting', () => {
    const message = parseMessage('{"event":"info","version":2,"serverId":"a2d0","platform":{"status":1}}');
    expect(message).toEqual({ kind: 'info', version: 2, code: undefined, platformUp: true });
  });

  it('reads info codes for restart and maintenance', () => {
    expect(parseMessage('{"event":"info","code":20051,"msg":"Stopping"}')).toMatchObject({ kind: 'info', code: 20051 });
    expect(parseMessage('{"event":"info","code":20060,"msg":"Entering maintenance"}')).toMatchObject({ kind: 'info', code: 20060 });
    expect(parseMessage('{"event":"info","version":2,"platform":{"status":0}}')).toMatchObject({ platformUp: false });
  });

  it('reads the subscribed event for candles only', () => {
    expect(parseMessage('{"event":"subscribed","channel":"candles","chanId":149887,"key":"trade:1m:tBTCUSD"}')).toEqual({
      kind: 'subscribed',
      chanId: 149887,
      key: 'trade:1m:tBTCUSD',
    });
    expect(parseMessage('{"event":"subscribed","channel":"book","chanId":5,"symbol":"tBTCUSD"}')).toEqual({ kind: 'ignored' });
  });

  it('reads error events with their code', () => {
    expect(parseMessage('{"channel":"candles","event":"error","msg":"subscribe: dup","code":10301,"chanId":10}')).toEqual({
      kind: 'error',
      code: 10301,
      message: 'subscribe: dup',
    });
    expect(parseMessage('{"event":"error","msg":"event: invalid (frobnicate)","code":10000}')).toMatchObject({ code: 10000 });
  });

  it('reads heartbeats, with or without sequence fields', () => {
    expect(parseMessage('[139371,"hb"]')).toEqual({ kind: 'heartbeat', chanId: 139371 });
    expect(parseMessage('[149886,"hb",539,1796509876726]')).toEqual({ kind: 'heartbeat', chanId: 149886 });
  });

  it('reads an update in open, close, high, low order', () => {
    const message = parseMessage('[149887,[1796509860000,43806,43788,43810,43781,0.06831744000000001],348,1796509874590]');
    expect(message).toEqual({
      kind: 'update',
      chanId: 149887,
      candle: { t: 1796509860000, o: 43806, c: 43788, h: 43810, l: 43781, v: 0.06831744000000001 },
    });
  });

  it('reads a snapshot, newest first on the wire, oldest first after parsing', () => {
    const message = parseMessage(
      '[7,[[1796509920000,10,11,12,9,1],[1796509860000,9,10,10.5,8.5,2],[1796509800000,8,9,9.5,7.5,3]]]',
    );
    expect(message.kind).toBe('snapshot');
    if (message.kind !== 'snapshot') return;
    expect(message.candles.map((c) => c.t)).toEqual([1796509800000, 1796509860000, 1796509920000]);
  });

  it('drops duplicate times in a snapshot, keeping the later copy', () => {
    const message = parseMessage('[7,[[120000,2,3,4,1,1],[60000,1,2,2,1,1],[120000,2,2.5,4,1,9]]]');
    if (message.kind !== 'snapshot') throw new Error('not a snapshot');
    expect(message.candles).toHaveLength(2);
    expect(message.candles[1]).toMatchObject({ t: 120000, c: 2.5, v: 9 });
  });

  it('reads an empty snapshot, which an unknown timeframe produces', () => {
    expect(parseMessage('[31,[]]')).toEqual({ kind: 'snapshot', chanId: 31, candles: [] });
  });

  it('skips malformed candles inside a snapshot', () => {
    const message = parseMessage('[7,[[60000,1,2,2,1,1],[120000,"x",2,2,1,1],[180000,1,2]]]');
    if (message.kind !== 'snapshot') throw new Error('not a snapshot');
    expect(message.candles).toHaveLength(1);
  });

  it('ignores trades, checksums, other channels, pongs of other shapes and junk', () => {
    expect(parseMessage('[102234,"te",[2026653341,1796509872009,0.00113109,43788]]')).toEqual({ kind: 'ignored' });
    expect(parseMessage('[358647,"cs",-1234]')).toEqual({ kind: 'ignored' });
    expect(parseMessage('not json')).toEqual({ kind: 'ignored' });
    expect(parseMessage('null')).toEqual({ kind: 'ignored' });
    expect(parseMessage('{"event":"pong","cid":4242,"ts":1}')).toEqual({ kind: 'pong' });
    expect(parseMessage('{"event":"conf","status":"OK","flags":229376}')).toEqual({ kind: 'conf' });
  });
});

describe('parseCandle', () => {
  it('widens high and low to contain open and close', () => {
    expect(parseCandle([60000, 10, 12, 11, 10.5, 1])).toEqual({ t: 60000, o: 10, c: 12, h: 12, l: 10, v: 1 });
  });

  it('rejects missing, non-finite and non-positive prices', () => {
    expect(parseCandle([60000, 10, 12, 13])).toBeUndefined();
    expect(parseCandle([60000, 0, 12, 13, 9, 1])).toBeUndefined();
    expect(parseCandle([60000, 10, null, 13, 9, 1])).toBeUndefined();
    expect(parseCandle('candle')).toBeUndefined();
  });

  it('treats a missing volume as zero', () => {
    expect(parseCandle([60000, 10, 12, 13, 9, null])?.v).toBe(0);
  });
});

describe('mergeCandle', () => {
  const base = () => [candle(60000, 1, 2, 2, 1), candle(120000, 2, 3, 3, 2), candle(180000, 3, 4, 4, 3)];

  it('appends a newer candle', () => {
    const series = base();
    expect(mergeCandle(series, candle(240000, 4, 5, 5, 4))).toBe('appended');
    expect(series.map((c) => c.t)).toEqual([60000, 120000, 180000, 240000]);
  });

  it('replaces the last candle when the time matches', () => {
    const series = base();
    expect(mergeCandle(series, candle(180000, 3, 3.5, 4.2, 3))).toBe('replaced-last');
    expect(series).toHaveLength(3);
    expect(series[2]).toMatchObject({ c: 3.5, h: 4.2 });
  });

  it('replaces an earlier candle that arrives late (the previous candle is re-sent)', () => {
    const series = base();
    expect(mergeCandle(series, candle(120000, 2, 2.8, 3.1, 1.9))).toBe('replaced-earlier');
    expect(series).toHaveLength(3);
    expect(series[1]).toMatchObject({ c: 2.8 });
  });

  it('inserts an out-of-order candle between two others', () => {
    const series = [candle(60000, 1, 2, 2, 1), candle(180000, 3, 4, 4, 3)];
    expect(mergeCandle(series, candle(120000, 2, 3, 3, 2))).toBe('inserted');
    expect(series.map((c) => c.t)).toEqual([60000, 120000, 180000]);
  });

  it('ignores a candle older than the first one', () => {
    const series = base();
    expect(mergeCandle(series, candle(0, 1, 1, 1, 1))).toBe('ignored');
    expect(series).toHaveLength(3);
  });

  it('starts an empty series', () => {
    const series: Candle[] = [];
    expect(mergeCandle(series, candle(60000, 1, 1, 1, 1))).toBe('appended');
    expect(series).toHaveLength(1);
  });

  it('is idempotent for a duplicate update', () => {
    const series = base();
    const update = candle(180000, 3, 3.7, 4, 3);
    mergeCandle(series, update);
    mergeCandle(series, update);
    expect(series).toHaveLength(3);
    expect(series[2]).toEqual(update);
  });
});

describe('normaliseSeries', () => {
  it('sorts and removes duplicates', () => {
    const out = normaliseSeries([candle(180000, 1, 1, 1, 1), candle(60000, 1, 1, 1, 1), candle(180000, 2, 2, 2, 2)]);
    expect(out.map((c) => [c.t, c.o])).toEqual([
      [60000, 1],
      [180000, 2],
    ]);
  });
});

describe('fillGaps', () => {
  it('puts flat candles at the previous close in skipped minutes', () => {
    const out = fillGaps([candle(60000, 1, 2, 2, 1), candle(240000, 2, 3, 3, 2)], 60000);
    expect(out.map((c) => c.t)).toEqual([60000, 120000, 180000, 240000]);
    expect(out[1]).toEqual({ t: 120000, o: 2, h: 2, l: 2, c: 2, v: 0 });
  });

  it('leaves a continuous series alone', () => {
    const series = [candle(60000, 1, 2, 2, 1), candle(120000, 2, 3, 3, 2)];
    expect(fillGaps(series, 60000)).toEqual(series);
  });

  it('bounds the number of filled candles per gap', () => {
    const out = fillGaps([candle(0, 1, 1, 1, 1), candle(60000 * 10_000, 1, 1, 1, 1)], 60000, 5);
    expect(out).toHaveLength(7);
  });
});

describe('labels', () => {
  it('names pairs and channel keys', () => {
    expect(pairLabel('tBTCUSD')).toBe('BTC/USD');
    expect(pairLabel('tAVAX:USD')).toBe('AVAX/USD');
    expect(candleKey('tBTCUSD', '1m')).toBe('trade:1m:tBTCUSD');
    expect(candleKey('ETHUSD', '5m')).toBe('trade:5m:tETHUSD');
  });

  it('says timeframes in words', () => {
    expect(timeframeWords('1m')).toBe('1 minute');
    expect(timeframeWords('15m')).toBe('15 minute');
    expect(timeframeWords('1h')).toBe('1 hour');
    expect(timeframeWords('1D')).toBe('1 day');
  });
});

const MINUTE = 60_000;
const NOW = Date.UTC(2026, 11, 6, 12, 0, 0);
const flat = (t: number, p = 100): Candle => ({ t, o: p, h: p, l: p, c: p, v: 1 });
const spaced = (n: number, gapIntervals: number, end = NOW) =>
  Array.from({ length: n }, (_, i) => flat(end - (n - 1 - i) * gapIntervals * MINUTE));

describe('series bounds (audit lead 1)', () => {
  it('fillGaps builds no more than maxOut candles and keeps the newest', () => {
    const input = spaced(1_000, 241);
    const out = fillGaps(input, MINUTE, 240, MAX_CANDLES);
    expect(out).toHaveLength(MAX_CANDLES);
    expect(out[out.length - 1]).toBe(input[input.length - 1]);
    for (let i = 1; i < out.length; i++) expect((out[i] as Candle).t).toBeGreaterThan((out[i - 1] as Candle).t);
  });

  it('fillGaps with a cap returns the tail of the uncapped result', () => {
    const input = [flat(0), flat(4 * MINUTE, 101), flat(5 * MINUTE, 102), flat(9 * MINUTE, 103)];
    const full = fillGaps(input, MINUTE);
    expect(full).toHaveLength(10);
    expect(fillGaps(input, MINUTE, 240, 7)).toEqual(full.slice(-7));
    expect(fillGaps(input, MINUTE, 2)).toEqual(fillGaps(input, MINUTE, 2, Infinity));
  });

  it('parseMessage keeps only the newest MAX_CANDLES of one snapshot frame', () => {
    const input = spaced(2_000, 1);
    const wire = [...input].reverse().map((c) => [c.t, c.o, c.c, c.h, c.l, c.v]);
    const message = parseMessage(JSON.stringify([7, wire]));
    if (message.kind !== 'snapshot') throw new Error('not a snapshot');
    expect(message.candles).toHaveLength(MAX_CANDLES);
    expect(message.candles[0]?.t).toBe(input[2_000 - MAX_CANDLES]?.t);
    expect(message.candles[MAX_CANDLES - 1]?.t).toBe(NOW);
  });
});

describe('candle times (audit lead 2)', () => {
  const context = { intervalMs: MINUTE };

  it('accepts only safe integer times', () => {
    expect(parseCandle([NOW + 0.5, 1, 1, 1, 1, 1])).toBeUndefined();
    expect(parseCandle([2 ** 53, 1, 1, 1, 1, 1])).toBeUndefined();
    expect(parseCandle([1e22, 1, 1, 1, 1, 1])).toBeUndefined();
    expect(parseCandle([NOW, 1, 1, 1, 1, 1])?.t).toBe(NOW);
  });

  it('accepts only times aligned to the interval when it is known', () => {
    expect(parseCandle([NOW + 1_000, 1, 1, 1, 1, 1], context)).toBeUndefined();
    expect(parseCandle([NOW - MINUTE, 1, 1, 1, 1, 1], context)?.t).toBe(NOW - MINUTE);
    // Weekly candles only need to start on a day.
    const day = 86_400_000;
    expect(parseCandle([NOW - 6 * 3_600_000, 1, 1, 1, 1, 1], { intervalMs: 7 * day })).toBeUndefined();
    expect(parseCandle([NOW - 12 * 3_600_000 - day * 3, 1, 1, 1, 1, 1], { intervalMs: 7 * day })).toBeDefined();
  });

  it('does not judge times by the visitor clock, which may be wrong', () => {
    // A slow visitor clock must not refuse honest candles. applyUpdate bounds the work instead.
    expect(parseCandle([NOW + 24 * 60 * MINUTE, 1, 1, 1, 1, 1], context)?.t).toBe(NOW + 24 * 60 * MINUTE);
    expect(parseCandle([999_999_960_000_000, 1, 1, 1, 1, 1], context)?.t).toBe(999_999_960_000_000);
  });

  it('parseMessage applies the same checks to updates and snapshots', () => {
    expect(parseMessage(`[7,[${NOW + 1_000},1,1,1,1,1]]`, context)).toEqual({ kind: 'ignored' });
    expect(parseMessage(`[7,[${2 ** 53},1,1,1,1,1]]`, context)).toEqual({ kind: 'ignored' });
    const snapshot = parseMessage(`[7,[[${NOW + 1_000},1,1,1,1,1],[${NOW},1,1,1,1,1]]]`, context);
    expect(snapshot).toMatchObject({ kind: 'snapshot', candles: [{ t: NOW }] });
  });
});

describe('candle prices', () => {
  it('refuses any price above MAX_PRICE, so the scale never overflows', () => {
    expect(parseCandle([NOW, MAX_PRICE, MAX_PRICE, MAX_PRICE, MAX_PRICE, 1])?.h).toBe(MAX_PRICE);
    const huge = 1.7e308;
    expect(parseCandle([NOW, huge, 1, 1, 1, 1])).toBeUndefined();
    expect(parseCandle([NOW, 1, huge, 1, 1, 1])).toBeUndefined();
    expect(parseCandle([NOW, 1, 1, huge, 1, 1])).toBeUndefined();
    expect(parseCandle([NOW, 1, 1, 1, huge, 1])).toBeUndefined();
    expect(parseCandle([NOW, 1, 1, 1, 1, huge])?.v).toBe(huge);
    expect(parseMessage(`[7,[${NOW},1.7e308,1.7e308,1.7e308,1.7e308,1]]`)).toEqual({ kind: 'ignored' });
  });
});

describe('applyUpdate', () => {
  it('fills a far-future gap with a bounded loop and keeps the window', () => {
    const far = 1e15 - (1e15 % MINUTE);
    const series = spaced(MAX_CANDLES, 1);
    const result = applyUpdate(series, flat(far), MINUTE);
    expect(series).toHaveLength(MAX_CANDLES);
    expect(series[series.length - 1]?.t).toBe(far);
    expect(series[0]?.t).toBe(far - (MAX_CANDLES - 1) * MINUTE);
    expect(result).toEqual({ appended: MAX_CANDLES, result: 'appended' });
  });

  it('ends even where adding an interval no longer moves the time', () => {
    const series = [flat(2 ** 70)];
    applyUpdate(series, flat(2 ** 71), MINUTE);
    expect(series.length).toBeLessThanOrEqual(MAX_CANDLES);
    expect(series[series.length - 1]?.t).toBe(2 ** 71);
  });

  it('closes a small gap the same way as before', () => {
    const series = [flat(0), flat(MINUTE, 101)];
    expect(applyUpdate(series, flat(4 * MINUTE, 102), MINUTE)).toEqual({ appended: 3, result: 'appended' });
    expect(series.map((c) => [c.t, c.c])).toEqual([
      [0, 100],
      [MINUTE, 101],
      [2 * MINUTE, 101],
      [3 * MINUTE, 101],
      [4 * MINUTE, 102],
    ]);
  });

  it('trims an inserted candle to the window', () => {
    const series = spaced(MAX_CANDLES + 1, 1).filter((_, i) => i !== 300);
    expect(series).toHaveLength(MAX_CANDLES);
    const missing = NOW - (MAX_CANDLES - 300) * MINUTE;
    expect(applyUpdate(series, flat(missing), MINUTE)).toEqual({ appended: 0, result: 'inserted' });
    expect(series).toHaveLength(MAX_CANDLES);
    expect(series.some((c) => c.t === missing)).toBe(true);
  });

  it('replaces the last candle and appends the next one', () => {
    const series = [flat(0), flat(MINUTE)];
    expect(applyUpdate(series, flat(MINUTE, 105), MINUTE)).toEqual({ appended: 0, result: 'replaced-last' });
    expect(applyUpdate(series, flat(2 * MINUTE, 106), MINUTE)).toEqual({ appended: 1, result: 'appended' });
    expect(series).toHaveLength(3);
  });
});

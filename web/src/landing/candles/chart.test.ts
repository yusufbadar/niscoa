/**
 * The chart's socket handling, driven through stubs. No test opens a real
 * socket: WebSocket is a fake that refuses any other URL and never touches
 * the network. Timers, Date and performance are fake.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Candle, FeedMessage } from './feed';

const spy = vi.hoisted(() => ({
  fillGapsOut: [] as number[],
  filled: undefined as Candle[] | undefined,
  series: undefined as Candle[] | undefined,
  throwOn: '',
  // Frames whose parse result a test forces, to reach the drawing code directly.
  forced: new Map<string, FeedMessage>(),
  context: null as unknown,
}));

vi.mock('./feed', async (importOriginal) => {
  const real = await importOriginal<typeof import('./feed')>();
  return {
    ...real,
    fillGaps: (...args: Parameters<typeof real.fillGaps>) => {
      const out = real.fillGaps(...args);
      spy.fillGapsOut.push(out.length);
      spy.filled = out;
      return out;
    },
    applyUpdate: (...args: Parameters<typeof real.applyUpdate>) => {
      spy.series = args[0];
      return real.applyUpdate(...args);
    },
    parseMessage: (...args: Parameters<typeof real.parseMessage>) => {
      if (spy.throwOn && args[0] === spy.throwOn) throw new Error('bad frame');
      const forced = spy.forced.get(args[0]);
      return forced ?? real.parseMessage(...args);
    },
  };
});

import { type CandleChartHandle, createCandleChart } from './chart';
import { DEFAULT_THEME } from './themes';

const ENDPOINT = 'wss://api-pub.bitfinex.com/ws/2';
const KEY = 'trade:1m:tBTCUSD';
const MINUTE = 60_000;
const NOW = Date.UTC(2026, 11, 6, 12, 0, 0);
const MAX_CANDLES = 600;

class FakeSocket {
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;
  static all: FakeSocket[] = [];

  readyState = 0;
  readonly createdAt = Date.now();
  /** When the socket stopped being CONNECTING: opened or closed. */
  leftConnectingAt: number | undefined;
  readonly sent: string[] = [];
  closeCalls = 0;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: unknown }) => void) | null = null;
  onclose: (() => void) | null = null;
  onerror: (() => void) | null = null;

  constructor(url: string) {
    if (url !== ENDPOINT) throw new Error(`unexpected url ${url}`);
    FakeSocket.all.push(this);
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {
    this.closeCalls += 1;
    if (this.readyState >= FakeSocket.CLOSING) return;
    this.leftConnectingAt ??= Date.now();
    this.readyState = FakeSocket.CLOSING;
    setTimeout(() => {
      this.readyState = FakeSocket.CLOSED;
      this.onclose?.();
    }, 0);
  }

  open() {
    this.leftConnectingAt ??= Date.now();
    this.readyState = FakeSocket.OPEN;
    this.onopen?.();
  }

  /** The server starts the close. The close event comes `delay` ms later. */
  serverClose(delay = 0) {
    if (this.readyState >= FakeSocket.CLOSING) return;
    this.readyState = FakeSocket.CLOSING;
    setTimeout(() => {
      this.readyState = FakeSocket.CLOSED;
      this.onclose?.();
    }, delay);
  }

  receive(value: unknown) {
    this.onmessage?.({ data: typeof value === 'string' ? value : JSON.stringify(value) });
  }
}

function fakeElement() {
  return {
    className: '',
    textContent: '',
    dataset: {} as Record<string, string>,
    width: 0,
    height: 0,
    childNodes: [] as unknown[],
    classList: { contains: () => false, add() {}, remove() {}, toggle() {} },
    setAttribute() {},
    append() {},
    replaceChildren() {},
    addEventListener() {},
    removeEventListener() {},
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 0, height: 0 }),
    getContext: () => spy.context,
  };
}

const doc = {
  visibilityState: 'visible' as 'visible' | 'hidden',
  listeners: new Set<() => void>(),
  createElement: () => fakeElement(),
  addEventListener(type: string, listener: () => void) {
    if (type === 'visibilitychange') this.listeners.add(listener);
  },
  removeEventListener(type: string, listener: () => void) {
    if (type === 'visibilitychange') this.listeners.delete(listener);
  },
};

type IntersectCallback = (entries: { isIntersecting: boolean }[]) => void;
/** Every IntersectionObserver the chart made, with its options. */
let observers: { callback: IntersectCallback; rootMargin: string }[] = [];
/** Moves the chart into or out of every observer's area at once. */
const intersect: IntersectCallback = (entries) => {
  for (const observer of observers) observer.callback(entries);
};
let resize: (entries: unknown[]) => void = () => undefined;
let chart: CandleChartHandle | undefined;

const flat = (t: number, p = 100): Candle => ({ t, o: p, h: p, l: p, c: p, v: 1 });
const spaced = (n: number, gapIntervals: number, end = NOW) =>
  Array.from({ length: n }, (_, i) => flat(end - (n - 1 - i) * gapIntervals * MINUTE));
const wire = (c: Candle) => [c.t, c.o, c.c, c.h, c.l, c.v];
const snapshotFrame = (candles: Candle[], chanId = 7) => [chanId, [...candles].reverse().map(wire)];
const subscribed = (chanId = 7) => ({ event: 'subscribed', channel: 'candles', chanId, key: KEY });

function mount(): CandleChartHandle {
  chart = createCandleChart(fakeElement() as unknown as HTMLElement);
  intersect([{ isIntersecting: true }]);
  return chart;
}

function latest(): FakeSocket {
  const ws = FakeSocket.all[FakeSocket.all.length - 1];
  if (!ws) throw new Error('no socket');
  return ws;
}

function goLive(ws: FakeSocket, candles: Candle[]) {
  ws.open();
  ws.receive(subscribed());
  ws.receive(snapshotFrame(candles));
}

function setVisible(visible: boolean) {
  doc.visibilityState = visible ? 'visible' : 'hidden';
  for (const listener of doc.listeners) listener();
}

/** Largest number of sockets opened in any 60 s window. */
function busiestMinute(): number {
  const times = FakeSocket.all.map((ws) => ws.createdAt);
  let most = 0;
  for (const start of times) most = Math.max(most, times.filter((t) => t >= start && t < start + MINUTE).length);
  return most;
}

function gaps(): number[] {
  const times = FakeSocket.all.map((ws) => ws.createdAt);
  return times.slice(1).map((t, i) => t - (times[i] as number));
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date', 'performance'], now: NOW });
  FakeSocket.all = [];
  spy.fillGapsOut = [];
  spy.filled = undefined;
  spy.series = undefined;
  spy.throwOn = '';
  spy.forced.clear();
  spy.context = null;
  doc.visibilityState = 'visible';
  doc.listeners.clear();
  observers = [];
  vi.stubGlobal('window', globalThis);
  vi.stubGlobal('document', doc);
  vi.stubGlobal('WebSocket', FakeSocket);
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(callback: IntersectCallback, options?: { rootMargin?: string }) {
        observers.push({ callback, rootMargin: options?.rootMargin ?? '0px' });
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(callback: typeof resize) {
        resize = callback;
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.stubGlobal('requestAnimationFrame', () => 1);
  vi.stubGlobal('cancelAnimationFrame', () => undefined);
  // Shortest jitter: the worst case for a retry storm.
  vi.spyOn(Math, 'random').mockReturnValue(0);
});

afterEach(() => {
  chart?.destroy();
  chart = undefined;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('snapshot bounds (audit lead 1)', () => {
  it('builds at most MAX_CANDLES plus one gap from a snapshot of spaced candles', () => {
    mount();
    spy.fillGapsOut = [];
    goLive(latest(), spaced(1_000, 241));
    expect(chart?.state).toBe('live');
    expect(spy.fillGapsOut.length).toBeGreaterThan(0);
    for (const length of spy.fillGapsOut) expect(length).toBeLessThanOrEqual(MAX_CANDLES + 241);
  });

  it('refuses a second snapshot and a second subscription on the same socket', () => {
    mount();
    const ws = latest();
    goLive(ws, spaced(10, 1));
    const calls = spy.fillGapsOut.length;
    ws.receive(snapshotFrame(spaced(500, 241)));
    ws.receive(subscribed(8));
    ws.receive(snapshotFrame(spaced(500, 241), 8));
    expect(spy.fillGapsOut).toHaveLength(calls);
    ws.receive([7, wire(flat(NOW + MINUTE, 101))]);
    expect(spy.series).toHaveLength(11);
  });
});

describe('frame faults (audit lead 2)', () => {
  it('applies a far-future update with bounded work and keeps the socket', () => {
    // No clock check: the visitor's clock may be wrong. The work stays within one window.
    mount();
    const ws = latest();
    goLive(ws, spaced(10, 1));
    const far = 999_999_960_000_000;
    expect(() => ws.receive([7, [far, 100, 100, 100, 100, 1]])).not.toThrow();
    expect(spy.series).toHaveLength(MAX_CANDLES);
    expect(spy.series?.at(-1)?.t).toBe(far);
    expect(ws.closeCalls).toBe(0);
    expect(chart?.state).toBe('live');
  });

  it('drops an unaligned update and keeps applying real ones', () => {
    mount();
    const ws = latest();
    goLive(ws, spaced(10, 1));
    ws.receive([7, [NOW + MINUTE + 1, 100, 100, 100, 100, 1]]);
    expect(spy.series).toBeUndefined();
    ws.receive([7, wire(flat(NOW + MINUTE, 101))]);
    expect(spy.series).toHaveLength(11);
    expect(spy.series?.at(-1)).toMatchObject({ t: NOW + MINUTE, c: 101 });
  });

  it('closes the socket when one frame throws, ignores later frames on it, and retries with backoff', () => {
    mount();
    const ws = latest();
    goLive(ws, spaced(10, 1));
    spy.throwOn = '[7,"boom"]';
    expect(() => ws.receive('[7,"boom"]')).not.toThrow();
    expect(ws.closeCalls).toBe(1);
    ws.receive([7, wire(flat(NOW + MINUTE, 101))]);
    expect(spy.series).toBeUndefined();
    vi.advanceTimersByTime(0);
    expect(chart?.state).toBe('connecting');
    expect(FakeSocket.all).toHaveLength(1);
    vi.advanceTimersByTime(1_000);
    expect(FakeSocket.all).toHaveLength(2);
  });
});

describe('reconnect loop', () => {
  it('cannot be driven into a storm by restart codes, errors, empty snapshots and visibility toggles', () => {
    mount();
    let handled = 0;
    // Ten minutes in 200 ms steps. Every socket gets the worst venue script,
    // and the tab flips between hidden and visible on every step.
    for (let step = 0; step < 3_000; step++) {
      while (handled < FakeSocket.all.length) {
        const ws = FakeSocket.all[handled++] as FakeSocket;
        ws.open();
        ws.receive(subscribed());
        ws.receive(snapshotFrame(spaced(5, 1)));
        ws.receive({ event: 'info', code: 20051 });
        ws.receive({ event: 'info', code: 20061 });
        ws.receive({ event: 'error', code: 10000, msg: 'x' });
        ws.receive([7, []]);
      }
      setVisible(step % 2 === 1);
      vi.advanceTimersByTime(200);
    }
    // The toggles never skip the backoff: delays grow to 22.5 s and stay there.
    const between = gaps();
    between.forEach((gap, i) => expect(gap).toBeGreaterThanOrEqual(0.75 * Math.min(30_000, 1_000 * 2 ** i)));
    expect(busiestMinute()).toBeLessThanOrEqual(8);
    expect(FakeSocket.all.length).toBeLessThanOrEqual(35);
  });

  it('keeps visibility toggles against a healthy venue within the connection budget', () => {
    mount();
    let handled = 0;
    for (let step = 0; step < 1_500; step++) {
      while (handled < FakeSocket.all.length) {
        const ws = FakeSocket.all[handled++] as FakeSocket;
        if (ws.onopen) goLive(ws, spaced(5, 1, NOW - (NOW % MINUTE)));
      }
      setVisible(step % 2 === 1);
      vi.advanceTimersByTime(200);
    }
    expect(busiestMinute()).toBeLessThanOrEqual(8);
    expect(FakeSocket.all.length).toBeGreaterThan(8);
  });

  it('backs off on repeated restarts and holds at the maximum delay after the cap', () => {
    mount();
    let handled = 0;
    for (let ms = 0; ms < 15 * MINUTE; ms += 100) {
      while (handled < FakeSocket.all.length) {
        const ws = FakeSocket.all[handled++] as FakeSocket;
        goLive(ws, spaced(5, 1));
        ws.receive({ event: 'info', code: 20051 });
      }
      vi.advanceTimersByTime(100);
    }
    const between = gaps();
    expect(between.length).toBeGreaterThan(20);
    between.slice(0, 5).forEach((gap, i) => {
      expect(gap).toBeGreaterThanOrEqual(750 * 2 ** i);
      expect(gap).toBeLessThanOrEqual(750 * 2 ** i + 200);
    });
    for (const gap of between.slice(5)) {
      expect(gap).toBeGreaterThanOrEqual(22_500);
      expect(gap).toBeLessThanOrEqual(22_700);
    }
  });

  it('reconnects within about a second after a restart that follows a stable minute', () => {
    const start = performance.now();
    mount();
    // Four quick failures first, so only the stable reset explains a short delay.
    for (let i = 0; i < 4; i++) {
      const failing = latest();
      failing.open();
      failing.receive({ event: 'error', code: 10000, msg: 'x' });
      vi.advanceTimersByTime(20_000);
    }
    expect(FakeSocket.all).toHaveLength(5);
    expect(performance.now() - start).toBe(80_000);
    const ws = latest();
    goLive(ws, spaced(5, 1));
    for (let i = 0; i < 5; i++) {
      vi.advanceTimersByTime(15_000);
      ws.receive([7, 'hb']);
    }
    ws.receive({ event: 'info', code: 20051 });
    vi.advanceTimersByTime(0);
    expect(FakeSocket.all).toHaveLength(5);
    vi.advanceTimersByTime(800);
    expect(FakeSocket.all).toHaveLength(6);
  });

  it('closes a socket that never opens and retries', () => {
    mount();
    expect(FakeSocket.all).toHaveLength(1);
    vi.advanceTimersByTime(5_000);
    expect(chart?.state).toBe('sample');
    vi.advanceTimersByTime(30_000);
    expect(latest()).not.toBe(FakeSocket.all[0]);
  });
});

describe('visitor clock skew', () => {
  const HOUR = 60 * MINUTE;
  const cases: [string, number][] = [
    ['1 hour', HOUR],
    ['1 day', 24 * HOUR],
  ];
  for (const [label, skew] of cases) {
    it(`shows honest live data when the visitor clock is ${label} slow`, () => {
      vi.setSystemTime(NOW - skew);
      mount();
      const ws = latest();
      // The venue's clock is right: the snapshot ends at real now.
      goLive(ws, spaced(240, 1));
      expect(chart?.state).toBe('live');
      expect(spy.filled).toHaveLength(240);
      expect(spy.filled?.at(-1)?.t).toBe(NOW);
      ws.receive([7, wire(flat(NOW, 101))]);
      expect(spy.series).toHaveLength(240);
      expect(spy.series?.at(-1)).toMatchObject({ t: NOW, c: 101 });
      ws.receive([7, wire(flat(NOW + MINUTE, 102))]);
      expect(spy.series).toHaveLength(241);
      expect(spy.series?.at(-1)).toMatchObject({ t: NOW + MINUTE, c: 102 });
      for (let i = 0; i < 40; i++) {
        vi.advanceTimersByTime(15_000);
        ws.receive([7, 'hb']);
      }
      expect(chart?.state).toBe('live');
      expect(FakeSocket.all).toHaveLength(1);
    });
  }
});

describe('drawing', () => {
  let queue = new Map<number, (now: number) => void>();
  let draws = 0;

  function stubContext() {
    const noop = () => undefined;
    draws = 0;
    return {
      font: '',
      textBaseline: '',
      textAlign: '',
      fillStyle: '',
      globalAlpha: 1,
      setTransform: noop,
      clearRect: () => {
        draws += 1;
      },
      fillRect: noop,
      fillText: noop,
      save: noop,
      restore: noop,
      beginPath: noop,
      rect: noop,
      clip: noop,
      measureText: (text: string) => ({ width: text.length * 7 }),
    };
  }

  function mountDrawing(): FakeSocket {
    queue = new Map();
    let id = 0;
    vi.stubGlobal('requestAnimationFrame', (callback: (now: number) => void) => {
      id += 1;
      queue.set(id, callback);
      return id;
    });
    vi.stubGlobal('cancelAnimationFrame', (handle: number) => {
      queue.delete(handle);
    });
    spy.context = stubContext();
    mount();
    resize([{ contentRect: { width: 600, height: 300 } }]);
    return latest();
  }

  /** Runs animation frames for `ms` and returns how many ran. */
  function frames(ms: number): number {
    let count = 0;
    for (let t = 0; t < ms; t += 16) {
      vi.advanceTimersByTime(16);
      const due = [...queue.values()];
      queue.clear();
      for (const callback of due) {
        callback(performance.now());
        count += 1;
      }
    }
    return count;
  }

  /** Frames in the last second of `ms`. Zero means the loop has settled. */
  const framesAtEnd = (ms: number) => {
    frames(ms - 1_000);
    return frames(1_000);
  };

  /** Moves the chart into or out of the observers with this margin only. */
  function intersectMargin(margin: string, isIntersecting: boolean) {
    const matching = observers.filter((observer) => observer.rootMargin === margin);
    expect(matching.length).toBe(1);
    for (const observer of matching) observer.callback([{ isIntersecting }]);
  }

  describe('batching and visibility', () => {
    it('draws once per animation frame however many updates arrive', () => {
      const ws = mountDrawing();
      goLive(ws, spaced(240, 1));
      expect(framesAtEnd(5_000)).toBe(0);
      for (let i = 0; i < 50; i++) ws.receive([7, wire(flat(NOW, 100 + (i % 2) * 0.001))]);
      expect(queue.size).toBe(1);
      const before = draws;
      const due = [...queue.values()];
      queue.clear();
      for (const callback of due) callback(performance.now());
      expect(draws - before).toBe(1);
    });

    it('stops drawing soon after an update once the move is under half a pixel', () => {
      const ws = mountDrawing();
      // A price range that the update stays inside, so only the last candle moves.
      const history = spaced(240, 1).map((c) => ({ ...c, h: 101, l: 99 }));
      goLive(ws, history);
      expect(framesAtEnd(5_000)).toBe(0);
      ws.receive([7, wire({ t: NOW, o: 100, h: 101, l: 99, c: 100.3, v: 1 })]);
      // A move of about 30 px eased with a 140 ms time constant settles to half a
      // pixel in about 0.6 s. Easing to a relative 1e-7 took over 1.4 s.
      expect(frames(2_000)).toBeLessThan(50);
      expect(framesAtEnd(5_000)).toBe(0);
    });

    it('draws nothing while off screen and draws once when it comes back', () => {
      const ws = mountDrawing();
      goLive(ws, spaced(240, 1));
      expect(framesAtEnd(5_000)).toBe(0);
      intersectMargin('25% 0px', false);
      const before = draws;
      for (let i = 0; i < 20; i++) {
        ws.receive([7, wire(flat(NOW, 100 + i))]);
        frames(100);
      }
      resize([{ contentRect: { width: 500, height: 280 } }]);
      chart?.setTheme({ ...DEFAULT_THEME, up: '#ffffff' });
      frames(1_000);
      expect(queue.size).toBe(0);
      expect(draws).toBe(before);
      // Still near: the socket stays open meanwhile.
      expect(ws.readyState).toBe(FakeSocket.OPEN);
      intersectMargin('25% 0px', true);
      expect(queue.size).toBe(1);
      frames(16);
      expect(draws).toBe(before + 1);
    });

    it('draws nothing while the tab is hidden', () => {
      const ws = mountDrawing();
      goLive(ws, spaced(240, 1));
      expect(framesAtEnd(5_000)).toBe(0);
      setVisible(false);
      const before = draws;
      chart?.setTheme({ ...DEFAULT_THEME, up: '#ffffff' });
      frames(1_000);
      expect(draws).toBe(before);
      setVisible(true);
      frames(16);
      expect(draws).toBe(before + 1);
    });

    it('ignores a resize to the same size and applies a new one at the next draw', () => {
      mountDrawing();
      frames(100);
      const before = draws;
      resize([{ contentRect: { width: 600, height: 300 } }]);
      expect(queue.size).toBe(0);
      resize([{ contentRect: { width: 640, height: 300 } }]);
      resize([{ contentRect: { width: 660, height: 300 } }]);
      expect(queue.size).toBe(1);
      frames(16);
      expect(draws).toBe(before + 1);
    });

    it('connects a screen ahead, before the chart is on screen', () => {
      spy.context = stubContext();
      chart = createCandleChart(fakeElement() as unknown as HTMLElement);
      intersectMargin('100% 0px', true);
      expect(FakeSocket.all.length).toBe(1);
      goLive(latest(), spaced(240, 1));
      expect(chart.state).toBe('live');
      expect(draws).toBe(0);
      intersectMargin('100% 0px', false);
      expect(latest().readyState).toBeGreaterThanOrEqual(FakeSocket.CLOSING);
    });
  });

  it('settles after an update at 1.7e308 and honest updates after it', () => {
    const ws = mountDrawing();
    goLive(ws, spaced(240, 1));
    expect(framesAtEnd(10_000)).toBe(0);
    ws.receive([7, [NOW, 1.7e308, 1.7e308, 1.7e308, 1.7e308, 1]]);
    frames(1_000);
    ws.receive([7, wire(flat(NOW, 101))]);
    ws.receive([7, wire(flat(NOW + MINUTE, 102))]);
    expect(framesAtEnd(10_000)).toBe(0);
    expect(spy.series?.every((c) => c.h <= 1e15)).toBe(true);
  });

  it('settles even when a huge candle reaches the drawing code', () => {
    const ws = mountDrawing();
    goLive(ws, spaced(240, 1));
    expect(framesAtEnd(10_000)).toBe(0);
    const huge = 1.7e308;
    spy.forced.set('huge', { kind: 'update', chanId: 7, candle: { t: NOW, o: huge, h: huge, l: huge, c: huge, v: 1 } });
    ws.receive('huge');
    expect(framesAtEnd(10_000)).toBe(0);
    ws.receive([7, wire(flat(NOW, 101))]);
    expect(framesAtEnd(10_000)).toBe(0);
    expect(chart?.state).toBe('live');
  });

  it('settles when the chart comes back to a new snapshot after a huge candle', () => {
    const ws = mountDrawing();
    goLive(ws, spaced(240, 1));
    const huge = 1.7e308;
    spy.forced.set('huge', { kind: 'update', chanId: 7, candle: { t: NOW, o: huge, h: huge, l: huge, c: huge, v: 1 } });
    ws.receive('huge');
    frames(1_000);
    setVisible(false);
    vi.advanceTimersByTime(5 * MINUTE);
    setVisible(true);
    vi.advanceTimersByTime(1_000);
    const next = latest();
    expect(next).not.toBe(ws);
    goLive(next, spaced(240, 1, NOW + 5 * MINUTE));
    expect(chart?.state).toBe('live');
    expect(framesAtEnd(10_000)).toBe(0);
  });
});

describe('reconnect loop gaps', () => {
  it('closes sockets whose handshake never finishes, even after the chart leaves the screen', () => {
    mount();
    // Thirty minutes of toggles every 200 ms against a venue that never opens.
    for (let step = 0; step < 9_000; step++) {
      setVisible(step % 2 === 1);
      vi.advanceTimersByTime(200);
    }
    const now = Date.now();
    expect(FakeSocket.all.length).toBeGreaterThan(1);
    for (const ws of FakeSocket.all) expect((ws.leftConnectingAt ?? now) - ws.createdAt).toBeLessThanOrEqual(30_000);
    expect(busiestMinute()).toBeLessThanOrEqual(8);
  });

  it('counts a server close toward the backoff when the chart is hidden before the close event', () => {
    mount();
    let handled = 0;
    for (let step = 0; step < 3_000; step++) {
      while (handled < FakeSocket.all.length) {
        const ws = FakeSocket.all[handled++] as FakeSocket;
        goLive(ws, spaced(5, 1));
        ws.serverClose(50);
      }
      setVisible(step % 2 === 1);
      vi.advanceTimersByTime(200);
    }
    const between = gaps();
    between.forEach((gap, i) => expect(gap).toBeGreaterThanOrEqual(0.75 * Math.min(30_000, 1_000 * 2 ** i)));
    expect(busiestMinute()).toBeLessThanOrEqual(8);
    expect(FakeSocket.all.length).toBeLessThanOrEqual(35);
  });
});

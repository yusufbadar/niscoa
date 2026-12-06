/**
 * Live candlestick chart for the landing page. Canvas 2D, no dependencies.
 *
 * Data: while the chart is within a screen of the viewport and the tab is
 * visible, the visitor's own browser opens a WebSocket to Bitfinex and
 * subscribes to one minute candles. Connecting a screen early means the
 * candles are usually there when the chart scrolls in. The socket closes when
 * the chart moves further away or the tab is hidden, and reconnects with
 * backoff. If no snapshot arrives in time, or the socket fails, a fixed
 * sample series plays instead and the caption says so.
 *
 * Reconnects: each failed socket doubles the delay, from 1 s up to 30 s, with
 * jitter. Only a socket that stayed up for a minute after its snapshot resets
 * it. Coming back on screen never skips a pending delay, and at most 8 sockets
 * open in any minute whatever the venue or the visitor does.
 *
 * Drawing: the empty grid shows at once. When the chart is in view, the
 * labels fade in and the candles unveil from left to right, once per page
 * load (a reconnect shows its candles at once). After that the last candle moves with each update, the chart slides one
 * step when a candle closes, and a thin line follows the last price. Under
 * reduced motion everything appears at once. A draw happens only when the
 * data, the size, the colours or the pointer change, or while one of those
 * moves is still settling, and at most once per animation frame. Nothing is
 * drawn while the chart is off screen or the tab is hidden, and nothing runs
 * on scroll.
 */
import {
  applyUpdate,
  type Candle,
  candleKey,
  fillGaps,
  INFO_MAINTENANCE_END,
  INFO_RESTART,
  MAX_CANDLES,
  pairLabel,
  parseMessage,
  TIMEFRAMES,
  timeframeWords,
} from './feed';
import { createSampleWalk, SAMPLE_STEPS, sampleHistory, type SampleCandle, type SampleWalk } from './sample';
import {
  candleRange,
  formatPrice,
  formatTime,
  layoutColumns,
  padRange,
  type PriceRange,
  priceDecimals,
  priceToY,
  snapRange,
  stepDecimals,
  stepTicks,
  timeTickIndexes,
} from './scale';
import { type CandleTheme, cssColour, DEFAULT_THEME, mixColour, parseColour, type Rgba } from './themes';

export type { CandleTheme } from './themes';

export interface CandleChartOptions {
  /** Bitfinex trading symbol. Default "tBTCUSD". */
  symbol?: string;
  /** Candle timeframe. Default "1m". */
  timeframe?: string;
  theme?: CandleTheme;
  /** Overrides prefers-reduced-motion when set. */
  reducedMotion?: boolean;
}

export interface CandleChartHandle {
  destroy(): void;
  setTheme(theme: CandleTheme): void;
  readonly state: 'connecting' | 'live' | 'sample';
}

type ChartState = CandleChartHandle['state'];

const ENDPOINT = 'wss://api-pub.bitfinex.com/ws/2';
const SNAPSHOT_TIMEOUT_MS = 5_000;
const LIVENESS_MS = 30_000;
const STABLE_MS = 60_000;
const BACKOFF_MIN_MS = 1_000;
const BACKOFF_MAX_MS = 30_000;
const MAX_BACKOFF_STEPS = 10; // the delay stops growing here and stays at BACKOFF_MAX_MS
const MIN_CONNECT_GAP_MS = 500;
const CONNECT_WINDOW_MS = 60_000;
const MAX_CONNECTS_PER_WINDOW = 8; // Bitfinex allows 20 a minute per IP
const SAMPLE_HISTORY = 240;
const SAMPLE_TICK_MS = 900;
const MAX_CATCH_UP = 30; // candles a returning chart slides through before it fades in again

const REVEAL_MS = 650; // the first candles unveil from left to right over the empty grid
const REVEAL_IN_VIEW = 0.85; // the unveil waits until the plot's top is above this share of the viewport

// The unveil plays once per page load, whatever the number of charts or reconnects.
let unveiled = false;
const FONT_WAIT_MS = 600; // the first candles wait this long at most for the axis font
const SETTLE_PX = 0.5; // an easing value this close to its target, in device pixels, snaps to it
// Connect a screen ahead. Draw from a quarter screen ahead, so the first frame is on the canvas when it scrolls in.
const NEAR_MARGIN = '100% 0px';
const DRAW_MARGIN = '25% 0px';
const SLIDE_MS = 520;
const THEME_MS = 450;
const FOLLOW_TAU_MS = 140; // last candle easing
const RANGE_TAU_MS = 260; // price scale easing

const GROUND = '#050508';
const MONO = '"JetBrains Mono Variable", "JetBrains Mono Fallback", ui-monospace, Menlo, monospace';

const easeOutCubic = (t: number) => 1 - (1 - t) ** 3;
const easeInOutCubic = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);
const clamp01 = (t: number) => Math.min(1, Math.max(0, t));
const isFiniteRange = (range: PriceRange) => Number.isFinite(range.min) && Number.isFinite(range.max);

interface Colours {
  up: Rgba;
  down: Rgba;
  wick: Rgba;
  grid: Rgba;
  text: Rgba;
}

const THEME_KEYS = ['up', 'down', 'wick', 'grid', 'text'] as const;

function toColours(theme: CandleTheme, fallback: Colours | undefined): Colours {
  const out = {} as Record<(typeof THEME_KEYS)[number], Rgba>;
  for (const key of THEME_KEYS) {
    out[key] = parseColour(theme[key]) ?? fallback?.[key] ?? (parseColour(DEFAULT_THEME[key]) as Rgba);
  }
  return out;
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  return node;
}

export function createCandleChart(root: HTMLElement, options: CandleChartOptions = {}): CandleChartHandle {
  const symbol = options.symbol ?? 'tBTCUSD';
  const timeframe = options.timeframe ?? '1m';
  const interval = TIMEFRAMES[timeframe];
  if (interval === undefined) throw new RangeError(`candles: unknown timeframe ${timeframe}`);
  const intervalMs: number = interval;
  if (!/^t?[A-Z0-9]+(?::[A-Z0-9]+)?$/.test(symbol)) throw new RangeError(`candles: bad symbol ${symbol}`);
  const key = candleKey(symbol, timeframe);
  // The section's sentence already says the prices are live from Bitfinex.
  const liveCaption = `${pairLabel(symbol)}, ${timeframeWords(timeframe)} candles`;

  // --- DOM ------------------------------------------------------------------
  const previousChildren = [...root.childNodes];
  const hadClass = root.classList.contains('candle-chart');
  root.classList.add('candle-chart');

  const plot = el('div', 'candle-chart__plot');
  const canvas = el('canvas', 'candle-chart__canvas');
  canvas.setAttribute('aria-hidden', 'true');
  plot.append(canvas);
  const line = el('p', 'candle-chart__line');
  const caption = el('span', 'candle-chart__caption');
  const readout = el('span', 'candle-chart__readout');
  readout.setAttribute('aria-hidden', 'true');
  line.append(caption, readout);
  root.replaceChildren(plot, line);

  const context = canvas.getContext('2d', { alpha: true });

  // --- State ----------------------------------------------------------------
  let destroyed = false;
  let state: ChartState = 'connecting';
  let series: Candle[] = [];
  let source: 'live' | 'sample' | undefined;

  const media = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : undefined;
  let reducedMotion = options.reducedMotion ?? media?.matches ?? false;

  let colours = toColours(options.theme ?? DEFAULT_THEME, undefined);
  let themeFrom = colours;
  let themeTo = colours;
  let themeStart = -Infinity;

  // Animation
  let revealPending = false; // fresh candles wait for their first draw to start the fade
  let revealStart = -Infinity;
  let slideFrom = 0; // columns
  let slideStart = -Infinity;
  let shown: Candle | undefined; // displayed values of the last candle
  let shownRange: PriceRange | undefined;
  let lastFrame = 0;
  let frame = 0;

  // Size, in device pixels. A new size waits for the next draw, so the
  // canvas is never cleared without being drawn again in the same frame.
  let width = 0;
  let height = 0;
  let dpr = 1;
  let cssWidth = 0;
  let pendingSize: { width: number; height: number; dpr: number; cssWidth: number } | undefined;

  // Hover
  let hoverX: number | undefined; // CSS pixels within the canvas
  let hoverHideTimer = 0;
  let reading = false;

  // Visibility: near keeps the socket, onScreen allows drawing.
  let near = false;
  let onScreen = false;
  let wanted = false;
  let drawable = false;
  let dirty = false; // something changed while drawing was not allowed

  // The axis font. The first candles wait for it, so the price gutter does not change width under them.
  let fontReady = false;

  // Socket
  let socket: WebSocket | undefined;
  let chanId: number | undefined;
  let gotSnapshot = false;
  let snapshotAt = 0;
  let attempts = 0;
  let notBefore = 0; // performance.now() before which no socket opens
  let penalised = false; // the current socket's failure already moved the backoff
  let connectTimes: number[] = [];
  let snapshotTimer = 0;
  let livenessTimer = 0;
  let retryTimer = 0;

  // Sample player
  let walk: SampleWalk | undefined;
  let forming: SampleCandle | undefined;
  let formingStep = 0;
  let sampleTimer = 0;

  // --- Captions --------------------------------------------------------------
  function setState(next: ChartState) {
    state = next;
    root.dataset.state = next;
    caption.textContent = next === 'live' ? liveCaption : next === 'sample' ? 'Sample data' : 'Connecting to Bitfinex';
  }
  setState('connecting');

  // --- Data in --------------------------------------------------------------
  /**
   * Replaces the series. A fresh source (the first snapshot, or the sample)
   * draws in from the left. A later snapshot of the same source, after the
   * chart was off screen, slides by the candles that closed meanwhile.
   */
  function setSeries(candles: Candle[], fresh: boolean) {
    const oldLast = series[series.length - 1];
    // Builds at most MAX_CANDLES, the newest, however far apart the candles are.
    series = fillGaps(candles, intervalMs, undefined, MAX_CANDLES);
    const last = series[series.length - 1];
    const now = performance.now();
    const steps = oldLast && last ? Math.round((last.t - oldLast.t) / intervalMs) : -1;
    if (!fresh && shown && steps >= 0 && steps <= MAX_CATCH_UP) {
      // A broken scale is not carried into the new series.
      if (shownRange && !isFiniteRange(shownRange)) shownRange = undefined;
      if (steps > 0 && !reducedMotion) {
        slideFrom = currentSlide(now) + steps;
        slideStart = now;
        shown = last && { t: last.t, o: last.o, h: last.o, l: last.o, c: last.o, v: 0 };
      }
      requestFrame();
      return;
    }
    shown = last ? { ...last } : undefined;
    shownRange = undefined;
    slideStart = -Infinity;
    // The unveil starts at the first draw in view, so it plays on screen even when the data came first.
    revealPending = !unveiled;
    revealStart = -Infinity;
    requestFrame();
  }

  function applyCandle(candle: Candle) {
    // Fills any gap first and keeps the series within MAX_CANDLES.
    const { appended, result } = applyUpdate(series, candle, intervalMs, MAX_CANDLES);
    if (appended > 0) {
      // The new candle grows from its open, the rest slide left.
      const newest = series[series.length - 1] as Candle;
      shown = reducedMotion ? { ...newest } : { t: newest.t, o: newest.o, h: newest.o, l: newest.o, c: newest.o, v: 0 };
      if (!reducedMotion) {
        slideFrom = currentSlide(performance.now()) + Math.min(appended, MAX_CANDLES);
        slideStart = performance.now();
      }
    } else if (result === 'replaced-last' && reducedMotion) {
      shown = { ...candle };
    }
    requestFrame();
  }

  // --- Socket ---------------------------------------------------------------
  function clearSocketTimers() {
    clearTimeout(snapshotTimer);
    clearTimeout(livenessTimer);
    snapshotTimer = 0;
    livenessTimer = 0;
  }

  /** Milliseconds until the backoff and the connection budget allow a socket. */
  function connectWait(now: number): number {
    connectTimes = connectTimes.filter((t) => now - t < CONNECT_WINDOW_MS);
    let wait = notBefore - now;
    const lastAt = connectTimes[connectTimes.length - 1];
    if (lastAt !== undefined) wait = Math.max(wait, lastAt + MIN_CONNECT_GAP_MS - now);
    const oldest = connectTimes[0];
    if (connectTimes.length >= MAX_CONNECTS_PER_WINDOW && oldest !== undefined) {
      wait = Math.max(wait, oldest + CONNECT_WINDOW_MS - now);
    }
    return wait;
  }

  function connect() {
    if (socket || destroyed || !wanted) return;
    clearTimeout(retryTimer);
    retryTimer = 0;
    const now = performance.now();
    const wait = connectWait(now);
    if (wait > 0) {
      // Too soon: try again when allowed. Old live candles say they are stale.
      if (state === 'live') setState('connecting');
      retryTimer = window.setTimeout(() => {
        retryTimer = 0;
        connect();
      }, wait);
      return;
    }
    connectTimes.push(now);
    // Coming back on screen with live candles: the caption stays as it is
    // until the new snapshot arrives or the attempt fails.
    gotSnapshot = false;
    chanId = undefined;
    let ws: WebSocket;
    try {
      ws = new WebSocket(ENDPOINT);
    } catch {
      fallBackToSample();
      penalise();
      armRetry();
      return;
    }
    socket = ws;
    penalised = false;
    // A socket that never opens is closed by the same timer that closes a silent one.
    touchLiveness(ws);
    // This one also runs after disconnect(), so no socket stays connecting past LIVENESS_MS.
    const handshakeTimer = window.setTimeout(() => {
      if (ws.readyState === WebSocket.CONNECTING) ws.close();
    }, LIVENESS_MS);
    snapshotTimer = window.setTimeout(() => {
      // Too slow: play the sample now, and keep the socket in case the snapshot still comes.
      if (!gotSnapshot) fallBackToSample();
    }, SNAPSHOT_TIMEOUT_MS);
    ws.onopen = () => {
      clearTimeout(handshakeTimer);
      ws.send(JSON.stringify({ event: 'subscribe', channel: 'candles', key }));
      touchLiveness(ws);
    };
    ws.onmessage = (event: MessageEvent) => {
      // Frames still queued after close() are dropped.
      if (ws !== socket || ws.readyState !== WebSocket.OPEN || typeof event.data !== 'string') return;
      touchLiveness(ws);
      try {
        handleMessage(ws, event.data);
      } catch {
        // One bad frame must not break the chart: drop the socket as for an error event.
        dropSocket(ws);
      }
    };
    ws.onclose = () => {
      if (ws !== socket) return;
      socket = undefined;
      clearSocketTimers();
      if (!gotSnapshot || state !== 'live') fallBackToSample();
      else setState('connecting');
      if (!penalised) penalise();
      armRetry();
    };
  }

  /**
   * Closes the current socket after a venue signal, an error or a fault. The
   * backoff moves now, not on close, so hiding the chart before the close
   * event arrives cannot skip it.
   */
  function dropSocket(ws: WebSocket) {
    if (ws === socket && !penalised) {
      penalise();
      penalised = true;
    }
    ws.close();
  }

  /** Only a socket that stayed up a minute after its snapshot resets the backoff. */
  function resetBackoffIfStable() {
    if (gotSnapshot && performance.now() - snapshotAt > STABLE_MS) attempts = 0;
  }

  function touchLiveness(ws: WebSocket) {
    clearTimeout(livenessTimer);
    // Heartbeats come every 15 s. Silence for 30 s means the line is dead.
    livenessTimer = window.setTimeout(() => dropSocket(ws), LIVENESS_MS);
  }

  function handleMessage(ws: WebSocket, text: string) {
    const message = parseMessage(text, { intervalMs });
    switch (message.kind) {
      case 'subscribed':
        // One subscription per socket: a second reply cannot move the binding.
        if (message.key === key && chanId === undefined) chanId = message.chanId;
        break;
      case 'snapshot':
        // One snapshot per subscription. A repeat is refused.
        if (message.chanId !== chanId || gotSnapshot) break;
        if (message.candles.length === 0) {
          dropSocket(ws);
          break;
        }
        gotSnapshot = true;
        snapshotAt = performance.now();
        clearTimeout(snapshotTimer);
        stopSample();
        setState('live');
        setSeries(message.candles, source !== 'live');
        source = 'live';
        break;
      case 'update':
        if (message.chanId === chanId && gotSnapshot && state === 'live') applyCandle(message.candle);
        break;
      case 'info':
        if (message.code === INFO_RESTART || message.code === INFO_MAINTENANCE_END) dropSocket(ws);
        else if (message.platformUp === false) fallBackToSample();
        break;
      case 'error':
        // Subscription refused or invalid: drop this socket and try later.
        dropSocket(ws);
        break;
      default:
        break;
    }
  }

  /** Counts one failed socket: the next one waits 1 s, 2 s, 4 s and so on up to 30 s, with jitter. */
  function penalise() {
    resetBackoffIfStable();
    const base = Math.min(BACKOFF_MAX_MS, BACKOFF_MIN_MS * 2 ** attempts);
    attempts = Math.min(attempts + 1, MAX_BACKOFF_STEPS);
    // Kept when the chart leaves the screen, so coming back cannot skip it.
    notBefore = performance.now() + base * (0.75 + Math.random() * 0.5);
  }

  function armRetry() {
    if (destroyed || !wanted || retryTimer) return;
    retryTimer = window.setTimeout(
      () => {
        retryTimer = 0;
        connect();
      },
      Math.max(0, notBefore - performance.now()),
    );
  }

  function disconnect() {
    clearTimeout(retryTimer);
    retryTimer = 0;
    clearSocketTimers();
    if (socket) resetBackoffIfStable();
    const ws = socket;
    socket = undefined;
    chanId = undefined;
    if (!ws) return;
    // The server already started a close: count it now, as its close event will not reach us.
    if (ws.readyState >= WebSocket.CLOSING && !penalised) {
      penalise();
      penalised = true;
    }
    ws.onmessage = null;
    ws.onclose = null;
    ws.onerror = null;
    if (ws.readyState === WebSocket.CONNECTING) {
      // Close it once it opens. The handshake timer from connect() closes it if it never does.
      ws.onopen = () => ws.close(1000);
    } else {
      ws.onopen = null;
      ws.close(1000);
    }
  }

  // --- Sample player ---------------------------------------------------------
  function fallBackToSample() {
    if (destroyed || state === 'sample') return;
    setState('sample');
    source = 'sample';
    walk = createSampleWalk();
    const now = Date.now();
    const lastT = now - (now % intervalMs);
    const history = sampleHistory(SAMPLE_HISTORY - 1, lastT - intervalMs, intervalMs, walk);
    forming = walk.next(lastT);
    formingStep = 0;
    history.push(formingCandle());
    setSeries(history, true);
    startSample();
  }

  function formingCandle(): Candle {
    const sample = forming as SampleCandle;
    const { candle, path } = sample;
    if (formingStep >= SAMPLE_STEPS - 1) return { ...candle };
    const seen = path.slice(0, formingStep + 1);
    const c = seen[seen.length - 1] as number;
    return { t: candle.t, o: candle.o, c, h: Math.max(candle.o, ...seen), l: Math.min(candle.o, ...seen), v: 0 };
  }

  function sampleTick() {
    sampleTimer = 0;
    if (destroyed || state !== 'sample' || !walk || !forming || !wanted) return;
    formingStep += 1;
    if (formingStep >= SAMPLE_STEPS) {
      forming = walk.next(forming.candle.t + intervalMs);
      formingStep = 0;
    }
    applyCandle(formingCandle());
    sampleTimer = window.setTimeout(sampleTick, SAMPLE_TICK_MS);
  }

  function startSample() {
    if (sampleTimer || state !== 'sample' || !wanted || destroyed) return;
    sampleTimer = window.setTimeout(sampleTick, SAMPLE_TICK_MS);
  }

  function stopSample() {
    clearTimeout(sampleTimer);
    sampleTimer = 0;
  }

  // --- Visibility ------------------------------------------------------------
  function updateWanted() {
    const visible = document.visibilityState === 'visible';
    const nextWanted = !destroyed && near && visible;
    if (nextWanted !== wanted) {
      wanted = nextWanted;
      root.dataset.active = String(nextWanted);
      if (nextWanted) {
        // No backoff reset here: connect() waits out any pending delay.
        connect();
        startSample();
      } else {
        disconnect();
        stopSample();
      }
    }
    const nextDrawable = !destroyed && onScreen && visible;
    if (nextDrawable === drawable) return;
    drawable = nextDrawable;
    if (drawable) {
      if (dirty || pendingSize) requestFrame();
    } else if (frame) {
      cancelAnimationFrame(frame);
      frame = 0;
      dirty = true;
    }
  }

  const nearObserver = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) near = entry.isIntersecting;
      updateWanted();
    },
    { rootMargin: NEAR_MARGIN },
  );
  nearObserver.observe(root);
  const screenObserver = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) onScreen = entry.isIntersecting;
      updateWanted();
    },
    { rootMargin: DRAW_MARGIN },
  );
  screenObserver.observe(root);

  const onVisibility = () => updateWanted();
  document.addEventListener('visibilitychange', onVisibility);

  const onMotion = () => {
    if (options.reducedMotion !== undefined) return;
    reducedMotion = media?.matches ?? false;
    requestFrame();
  };
  media?.addEventListener('change', onMotion);

  // --- Size -----------------------------------------------------------------
  const resizer = new ResizeObserver((entries) => {
    const entry = entries[entries.length - 1];
    if (!entry) return;
    const ratio = Math.min(3, window.devicePixelRatio || 1);
    const box = entry.devicePixelContentBoxSize?.[0];
    const css = entry.contentBoxSize?.[0];
    const nextCssWidth = css ? css.inlineSize : entry.contentRect.width;
    const cssHeight = css ? css.blockSize : entry.contentRect.height;
    const nextWidth = box ? box.inlineSize : Math.round(nextCssWidth * ratio);
    const nextHeight = box ? box.blockSize : Math.round(cssHeight * ratio);
    const next = { width: nextWidth, height: nextHeight, dpr: nextCssWidth > 0 ? nextWidth / nextCssWidth : ratio, cssWidth: nextCssWidth };
    const current = pendingSize ?? { width, height, dpr, cssWidth };
    if (next.width === current.width && next.height === current.height && next.cssWidth === current.cssWidth) return;
    // Applied by the next draw: setting the canvas size clears it.
    pendingSize = next;
    requestFrame();
  });
  try {
    resizer.observe(plot, { box: 'device-pixel-content-box' });
  } catch {
    resizer.observe(plot);
  }

  // The canvas only uses JetBrains Mono once the face is loaded. Ask for it
  // now, a screen ahead. The first candles wait for it, or for FONT_WAIT_MS.
  const onFont = () => {
    if (fontReady || destroyed) return;
    fontReady = true;
    clearTimeout(fontTimer);
    warmText();
    requestFrame();
  };
  // The first text a canvas measures with a face costs several milliseconds.
  // Pay it in idle time now, not in the first frame on screen.
  function warmText() {
    if (!context) return;
    const run = () => {
      if (destroyed) return;
      context.font = `400 11px ${MONO}`;
      context.measureText('0123456789,.:');
    };
    if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(run, { timeout: 1_000 });
    else window.setTimeout(run, 0);
  }
  const fontTimer = window.setTimeout(onFont, FONT_WAIT_MS);
  if (document.fonts) document.fonts.load(`11px ${MONO}`).then(onFont, onFont);
  else onFont();

  // --- Hover ----------------------------------------------------------------
  const onPointer = (event: PointerEvent) => {
    const rect = canvas.getBoundingClientRect();
    hoverX = event.clientX - rect.left;
    clearTimeout(hoverHideTimer);
    if (event.pointerType !== 'mouse' && event.type === 'pointerup') {
      hoverHideTimer = window.setTimeout(clearHover, 2_500);
    }
    requestFrame();
  };
  const clearHover = () => {
    hoverX = undefined;
    clearTimeout(hoverHideTimer);
    requestFrame();
  };
  const onLeave = (event: PointerEvent) => {
    if (event.pointerType === 'mouse') clearHover();
  };
  canvas.addEventListener('pointermove', onPointer);
  canvas.addEventListener('pointerdown', onPointer);
  canvas.addEventListener('pointerup', onPointer);
  canvas.addEventListener('pointerleave', onLeave);
  canvas.addEventListener('pointercancel', clearHover);

  // --- Animation helpers -----------------------------------------------------
  function currentSlide(now: number): number {
    if (reducedMotion) return 0;
    const t = clamp01((now - slideStart) / SLIDE_MS);
    return slideFrom * (1 - easeOutCubic(t));
  }

  /**
   * Asks for one draw in the next animation frame. Any number of calls before
   * it runs share it. While the chart cannot be seen it only notes the change.
   */
  function requestFrame() {
    if (frame || destroyed) return;
    if (!drawable) {
      dirty = true;
      return;
    }
    frame = requestAnimationFrame((now) => {
      frame = 0;
      dirty = false;
      if (draw(now)) requestFrame();
    });
  }

  /**
   * Moves `value` towards `target` with time constant `tau`. A jump of more
   * than a million times `scale` snaps: easing it would take minutes. Within
   * `settle` of the target it snaps too, so the loop stops once the move can
   * no longer be seen.
   */
  function follow(value: number, target: number, dt: number, tau: number, scale = Math.abs(target), settle = 0): number {
    if (reducedMotion || tau <= 0) return target;
    if (!Number.isFinite(value) || Math.abs(target - value) > scale * 1e6) return target;
    const k = 1 - Math.exp(-dt / tau);
    const next = value + (target - value) * k;
    const left = Math.abs(target - next);
    return left <= settle || left < Math.abs(target) * 1e-7 ? target : next;
  }

  // --- Drawing ---------------------------------------------------------------
  function setReading(next: boolean) {
    if (next === reading) return;
    reading = next;
    line.classList.toggle('is-reading', next);
  }

  /** Grid lines spread evenly over the plot, for the frame before the first candles. */
  function drawEmptyGrid(ctx: CanvasRenderingContext2D, right: number, top: number, bottom: number, alpha: number) {
    if (alpha <= 0) return;
    const lines = Math.max(3, Math.min(5, Math.floor((bottom - top) / dpr / 64)));
    const thickness = Math.max(1, Math.floor(dpr));
    ctx.globalAlpha = alpha;
    ctx.fillStyle = cssColour(colours.grid);
    for (let i = 0; i <= lines; i++) ctx.fillRect(0, Math.round(top + ((bottom - top) * i) / lines), right, thickness);
    ctx.globalAlpha = 1;
  }

  /** Draws one frame. Returns true while something is still moving. */
  function draw(now: number): boolean {
    if (!context) return false;
    if (pendingSize) {
      ({ width, height, dpr, cssWidth } = pendingSize);
      pendingSize = undefined;
      canvas.width = Math.max(1, width);
      canvas.height = Math.max(1, height);
    }
    if (width === 0 || height === 0) return false;
    const dt = lastFrame ? Math.min(64, now - lastFrame) : 16;
    lastFrame = now;
    let moving = false;

    // Theme
    if (now - themeStart < THEME_MS && !reducedMotion) {
      const t = easeInOutCubic(clamp01((now - themeStart) / THEME_MS));
      const mixed = {} as Record<(typeof THEME_KEYS)[number], Rgba>;
      for (const name of THEME_KEYS) mixed[name] = mixColour(themeFrom[name], themeTo[name], t);
      colours = mixed;
      moving = true;
    } else {
      colours = themeTo;
    }

    const ctx = context;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, width, height);

    // Geometry, device pixels.
    const px = (css: number) => Math.round(css * dpr);
    const fontSize = px(cssWidth < 480 ? 10 : 11);
    ctx.font = `400 ${fontSize}px ${MONO}`;
    ctx.textBaseline = 'middle';
    const timeBand = px(22);
    const top = px(10);
    const plotLeft = 0;
    const plotBottom = height - timeBand;
    const plotHeight = Math.max(1, plotBottom - top);

    const last = series[series.length - 1];
    // Before the first candles, and while the axis font loads: the empty grid alone.
    if (!last || !shown || (revealPending && !fontReady)) {
      // The price gutter's width without measuring text: six mono digits are about 3.6 em.
      const right = width - (Math.ceil(3.6 * fontSize) + px(16));
      drawEmptyGrid(ctx, right, top, plotBottom, 1);
      setReading(false);
      return moving;
    }
    if (revealPending) {
      // Drawing starts a little ahead of the screen: hold the empty grid until the plot is in view.
      const box = canvas.getBoundingClientRect();
      if (!reducedMotion && (box.top > window.innerHeight * REVEAL_IN_VIEW || box.bottom < 0)) {
        const right = width - (Math.ceil(3.6 * fontSize) + px(16));
        drawEmptyGrid(ctx, right, top, plotBottom, 1);
        setReading(false);
        return true;
      }
      revealPending = false;
      unveiled = true;
      revealStart = reducedMotion ? -Infinity : now;
    }
    const revealT = clamp01((now - revealStart) / REVEAL_MS);
    const revealing = revealT < 1 && !reducedMotion;
    if (revealing) moving = true;
    const alpha = revealing ? easeOutCubic(revealT) : 1;

    // Last candle follows the data, until it is within SETTLE_PX of it.
    const pricePerPx =
      shownRange && isFiniteRange(shownRange) ? (shownRange.max - shownRange.min) / plotHeight : Number.NaN;
    const settle = Number.isFinite(pricePerPx) && pricePerPx > 0 ? SETTLE_PX * pricePerPx : 0;
    if (shown.t !== last.t) shown = { ...last };
    const before = shown;
    shown = {
      t: last.t,
      o: last.o,
      v: last.v,
      c: follow(before.c, last.c, dt, FOLLOW_TAU_MS, Math.abs(last.c), settle),
      h: follow(before.h, last.h, dt, FOLLOW_TAU_MS, Math.abs(last.h), settle),
      l: follow(before.l, last.l, dt, FOLLOW_TAU_MS, Math.abs(last.l), settle),
    };
    shown.h = Math.max(shown.h, shown.o, shown.c);
    shown.l = Math.min(shown.l, shown.o, shown.c);
    if (shown.c !== last.c || shown.h !== last.h || shown.l !== last.l) moving = true;

    const decimals = priceDecimals(last.c);
    const sampleLabel = formatPrice(Math.max(last.h, shownRange?.max ?? 0) * 1.02, decimals);
    const gutter = Math.ceil(ctx.measureText(sampleLabel).width) + px(16);
    const plotRight = width - gutter;

    // The empty grid fades out under the first candles.
    if (revealing) drawEmptyGrid(ctx, plotRight, top, plotBottom, 1 - alpha);

    const columns = layoutColumns(plotRight / dpr, dpr);
    const { spacing, body, wick } = columns;
    const rightPadColumns = 3;
    const visible = Math.max(1, columns.count - rightPadColumns + 1);

    const slide = currentSlide(now);
    if (slide !== 0) moving = true;

    // Visible slice: one extra on the left so the slide never shows a hole.
    const n = series.length;
    const from = Math.max(0, n - visible - 1);
    const slotRight = plotRight - rightPadColumns * spacing;
    const baseX = Math.round(slotRight + slide * spacing);
    const centre = (i: number) => baseX - (n - 1 - i) * spacing;

    const display = (i: number): Candle => (i === n - 1 ? (shown as Candle) : (series[i] as Candle));

    // Price range of what is on screen, widened to whole grid steps so the
    // top and bottom lines are labelled and no candle goes past them, then eased.
    let target = candleRange(series, Math.max(from, n - visible), n - 1);
    const lastRange = { min: shown.l, max: shown.h };
    target = target ? { min: Math.min(target.min, lastRange.min), max: Math.max(target.max, lastRange.max) } : lastRange;
    const maxTicks = Math.max(3, Math.floor(plotHeight / dpr / 48));
    const snapped = snapRange(padRange(target, 0.04), maxTicks);
    const step = snapped.step;
    const padded = { min: snapped.min, max: snapped.max };
    // A range that is not finite is taken as is and never eased, so it cannot keep the loop running.
    if (!shownRange || revealing || !isFiniteRange(shownRange) || !isFiniteRange(padded)) {
      shownRange = padded;
    } else {
      // The span is the scale here: a range edge can be zero.
      const span = padded.max - padded.min;
      const rangeSettle = (SETTLE_PX * span) / plotHeight;
      shownRange = {
        min: follow(shownRange.min, padded.min, dt, RANGE_TAU_MS, span, rangeSettle),
        max: follow(shownRange.max, padded.max, dt, RANGE_TAU_MS, span, rangeSettle),
      };
      if (shownRange.min !== padded.min || shownRange.max !== padded.max) moving = true;
    }
    const range = shownRange;
    const y = (price: number) => priceToY(price, range, top, plotHeight);

    // Everything from here fades in together with the first candles.
    ctx.globalAlpha = alpha;

    // Grid and price labels. The lines at the top and the bottom of the plot
    // are labelled too: the top margin and the time band leave room.
    const ticks = stepTicks(range, step);
    const tickDecimals = Math.max(stepDecimals(step), decimals);
    const lastY = Math.round(y(shown.c));
    const plateHeight = px(18);
    const tickYs = ticks
      .map((tick) => ({ tick, ty: Math.round(y(tick)) }))
      .filter(({ ty }) => ty >= top - px(1) && ty <= plotBottom + px(1));
    ctx.fillStyle = cssColour(colours.grid);
    for (const { ty } of tickYs) ctx.fillRect(plotLeft, ty, plotRight - plotLeft, Math.max(1, Math.floor(dpr)));
    ctx.fillStyle = cssColour(colours.text);
    ctx.textAlign = 'left';
    for (const { tick, ty } of tickYs) {
      // The last price plate wins over a tick label it would touch.
      if (Math.abs(ty - lastY) < plateHeight + px(6)) continue;
      ctx.fillText(formatPrice(tick, tickDecimals), plotRight + px(8), ty);
    }

    // Candles, clipped to the plot.
    ctx.save();
    ctx.beginPath();
    // While unveiling, the clip's right edge sweeps from left to right.
    const clipRight = revealing ? plotLeft + (plotRight - plotLeft) * easeOutCubic(revealT) : plotRight;
    ctx.rect(plotLeft, 0, clipRight - plotLeft, plotBottom + 1);
    ctx.clip();
    ctx.globalAlpha = 1;

    const firstOnScreen = from;
    const upFill = cssColour(colours.up);
    const downFill = cssColour(colours.down);
    const wickFill = cssColour(colours.wick);
    const half = (body - wick) / 2;

    for (let i = firstOnScreen; i < n; i++) {
      const cx = centre(i);
      const wickLeft = cx - Math.floor(wick / 2);
      if (wickLeft + wick + half < plotLeft || wickLeft - half > plotRight) continue;
      const candle = display(i);
      const up = candle.c >= candle.o;
      const yHigh = Math.round(y(candle.h));
      const yLow = Math.round(y(candle.l));
      const bodyTop = Math.round(y(Math.max(candle.o, candle.c)));
      let bodyBottom = Math.round(y(Math.min(candle.o, candle.c)));
      if (bodyBottom - bodyTop < wick) bodyBottom = bodyTop + wick;

      // Wick: above and below the body only, so a pale body keeps its edge.
      ctx.fillStyle = wickFill;
      if (bodyTop > yHigh) ctx.fillRect(wickLeft, yHigh, wick, bodyTop - yHigh);
      if (yLow > bodyBottom) ctx.fillRect(wickLeft, bodyBottom, wick, yLow - bodyBottom);
      // Body: solid in both directions. In graphite, rising is near white and falling is grey.
      // Outlined rising bodies were tried and read as noise at this size.
      ctx.fillStyle = up ? upFill : downFill;
      ctx.fillRect(wickLeft - half, bodyTop, body, bodyBottom - bodyTop);
    }
    ctx.restore();

    // Hover column.
    let hovered: Candle | undefined;
    if (hoverX !== undefined && !revealing) {
      const hx = hoverX * dpr;
      const index = Math.round((hx - baseX) / spacing) + n - 1;
      if (index >= firstOnScreen && index < n && hx <= plotRight) {
        hovered = display(index);
        const cx = centre(index) - Math.floor(wick / 2);
        ctx.fillStyle = cssColour(colours.text, 0.22);
        ctx.fillRect(cx, top, Math.max(1, Math.floor(dpr)), plotHeight);
      }
    }

    // Last price line and plate.
    if (lastY >= top && lastY <= plotBottom) {
      ctx.fillStyle = cssColour(colours.text, 0.45);
      const dash = px(2);
      const gap = px(3);
      for (let x = plotLeft; x < plotRight; x += dash + gap) {
        ctx.fillRect(x, lastY, Math.min(dash, plotRight - x), Math.max(1, Math.floor(dpr)));
      }
      const label = formatPrice(shown.c, decimals);
      const plateTop = Math.round(lastY - plateHeight / 2);
      ctx.fillStyle = cssColour(colours.text);
      ctx.fillRect(plotRight, plateTop, width - plotRight, plateHeight);
      ctx.fillStyle = GROUND;
      ctx.fillText(label, plotRight + px(8), lastY + px(0.5));
    }

    // Time labels under the plot.
    const times: number[] = [];
    for (let i = firstOnScreen; i < n; i++) times.push((series[i] as Candle).t);
    const minColumns = Math.ceil(px(cssWidth < 480 ? 64 : 84) / spacing);
    const timeIndexes = timeTickIndexes(times, intervalMs, minColumns);
    ctx.textAlign = 'center';
    ctx.fillStyle = cssColour(colours.text);
    const timeY = plotBottom + Math.round(timeBand / 2) + px(1);
    for (const offset of timeIndexes) {
      const i = firstOnScreen + offset;
      const cx = centre(i);
      const label = formatTime((series[i] as Candle).t);
      const half = ctx.measureText(label).width / 2;
      if (cx - half < plotLeft || cx + half > plotRight) continue;
      ctx.fillText(label, cx, timeY);
    }
    ctx.globalAlpha = 1;

    // Readout line.
    if (hovered) {
      const d = priceDecimals(hovered.c);
      readout.textContent = `${formatTime(hovered.t)}  O ${formatPrice(hovered.o, d)}  H ${formatPrice(hovered.h, d)}  L ${formatPrice(hovered.l, d)}  C ${formatPrice(hovered.c, d)}`;
    }
    setReading(hovered !== undefined);

    return moving;
  }

  // --- Handle ----------------------------------------------------------------
  return {
    get state() {
      return state;
    },
    setTheme(theme: CandleTheme) {
      if (destroyed) return;
      themeFrom = colours;
      themeTo = toColours(theme, themeTo);
      themeStart = reducedMotion ? -Infinity : performance.now();
      requestFrame();
    },
    destroy() {
      if (destroyed) return;
      destroyed = true;
      wanted = false;
      drawable = false;
      disconnect();
      stopSample();
      clearTimeout(hoverHideTimer);
      cancelAnimationFrame(frame);
      frame = 0;
      nearObserver.disconnect();
      screenObserver.disconnect();
      resizer.disconnect();
      clearTimeout(fontTimer);
      document.removeEventListener('visibilitychange', onVisibility);
      media?.removeEventListener('change', onMotion);
      canvas.removeEventListener('pointermove', onPointer);
      canvas.removeEventListener('pointerdown', onPointer);
      canvas.removeEventListener('pointerup', onPointer);
      canvas.removeEventListener('pointerleave', onLeave);
      canvas.removeEventListener('pointercancel', clearHover);
      canvas.width = 0;
      canvas.height = 0;
      series = [];
      walk = undefined;
      forming = undefined;
      root.replaceChildren(...previousChildren);
      if (!hadClass) root.classList.remove('candle-chart');
      delete root.dataset.state;
      delete root.dataset.active;
    },
  };
}

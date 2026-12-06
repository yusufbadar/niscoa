/**
 * The landing page hero: one object at a time, made of fine grains on the page
 * ground. A lit sphere with a thin spray drifting up and to the left, then the
 * Niscoa symbol, a ring and a ribbon, about six seconds each, and round
 * again. Each picture dissolves into the next: every grain flies from its
 * home in the old picture to the home it is paired with in the new one, so
 * neighbours move alike and the stage is never empty (see match.ts and
 * shaders.ts). Where the new picture has fewer grains the rest fade out on
 * the way, and where it has more the extra ones fade in on the way.
 * Every grain is the same white (#f5f5f7). Moving the pointer stirs the
 * grains a little, as a spoon stirs a liquid: a wide soft swirl round its
 * path that never parts them, and they ease home over about a second and a
 * half. The visitor cannot rotate or drag anything.
 *
 * Raw WebGL2, no vertex buffers, no dependencies. Grain homes, and the
 * pairings of the homes of one picture with the next, are made in a Web
 * Worker (on the main thread, in small tasks, where workers are missing).
 * Every motion is a function of the clock, never of the frame count, and the
 * piece draws on every animation frame the display offers.
 *
 * Layout: the object lives in a stage between the canvas edges and two lines
 * measured from the page (see `HeroOptions.avoid` and ./layout.ts). Two
 * optional custom properties on the canvas tune it (plain numbers):
 *   --hero-unit   one picture unit as a share of the stage's shorter side
 *                 (default 0.36, the sphere's radius is 0.62 units)
 *   --hero-place  where the object sits in the spare height, 0 top to 1 bottom
 *                 (default 0.5)
 * The canvas must take its size from CSS (for example absolutely placed in a
 * box with a fixed height), so drawing never moves the layout.
 */
import { COVER_SIZE, coverMap, releaseHomeCaches, sampleHomes, unpackHome } from './homes';
import type { HomesJob, HomesResult, MatchJob, MatchResult } from './homes-worker';
import { FADE, STAGE_PROPERTIES, stageFor, stageProperties, type Stage } from './layout';
import { matchHomes } from './match';
import { BOX, DEFAULT_ORDER, evaluatePicture, LOOKS, pictureOrder, WIND, type PictureKind, type ThirdPicture } from './pictures';
import { createPointerField, POINTER_ROWS, POINTER_SAMPLES } from './pointer';
import { COMPOSE_FRAGMENT_SHADER, COMPOSE_VERTEX_SHADER, FRAGMENT_SHADER, VERTEX_SHADER } from './shaders';

export type { PictureKind, ThirdPicture } from './pictures';
export { isPictureKind, isThirdPicture, PICTURE_KINDS, THIRD_PICTURES } from './pictures';

export interface HeroOptions {
  /** Overrides prefers-reduced-motion when set. */
  reducedMotion?: boolean;
  /** Upper limit on the grain count (rounded down to a power of two). */
  maxParticles?: number;
  /** Three pictures instead, for the dev pages: the sphere, the symbol and this one of THIRD_PICTURES. */
  third?: ThirdPicture;
  /** The pictures in order (default DEFAULT_ORDER: sphere, symbol, ring, ribbon). One picture is held for good. */
  pictures?: readonly PictureKind[];
  /**
   * Elements the grains keep clear of. The bottom edge of `above` (the
   * header) and the top edge of `below` (the words) bound the stage. They are
   * measured on start, on resize and when the fonts have loaded.
   */
  avoid?: { above?: Element | null; below?: Element | null };
  /**
   * An element that gets the stage as CSS custom properties (see
   * STAGE_PROPERTIES in ./layout.ts), written on start and again whenever the
   * stage is measured, and removed by destroy(). The landing page passes the
   * canvas's parent (.hero__stage), so its CSS can place things by the object.
   */
  publish?: HTMLElement | null;
}

export interface HeroHandle {
  destroy(): void;
  setPaused(paused: boolean): void;
  readonly info: { particles: number; renderer: string };
}

/**
 * Development hooks, kept outside the handle so the shipped contract stays
 * small. Capture and timing scripts use them to hold a picture or a moment.
 */
export interface HeroDevHooks {
  /** Sends the grains to picture `index` and holds it there. */
  show(index: number): void;
  /** Freezes the piece's clock at `seconds` (null lets it run again). */
  pin(seconds: number | null): void;
  /** Holds a travel from picture `from` to `to` at `progress` (0 to 1), clock frozen. False until both pictures and their pairing are ready (it asks for the pairing). */
  travel(from: number, to: number, progress: number): boolean;
  /** Holds the opening gather from the haze into the first picture at `progress` (0 to 1), clock frozen. */
  gather(progress: number): boolean;
  /** Recent frames: ms between frames and ms of script per frame, oldest first. */
  timings(): { intervals: number[]; script: number[] };
  readonly pictures: readonly PictureKind[];
  readonly state: {
    time: number;
    picture: number;
    travelling: boolean;
    progress: number;
    ready: boolean;
    particles: number;
    /** Pictures ready to show and to leave: homes on the GPU, and the pairing with the next picture. */
    built: number;
    /** Frames drawn so far. */
    frames: number;
    /** Grains shown in each picture. */
    shown: number[];
    /** Pointer samples still pushing in the last frame drawn (0 when every grain is home). */
    pushing: number;
    /** True when the grains are drawn straight into an sRGB drawing buffer, false with the light texture and its last pass. */
    srgbBuffer: boolean;
    stage: Stage & { width: number; height: number; dpr: number };
  };
}

export const heroDevHooks = new WeakMap<HeroHandle, HeroDevHooks>();

const GRID = 512; // picture grid, one cell is under one CSS px on desktop
const DWELL = 6; // s on each picture before the next one
const TRAVEL = 3; // s
const GATHER = 2; // s, first gather from the opening haze
const FIRST_DWELL = 5; // s on the first picture, so all four have been seen by about 28 s
const STILL_TIME = 5.3; // s, the clock value of the still frame (spray mid-loop)
const COVER = 2.4; // grains' light per device px on the sphere, on average
const GAIN = 0.46; // brightness of one grain at that cover
const MAX_COUNT = 1 << 16; // at pixel ratio 2, fewer below
const MIN_COUNT = 1 << 12;
const PUSH = 11; // CSS px, the stir of one fast pointer sample on its path (see stirHalf in shaders.ts)
const PUSH_LIMIT = 13; // CSS px, no grain is moved farther, even by strokes that circle back
const SPREAD = 0.34; // picture units, sigma of the stir across the path (it turns back at one sigma, fades by four)
const STIR_FADE = 1.25; // sigmas, how softly the stir begins and ends along the path
const STIR_CUT = 4; // sigmas from the path, past which the stir is nothing
const LEAN = 1.5; // CSS px, the most the whole object leans with a stroke
const TURN = 1.5; // CSS px at the rim, the most a stroke past the middle turns it
const WATCH_FRAMES = 90; // frames in the watchdog's window
const SLOW_FRAME_MS = 20; // a window slower than this on average steps the grains down
const DROP_FADE = 1.2; // s, cross fade when the watchdog lowers the count
const STATS = 4096; // frames kept for timings()
/** The sphere's lit area (sum of home weights per grid cell, see homes.ts):
 *  the reference every picture's share of the grains is measured against.
 *  hero.test.ts keeps it equal to the computed value. */
export const SPHERE_AREA = 0.1612;
/** No picture shows fewer than this share of the grains. */
const MIN_SHARE = 0.08;

/** Palette (tokens.css): the ground and the grains' one colour. */
const GROUND_HEX = '#050508';
const GRAIN_HEX = '#f5f5f7';
/** Brightness of a grain of tone 0, as in the shader (tone 1 is full). */
const DIM = 0.3;

const toLinear = (channel: number): number => {
  const c = channel / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};
const hexLinear = (hex: string): [number, number, number] => [
  toLinear(Number.parseInt(hex.slice(1, 3), 16)),
  toLinear(Number.parseInt(hex.slice(3, 5), 16)),
  toLinear(Number.parseInt(hex.slice(5, 7), 16)),
];
const GROUND = hexLinear(GROUND_HEX);
const LIT = hexLinear(GRAIN_HEX);

/** WebGL's sized drawing buffer, not yet in the DOM types. */
interface SizedDrawingBuffer {
  drawingBufferStorage?(format: number, width: number, height: number): void;
  readonly drawingBufferFormat?: number;
}

/** Whether the browser lets a WebGL2 canvas choose its drawing buffer's format. */
const offersSizedBuffer = (): boolean =>
  typeof WebGL2RenderingContext !== 'undefined' &&
  typeof (WebGL2RenderingContext.prototype as SizedDrawingBuffer).drawingBufferStorage === 'function';

/**
 * Makes the canvas's drawing buffer sRGB, so the grains can be blended in
 * linear light straight onto the ground colour with no light texture and no
 * last pass: two full-canvas memory passes fewer each frame. False when the
 * browser cannot.
 */
function useSrgbBuffer(gl: WebGL2RenderingContext, width: number, height: number): boolean {
  const sized = gl as WebGL2RenderingContext & SizedDrawingBuffer;
  if (gl.isContextLost() || typeof sized.drawingBufferStorage !== 'function') return false;
  try {
    sized.drawingBufferStorage(gl.SRGB8_ALPHA8, width, height);
  } catch {
    return false;
  }
  return sized.drawingBufferFormat === gl.SRGB8_ALPHA8;
}

const hasSrgbBuffer = (gl: WebGL2RenderingContext): boolean =>
  (gl as WebGL2RenderingContext & SizedDrawingBuffer).drawingBufferFormat === gl.SRGB8_ALPHA8;

interface View extends Stage {
  width: number; // CSS px
  height: number;
  dpr: number;
  /** A grain's width in device px, a whole number, at least 2: a box that
   *  wide blurred by a 1 px soft edge, so it spreads the same light wherever
   *  it sits (see shaders.ts). */
  grain: number;
}

const readNumber = (style: CSSStyleDeclaration, name: string, fallback: number): number => {
  const value = Number.parseFloat(style.getPropertyValue(name));
  return Number.isFinite(value) ? value : fallback;
};

/**
 * Measures the canvas and the lines it keeps clear of, in canvas CSS px. A
 * sticky or fixed header is measured where it sits with the page at the top,
 * so scrolling never changes the stage.
 */
function readView(canvas: HTMLCanvasElement, avoid: HeroOptions['avoid']): View {
  const rect = canvas.getBoundingClientRect();
  const style = getComputedStyle(canvas);
  const width = Math.max(1, rect.width);
  const height = Math.max(1, rect.height);
  let top = 0;
  let bottom = height;
  const above = avoid?.above;
  if (above) {
    const box = above.getBoundingClientRect();
    const position = getComputedStyle(above).position;
    const pinned = position === 'sticky' || position === 'fixed';
    // With the page scrolled, a pinned header sits at the top of the window:
    // its edge with the page at the top is its height from the top of the page.
    const edge = pinned && window.scrollY > 0 ? box.height : box.bottom + window.scrollY;
    top = edge - (rect.top + window.scrollY);
  }
  const below = avoid?.below;
  if (below) bottom = below.getBoundingClientRect().top - rect.top;
  const stage = stageFor({
    width,
    height,
    top,
    bottom,
    unitShare: readNumber(style, '--hero-unit', 0.36),
    place: readNumber(style, '--hero-place', 0.5),
  });
  const dpr = Math.min(2, Math.max(1, window.devicePixelRatio || 1));
  // Never under 2 device px. A little larger on dense screens, so fewer
  // grains still cover the lit side without gaps.
  return { ...stage, width, height, dpr, grain: dpr >= 1.5 ? 3 : 2 };
}

const floorPow2 = (value: number): number => 2 ** Math.floor(Math.log2(Math.max(1, value)));

/** Grains the sphere would want at COVER, in device px. */
const idealCount = (view: View): number => (COVER * Math.PI * (BOX * view.unit * view.dpr) ** 2) / view.grain ** 2;

/**
 * Grain counts from the object's area: `draw` grains are drawn, at most 2^16
 * at pixel ratio 2 and a quarter of that at ratio 1. Homes are built for
 * `built`, the next power of two. Homes are stored so that any first n grains
 * are spread evenly over the picture (see homes.ts), so `draw` can be any number.
 */
function chooseCounts(view: View, maxParticles?: number): { built: number; draw: number } {
  const cap = Math.round(MAX_COUNT * (view.dpr / 2) ** 2);
  let draw = Math.round(Math.min(cap, Math.max(MIN_COUNT, idealCount(view))));
  if (maxParticles !== undefined && maxParticles > 0) draw = Math.min(draw, Math.floor(maxParticles));
  draw = Math.max(1024, draw);
  return { built: 2 ** Math.ceil(Math.log2(draw)), draw };
}

/** Brightness of one grain: fewer grains than wanted are each brighter, so the tone holds. */
const grainGain = (view: View, count: number): number => GAIN * Math.min(2.5, Math.max(0.5, idealCount(view) / count));

function compile(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error('hero: createShader failed');
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) {
    const log = gl.getShaderInfoLog(shader);
    gl.deleteShader(shader);
    throw new Error(`hero: shader failed to compile: ${log ?? ''}`);
  }
  return shader;
}

function link(gl: WebGL2RenderingContext, vertexSource: string, fragmentSource: string): WebGLProgram {
  const vertex = compile(gl, gl.VERTEX_SHADER, vertexSource);
  const fragment = compile(gl, gl.FRAGMENT_SHADER, fragmentSource);
  const program = gl.createProgram();
  if (!program) throw new Error('hero: could not create a program');
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  gl.detachShader(program, vertex);
  gl.detachShader(program, fragment);
  gl.deleteShader(vertex);
  gl.deleteShader(fragment);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) {
    const log = gl.getProgramInfoLog(program);
    gl.deleteProgram(program);
    throw new Error(`hero: program failed to link: ${log ?? ''}`);
  }
  return program;
}

const UNIFORMS = [
  'uFrom', 'uTo', 'uRowShift', 'uHalf', 'uTint', 'uFromCloud', 'uProgress', 'uTime', 'uLookFrom', 'uLookTo', 'uLine',
  'uGain', 'uKeep', 'uWind', 'uView', 'uFrame', 'uBox', 'uFade', 'uRadius', 'uPointSize', 'uCamera', 'uDropFrom',
  'uDrop', 'uPointer', 'uStir', 'uPointerCount', 'uPushInv2', 'uLean',
] as const;
type UniformName = (typeof UNIFORMS)[number];

interface Gpu {
  grains: WebGLProgram;
  compose: WebGLProgram;
  vao: WebGLVertexArrayObject;
  uniforms: Record<UniformName, WebGLUniformLocation | null>;
  scene: { texture: WebGLTexture | null; framebuffer: WebGLFramebuffer | null; width: number; height: number };
  composeScene: WebGLUniformLocation | null;
  textures: (WebGLTexture | null)[];
  /** Where each picture lies, COVER_SIZE square R8 maps (see coverMap). */
  covers: (WebGLTexture | null)[];
  /** Pairings of the homes of two pictures (key `from>to`), R32UI in the homes' layout (see match.ts). */
  matches: Map<string, WebGLTexture | null>;
  /** A 1 x 1 R32UI texture for the pairing's unit when there is none. */
  noMatch: WebGLTexture | null;
  /** 1 when a travel uses a pairing. */
  matched: WebGLUniformLocation | null;
  /** The pointer's samples, POINTER_SAMPLES x POINTER_ROWS RGBA float texels (see pointer.ts). */
  pointer: WebGLTexture | null;
}

function createGpu(gl: WebGL2RenderingContext, pictures: number): Gpu {
  const grains = link(gl, VERTEX_SHADER, FRAGMENT_SHADER);
  const compose = link(gl, COMPOSE_VERTEX_SHADER, COMPOSE_FRAGMENT_SHADER);
  const vao = gl.createVertexArray();
  if (!vao) throw new Error('hero: could not create a vertex array');
  const uniforms = {} as Record<UniformName, WebGLUniformLocation | null>;
  for (const name of UNIFORMS) uniforms[name] = gl.getUniformLocation(grains, name);
  // Fixed uniforms.
  gl.useProgram(grains);
  gl.uniform1i(uniforms.uFrom, 0);
  gl.uniform1i(uniforms.uTo, 1);
  gl.uniform1i(gl.getUniformLocation(grains, 'uCoverFrom'), 4);
  gl.uniform1i(gl.getUniformLocation(grains, 'uCoverTo'), 5);
  gl.uniform1i(gl.getUniformLocation(grains, 'uMatch'), 6);
  const matched = gl.getUniformLocation(grains, 'uMatched');
  gl.uniform1i(uniforms.uPointer, 3);
  gl.uniform2f(uniforms.uWind, WIND[0], WIND[1]);
  gl.uniform1f(uniforms.uPushInv2, 1 / (PUSH_LIMIT * PUSH_LIMIT));
  gl.useProgram(compose);
  const composeScene = gl.getUniformLocation(compose, 'uScene');
  gl.uniform1i(composeScene, 2);
  gl.uniform3f(gl.getUniformLocation(compose, 'uGround'), GROUND[0], GROUND[1], GROUND[2]);
  gl.uniform3f(gl.getUniformLocation(compose, 'uLit'), LIT[0], LIT[1], LIT[2]);
  gl.useProgram(null);
  const pointer = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, pointer);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, POINTER_SAMPLES, POINTER_ROWS, 0, gl.RGBA, gl.FLOAT, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.bindTexture(gl.TEXTURE_2D, null);
  const noMatch = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, noMatch);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32UI, 1, 1, 0, gl.RED_INTEGER, gl.UNSIGNED_INT, new Uint32Array(1));
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.bindTexture(gl.TEXTURE_2D, null);
  return {
    grains,
    compose,
    vao,
    uniforms,
    scene: { texture: null, framebuffer: null, width: 0, height: 0 },
    composeScene,
    textures: Array.from({ length: pictures }, () => null),
    covers: Array.from({ length: pictures }, () => null),
    matches: new Map(),
    noMatch,
    matched,
    pointer,
  };
}

/** (Re)makes the sRGB texture the grains are drawn into. False if it cannot be drawn to. */
function sizeScene(gl: WebGL2RenderingContext, gpu: Gpu, width: number, height: number): boolean {
  const scene = gpu.scene;
  if (scene.texture && scene.width === width && scene.height === height) return true;
  if (!scene.texture) scene.texture = gl.createTexture();
  if (!scene.framebuffer) scene.framebuffer = gl.createFramebuffer();
  gl.bindTexture(gl.TEXTURE_2D, scene.texture);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.bindTexture(gl.TEXTURE_2D, null);
  gl.bindFramebuffer(gl.FRAMEBUFFER, scene.framebuffer);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, scene.texture, 0);
  const complete = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  scene.width = width;
  scene.height = height;
  return complete || gl.isContextLost();
}

function freeGpu(gl: WebGL2RenderingContext, gpu: Gpu): void {
  if (gl.isContextLost()) return;
  for (const texture of gpu.textures) if (texture) gl.deleteTexture(texture);
  for (const texture of gpu.covers) if (texture) gl.deleteTexture(texture);
  for (const texture of gpu.matches.values()) if (texture) gl.deleteTexture(texture);
  if (gpu.noMatch) gl.deleteTexture(gpu.noMatch);
  if (gpu.scene.texture) gl.deleteTexture(gpu.scene.texture);
  if (gpu.scene.framebuffer) gl.deleteFramebuffer(gpu.scene.framebuffer);
  if (gpu.pointer) gl.deleteTexture(gpu.pointer);
  gl.deleteVertexArray(gpu.vao);
  gl.deleteProgram(gpu.grains);
  gl.deleteProgram(gpu.compose);
}

function rendererName(gl: WebGL2RenderingContext): string {
  const debug = gl.getExtension('WEBGL_debug_renderer_info');
  const name = debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  return typeof name === 'string' ? name : 'unknown';
}

const seedFor = (kind: PictureKind): number => 0x51a7 + (kind === 'sphere' ? 0 : kind === 'symbol' ? 977 : 1954);

/**
 * Builds grain homes, and pairs the homes of two pictures for a travel (see
 * match.ts). A Web Worker when the browser has one, otherwise the main
 * thread, one job per task.
 */
interface HomesBuilder {
  homes(job: Omit<HomesJob, 'ticket' | 'job'>): void;
  match(job: Omit<MatchJob, 'ticket' | 'job'>): void;
  destroy(): void;
}

type BuildJob = HomesJob | MatchJob;
type BuildResult = HomesResult | MatchResult;

/** One key per picture and one per pair: a newer job replaces an older one with the same key. */
const jobKey = (job: BuildJob | BuildResult): string => (job.job === 'homes' ? `homes ${job.index}` : `match ${job.from} ${job.to}`);

function createHomesBuilder(
  onHomes: (result: HomesResult, count: number) => void,
  onMatch: (result: MatchResult, count: number) => void,
): HomesBuilder {
  let ticket = 0;
  // Latest ticket per key: an older answer for the same picture or pair is dropped.
  const latest = new Map<string, { ticket: number; count: number }>();
  let worker: Worker | null = null;
  const timers = new Set<number>();
  const jobs = new Map<string, BuildJob>(); // latest job per key, for a main-thread retry
  let destroyed = false;

  const finish = (result: BuildResult): void => {
    const key = jobKey(result);
    const wanted = latest.get(key);
    if (destroyed || !wanted || wanted.ticket !== result.ticket) return;
    jobs.delete(key);
    if (result.job === 'homes') onHomes(result, wanted.count);
    else onMatch(result, wanted.count);
  };

  const buildHere = (job: BuildJob): void => {
    const timer = window.setTimeout(() => {
      timers.delete(timer);
      if (destroyed || latest.get(jobKey(job))?.ticket !== job.ticket) return;
      if (job.job === 'homes') {
        const homes = sampleHomes(evaluatePicture(job.kind, job.grid), job.count, job.seed);
        finish({ job: 'homes', ticket: job.ticket, index: job.index, data: homes.data, area: homes.area });
      } else {
        finish({ job: 'match', ticket: job.ticket, from: job.from, to: job.to, match: matchHomes(job.a, job.b, job.count) });
      }
    }, 16);
    timers.add(timer);
  };

  try {
    worker = new Worker(new URL('./homes-worker.ts', import.meta.url), { type: 'module' });
    worker.onmessage = (event: MessageEvent<BuildResult>) => finish(event.data);
    worker.onerror = (event) => {
      // The worker could not start (for example a strict content policy):
      // do everything still waiting on the main thread instead.
      event.preventDefault();
      worker?.terminate();
      worker = null;
      for (const job of jobs.values()) buildHere(job);
    };
  } catch {
    worker = null;
  }

  const send = (job: BuildJob): void => {
    if (destroyed) return;
    const key = jobKey(job);
    latest.set(key, { ticket: job.ticket, count: job.count });
    jobs.set(key, job);
    if (worker) worker.postMessage(job);
    else buildHere(job);
  };

  return {
    homes(job) {
      send({ ...job, job: 'homes', ticket: ++ticket });
    },
    match(job) {
      send({ ...job, job: 'match', ticket: ++ticket });
    },
    destroy() {
      destroyed = true;
      worker?.terminate();
      worker = null;
      for (const timer of timers) window.clearTimeout(timer);
      timers.clear();
      latest.clear();
      jobs.clear();
    },
  };
}

/**
 * Mounts the piece on `canvas`. Returns null when WebGL2 is missing (draw a
 * still with `drawFallback` then). The canvas should have pointer-events: none
 * and aria-hidden="true". This module never listens on it for input.
 */
export function createHero(canvas: HTMLCanvasElement, options: HeroOptions = {}): HeroHandle | null {
  const order: readonly PictureKind[] =
    options.pictures && options.pictures.length > 0 ? options.pictures : options.third ? pictureOrder(options.third) : DEFAULT_ORDER;
  // An sRGB drawing buffer needs a canvas with alpha (it is kept fully
  // opaque). Without one the light texture path works with either.
  const sizedBuffer = offersSizedBuffer();
  const context = canvas.getContext('webgl2', {
    alpha: sizedBuffer,
    antialias: false,
    depth: false,
    stencil: false,
    premultipliedAlpha: true,
    preserveDrawingBuffer: false,
    powerPreference: 'default',
  });
  if (!context) return null;
  const gl: WebGL2RenderingContext = context;

  let gpu: Gpu;
  // Grains straight into an sRGB drawing buffer, or into the light texture.
  let direct = sizedBuffer && useSrgbBuffer(gl, canvas.width, canvas.height);
  try {
    gpu = createGpu(gl, order.length);
    if (!direct && !sizeScene(gl, gpu, 1, 1)) throw new Error('hero: cannot draw into an sRGB texture');
  } catch (error) {
    console.error(error);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return null;
  }
  const renderer = rendererName(gl);

  // --- State ---------------------------------------------------------------
  let destroyed = false;
  let lost = false;
  let paused = false;
  let hidden = document.hidden;
  let onScreen = true;
  const reducedQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  let reduced = options.reducedMotion ?? reducedQuery.matches;

  let view = readView(canvas, options.avoid);
  // The stage for the page's CSS (HeroOptions.publish).
  const publish = (): void => {
    const target = options.publish;
    if (!target) return;
    for (const [name, value] of Object.entries(stageProperties(view))) target.style.setProperty(name, value);
  };
  publish();
  const counts = chooseCounts(view, options.maxParticles);
  let builtCount = counts.built;
  let drawCount = counts.draw;
  let gain = grainGain(view, drawCount);
  // Size of the homes now in each texture (0 while none).
  const texCount: number[] = order.map(() => 0);
  // Lit area of each picture, and the share of the grains it shows. A picture
  // with less area shows fewer grains, so every picture has the same grain
  // and the same tone (the rest fade out on the way there). A look may ask
  // for a little less (a thin tube would otherwise read hotter than the sphere).
  const looks = order.map((kind) => LOOKS[kind]);
  const areas: number[] = order.map(() => 0);
  const keepShare = new Float32Array(order.length).fill(1);
  const updateShares = (): void => {
    for (let i = 0; i < order.length; i++) {
      const wanted = ((looks[i]?.grains ?? 1) * (areas[i] || SPHERE_AREA)) / SPHERE_AREA;
      keepShare[i] = Math.min(1, Math.max(MIN_SHARE, wanted));
    }
  };

  let time = 0; // s on the piece's own clock
  let pinned: number | null = null;
  let lastFrame = -1; // performance.now() of the last frame
  let current = 0;
  let started = false; // the opening gather has begun
  let travelling = false;
  let travelFrom = -1; // picture index, or -1 for the opening haze
  let travelTo = 0;
  let travelStart = 0;
  let travelSpan = TRAVEL;
  let dwellUntil = DWELL;
  let forced: number | null = null; // development: hold this picture
  // The watchdog's cross fade.
  let dropFrom = 0; // new count, 0 when no fade runs
  let dropStart = 0;
  const pointerTexels = new Float32Array(POINTER_SAMPLES * POINTER_ROWS * 4);
  const pointerColumn = new Float32Array(POINTER_ROWS * 4); // one slot's texels, for a one-column upload
  let pointerStale = true; // the whole pointer texture lags the pool
  let pointerColumns = 0; // slots (bit j for slot j) whose column lags the pool
  let pushing = 0; // live pointer samples in the last frame drawn
  const lean = new Float32Array(3); // the whole object's lean x, y and turn (see PointerField.lean)
  const watch = new Float32Array(WATCH_FRAMES);
  let watched = 0;
  let slowWindows = 0;
  let watchFrom = 3; // piece clock, s: the watchdog starts judging here
  let watchdogCap = Infinity; // the lowest count the watchdog has stepped down to
  const intervals = new Float32Array(STATS);
  const scripts = new Float32Array(STATS);
  let statCount = 0;

  const clockMs = (): number => (lastFrame < 0 || !running() ? time * 1000 : time * 1000 + (performance.now() - lastFrame));
  const pointer = createPointerField(canvas, clockMs, () => {
    if (!reduced) wake();
  });
  pointer.setEnabled(!reduced);

  // --- Homes ---------------------------------------------------------------
  const rowShift = (count: number): number => Math.ceil(Math.round(Math.log2(count)) / 2);

  const upload = (index: number, data: Float32Array, count: number): void => {
    if (lost || destroyed) return;
    const shift = rowShift(count);
    const width = 1 << shift;
    const height = count >> shift;
    let texture = gpu.textures[index] ?? null;
    if (!texture) {
      texture = gl.createTexture();
      gpu.textures[index] = texture;
    }
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, width, height, 0, gl.RGBA, gl.FLOAT, data);
    let cover = gpu.covers[index] ?? null;
    if (!cover) {
      cover = gl.createTexture();
      gpu.covers[index] = cover;
    }
    gl.bindTexture(gl.TEXTURE_2D, cover);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, COVER_SIZE, COVER_SIZE, 0, gl.RED, gl.UNSIGNED_BYTE, coverMap(data, count));
    gl.bindTexture(gl.TEXTURE_2D, null);
    texCount[index] = count;
  };

  const ready = (index: number): boolean => texCount[index] === builtCount;

  // --- Pairings ------------------------------------------------------------
  // A travel from one picture to another moves grain i from its home in the
  // old picture to the home the pairing gives it in the new one (see
  // match.ts). Each picture's homes are kept for that.
  const homeData: (Float32Array | null)[] = order.map(() => null);
  const pairKey = (from: number, to: number): string => `${from}>${to}`;
  const matchCount = new Map<string, number>(); // the count each pairing on the GPU was made for
  const matchAsked = new Map<string, number>(); // the count each pairing was last asked for
  const pairsWanted = new Set<string>(); // pairs outside the loop that the development hooks asked for
  const matched = (from: number, to: number): boolean => matchCount.get(pairKey(from, to)) === builtCount;

  const uploadMatch = (key: string, data: Uint32Array, count: number): void => {
    if (lost || destroyed) return;
    const shift = rowShift(count);
    let texture = gpu.matches.get(key) ?? null;
    if (!texture) {
      texture = gl.createTexture();
      gpu.matches.set(key, texture);
    }
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32UI, 1 << shift, count >> shift, 0, gl.RED_INTEGER, gl.UNSIGNED_INT, data);
    gl.bindTexture(gl.TEXTURE_2D, null);
    matchCount.set(key, count);
  };

  const requestMatch = (from: number, to: number): void => {
    const key = pairKey(from, to);
    const a = homeData[from];
    const b = homeData[to];
    // Asked again when both pictures' homes have arrived.
    if (from === to || !a || !b || !ready(from) || !ready(to)) return;
    if (matched(from, to) || matchAsked.get(key) === builtCount) return;
    matchAsked.set(key, builtCount);
    builder.match({ from, to, count: builtCount, a, b });
  };

  /** The pairings of the loop (each picture with the next), then any the hooks asked for. */
  const requestMatches = (): void => {
    for (let index = 0; order.length > 1 && index < order.length; index++) requestMatch(index, (index + 1) % order.length);
    for (const key of pairsWanted) {
      const [from, to] = key.split('>').map(Number);
      requestMatch(from!, to!);
    }
  };

  const builder = createHomesBuilder(
    (result, count) => {
      if (count !== builtCount) return; // built for an older size
      areas[result.index] = result.area;
      updateShares();
      homeData[result.index] = result.data;
      upload(result.index, result.data, count);
      if (!started && result.index === 0) begin();
      requestMatches();
      refresh();
    },
    (result, count) => {
      if (count !== builtCount) return;
      uploadMatch(pairKey(result.from, result.to), result.match, count);
      refresh();
    },
  );

  const request = (index: number): void => {
    const kind = order[index];
    if (!kind) return;
    builder.homes({ index, kind, count: builtCount, grid: GRID, seed: seedFor(kind) });
  };

  const requestAll = (): void => {
    // The picture on screen first, then the rest in order.
    const first = travelling ? travelTo : current;
    request(first);
    for (let index = 0; index < order.length; index++) if (index !== first) request(index);
  };

  // --- Frame ---------------------------------------------------------------
  const resize = (): void => {
    const width = Math.max(1, Math.round(view.width * view.dpr));
    const height = Math.max(1, Math.round(view.height * view.dpr));
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    if (lost) return;
    // A new size or a restored context may bring back the default format.
    if (direct && !hasSrgbBuffer(gl)) direct = useSrgbBuffer(gl, width, height);
    if (!direct && !sizeScene(gl, gpu, width, height)) console.error('hero: the grain texture is not drawable');
  };

  const compose = (): void => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.useProgram(gpu.compose);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, gpu.scene.texture);
    gl.bindVertexArray(gpu.vao);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
  };

  const render = (): void => {
    if (lost || destroyed) return;
    let progress = 1;
    let fromIndex = current;
    let toIndex = current;
    let fromCloud = false;
    if (travelling) {
      progress = Math.min(1, Math.max(0, (time - travelStart) / travelSpan));
      toIndex = travelTo;
      if (travelFrom < 0) fromCloud = true;
      else fromIndex = travelFrom;
    }
    // Straight onto the ground colour in the sRGB drawing buffer, or into
    // the light texture (cleared to no light) for the last pass.
    gl.bindFramebuffer(gl.FRAMEBUFFER, direct ? null : gpu.scene.framebuffer);
    gl.viewport(0, 0, canvas.width, canvas.height);
    if (direct) gl.clearColor(GROUND[0], GROUND[1], GROUND[2], 1);
    else gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (ready(toIndex) && (fromCloud || ready(fromIndex))) {
      const u = gpu.uniforms;
      gl.useProgram(gpu.grains);
      gl.bindVertexArray(gpu.vao);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      if (direct) gl.uniform3f(u.uTint, LIT[0], LIT[1], LIT[2]);
      else gl.uniform3f(u.uTint, 1, 1, 1);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, gpu.textures[fromCloud ? toIndex : fromIndex] ?? null);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, gpu.textures[toIndex] ?? null);
      gl.activeTexture(gl.TEXTURE4);
      gl.bindTexture(gl.TEXTURE_2D, gpu.covers[fromCloud ? toIndex : fromIndex] ?? null);
      gl.activeTexture(gl.TEXTURE5);
      gl.bindTexture(gl.TEXTURE_2D, gpu.covers[toIndex] ?? null);
      // Paired, every grain of either picture flies, also those past the
      // count drawn while one is held (see match.ts).
      const paired = travelling && !fromCloud && matched(fromIndex, toIndex);
      gl.activeTexture(gl.TEXTURE6);
      gl.bindTexture(gl.TEXTURE_2D, (paired ? gpu.matches.get(pairKey(fromIndex, toIndex)) : null) ?? gpu.noMatch);
      gl.uniform1i(gpu.matched, paired ? 1 : 0);

      gl.uniform1ui(u.uRowShift, rowShift(builtCount));
      gl.uniform1f(u.uFromCloud, fromCloud ? 1 : 0);
      gl.uniform1f(u.uProgress, progress);
      gl.uniform1f(u.uTime, time);
      const lookFrom = looks[fromCloud ? toIndex : fromIndex] ?? LOOKS.sphere;
      const lookTo = looks[toIndex] ?? LOOKS.sphere;
      gl.uniform4f(u.uLookFrom, lookFrom.spray, lookFrom.push, lookFrom.rim, lookFrom.breath);
      gl.uniform4f(u.uLookTo, lookTo.spray, lookTo.push, lookTo.rim, lookTo.breath);
      gl.uniform2f(u.uLine, lookFrom.line, lookTo.line);
      gl.uniform1f(u.uGain, gain);
      gl.uniform2f(
        u.uKeep,
        drawCount * (keepShare[fromCloud ? toIndex : fromIndex] ?? 1),
        drawCount * (keepShare[toIndex] ?? 1),
      );
      gl.uniform2f(u.uView, view.width, view.height);
      gl.uniform3f(u.uFrame, view.cx, view.cy, view.unit);
      gl.uniform4f(u.uBox, view.left, view.top, view.right, view.bottom);
      gl.uniform1f(u.uFade, FADE);
      gl.uniform1f(u.uRadius, (view.grain + 1) / 2 / view.dpr);
      gl.uniform1f(u.uPointSize, view.grain + 1);
      gl.uniform1f(u.uHalf, (view.grain + 1) / 2);
      // A very slow sway of the whole object. Nothing in a still frame.
      const yaw = reduced ? 0 : 0.03 * Math.sin((2 * Math.PI * time) / 47);
      const pitch = reduced ? 0 : 0.012 * Math.sin((2 * Math.PI * time) / 59 + 1);
      gl.uniform4f(u.uCamera, Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch));
      // The watchdog's cross fade: the grains past the new count fade out,
      // the rest brighten by as much, so the tone holds.
      if (dropFrom > 0) {
        const p = Math.min(1, Math.max(0, (time - dropStart) / DROP_FADE));
        gl.uniform1ui(u.uDropFrom, dropFrom);
        gl.uniform2f(u.uDrop, 1 - p, 1 + p * (drawCount / dropFrom - 1));
      } else {
        gl.uniform1ui(u.uDropFrom, 0xffffffff);
        gl.uniform2f(u.uDrop, 1, 1);
      }
      const live = reduced ? 0 : pointer.live(time * 1000);
      pointerColumns |= pointer.fill(pointerTexels, PUSH);
      pushing = live;
      gl.uniform1i(u.uPointerCount, live);
      if (live > 0) {
        gl.activeTexture(gl.TEXTURE3);
        gl.bindTexture(gl.TEXTURE_2D, gpu.pointer);
        // Only the slots that changed (while the pointer moves, mostly the
        // open piece alone): the shader shapes the push by time.
        if (pointerStale) {
          gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, POINTER_SAMPLES, POINTER_ROWS, gl.RGBA, gl.FLOAT, pointerTexels);
          pointerStale = false;
        } else {
          for (let j = 0; pointerColumns !== 0 && j < POINTER_SAMPLES; j++) {
            if ((pointerColumns & (1 << j)) === 0) continue;
            for (let row = 0; row < POINTER_ROWS; row++) {
              for (let c = 0; c < 4; c++) pointerColumn[row * 4 + c] = pointerTexels[(row * POINTER_SAMPLES + j) * 4 + c]!;
            }
            gl.texSubImage2D(gl.TEXTURE_2D, 0, j, 0, 1, POINTER_ROWS, gl.RGBA, gl.FLOAT, pointerColumn);
          }
        }
        pointerColumns = 0;
        const sigma = Math.max(1, SPREAD * view.unit);
        gl.uniform3f(u.uStir, 1 / (2 * sigma * sigma), STIR_FADE * sigma, STIR_CUT * sigma);
        pointer.lean(time * 1000, view.cx, view.cy, BOX * view.unit, LEAN, TURN, lean);
        gl.uniform3f(u.uLean, lean[0]!, lean[1]!, lean[2]!);
      }
      gl.drawArrays(gl.POINTS, 0, paired ? builtCount : drawCount);
      gl.disable(gl.BLEND);
      gl.bindVertexArray(null);
    }
    if (!direct) compose();
  };

  // --- Timeline ------------------------------------------------------------
  const startTravel = (to: number): void => {
    if (to === current || travelling) return;
    // Never set off before the next picture's homes and the pairing are on the GPU.
    if (!ready(to) || !matched(current, to)) {
      if (!ready(to)) request(to);
      pairsWanted.add(pairKey(current, to));
      requestMatches();
      dwellUntil = time + 0.5;
      return;
    }
    travelling = true;
    travelFrom = current;
    travelTo = to;
    travelStart = time;
    travelSpan = TRAVEL;
  };

  const advance = (): void => {
    if (travelling && time - travelStart >= travelSpan) {
      current = travelTo;
      travelling = false;
      // After the opening gather the first picture is held a little shorter.
      dwellUntil = time + (travelFrom < 0 ? FIRST_DWELL : DWELL);
    }
    if (dropFrom > 0 && time - dropStart >= DROP_FADE) {
      drawCount = dropFrom;
      gain = grainGain(view, drawCount);
      dropFrom = 0;
    }
    if (forced !== null && !travelling) {
      if (forced !== current) startTravel(forced);
      dwellUntil = time + DWELL;
      return;
    }
    if (!travelling && order.length > 1 && time >= dwellUntil) startTravel((current + 1) % order.length);
  };

  /** The opening gather, once the first picture's homes have arrived. */
  function begin(): void {
    started = true;
    if (reduced) return;
    travelling = true;
    travelFrom = -1;
    travelTo = 0;
    travelStart = time;
    travelSpan = GATHER;
    dwellUntil = time + GATHER + FIRST_DWELL; // set again when the gather ends
  }

  // --- Loop ----------------------------------------------------------------
  let raf = 0;
  function running(): boolean {
    return !destroyed && !lost && !paused && !hidden && onScreen && !reduced && started;
  }

  const tick = (now: number): void => {
    const start = performance.now();
    raf = 0;
    if (!running()) {
      lastFrame = -1;
      watched = 0;
      watchFrom = time + 1;
      return;
    }
    const dt = lastFrame < 0 ? 1 / 60 : Math.min(0.1, (now - lastFrame) / 1000);
    if (lastFrame >= 0) watchdog(now - lastFrame);
    lastFrame = now;
    time = pinned ?? time + dt;
    advance();
    render();
    raf = requestAnimationFrame(tick);
    const slot = statCount % STATS;
    intervals[slot] = dt * 1000;
    scripts[slot] = performance.now() - start;
    statCount++;
  };

  function wake(): void {
    if (raf === 0 && running()) raf = requestAnimationFrame(tick);
  }

  /**
   * Keeps watching the frame rate for as long as the piece runs. When two
   * windows in a row average slower than SLOW_FRAME_MS, it halves the grains
   * drawn, down to MIN_COUNT, with a cross fade. The first seconds after start
   * or after a pause are skipped (loading, not the GPU). It never steps back
   * up during the visit.
   */
  function watchdog(ms: number): void {
    // A long gap is a hidden tab or a stall, not a slow GPU.
    if (ms > 250 || pinned !== null) {
      watched = 0;
      watchFrom = time + 1;
      return;
    }
    if (time < watchFrom || dropFrom > 0) return;
    watch[watched++] = ms;
    if (watched < WATCH_FRAMES) return;
    let sum = 0;
    for (let i = 0; i < WATCH_FRAMES; i++) sum += watch[i]!;
    watched = 0;
    slowWindows = sum / WATCH_FRAMES > SLOW_FRAME_MS ? slowWindows + 1 : 0;
    if (slowWindows >= 2 && drawCount > MIN_COUNT) {
      dropFrom = Math.max(MIN_COUNT, drawCount >> 1);
      watchdogCap = dropFrom;
      dropStart = time;
      slowWindows = 0;
    }
  }

  const drawStill = (): void => {
    // A finished frame: settled on the current picture, spray mid-loop.
    travelling = false;
    const keep = time;
    time = STILL_TIME;
    render();
    time = keep;
  };

  function refresh(): void {
    if (destroyed || lost) return;
    if (reduced) drawStill();
    else if (running()) wake();
    else render();
  }

  // --- Observers -----------------------------------------------------------
  const onResize = (): void => {
    if (destroyed) return;
    view = readView(canvas, options.avoid);
    publish();
    resize();
    const wanted = chooseCounts(view, options.maxParticles);
    const draw = Math.min(wanted.draw, watchdogCap);
    if (wanted.built > builtCount) {
      // A bigger object needs more homes. The frame waits for the new set.
      builtCount = wanted.built;
      drawCount = draw;
      dropFrom = 0;
      requestAll();
    } else if (draw !== drawCount) {
      // Up as well as down: a window made smaller and then larger again gets
      // its grains back, never more than the watchdog allows.
      drawCount = draw;
      dropFrom = 0;
    }
    gain = grainGain(view, drawCount);
    refresh();
  };
  const resizeObserver = new ResizeObserver(onResize);
  resizeObserver.observe(canvas);
  if (options.avoid?.above) resizeObserver.observe(options.avoid.above);
  if (options.avoid?.below) resizeObserver.observe(options.avoid.below);
  // The words move when their font arrives.
  void document.fonts?.ready.then(onResize);

  const intersection = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) onScreen = entry.isIntersecting;
      if (running()) wake();
    },
    { rootMargin: '64px' },
  );
  intersection.observe(canvas);

  const onVisibility = (): void => {
    hidden = document.hidden;
    if (running()) wake();
  };
  document.addEventListener('visibilitychange', onVisibility);

  const onReducedChange = (event: MediaQueryListEvent): void => {
    if (options.reducedMotion !== undefined) return;
    reduced = event.matches;
    pointer.setEnabled(!reduced);
    if (!reduced && started && !travelling) dwellUntil = time + DWELL;
    refresh();
  };
  reducedQuery.addEventListener('change', onReducedChange);

  const onLost = (event: Event): void => {
    event.preventDefault();
    lost = true;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
  };
  const onRestored = (): void => {
    if (destroyed) return;
    try {
      gpu = createGpu(gl, order.length);
    } catch (error) {
      console.error(error);
      return;
    }
    lost = false;
    texCount.fill(0);
    matchCount.clear();
    matchAsked.clear();
    pointerStale = true;
    resize();
    requestAll();
    refresh();
  };
  canvas.addEventListener('webglcontextlost', onLost);
  canvas.addEventListener('webglcontextrestored', onRestored);

  // --- Start ---------------------------------------------------------------
  resize();
  render();
  requestAll();

  const destroy = (): void => {
    if (destroyed) return;
    destroyed = true;
    if (raf) cancelAnimationFrame(raf);
    raf = 0;
    builder.destroy();
    resizeObserver.disconnect();
    intersection.disconnect();
    document.removeEventListener('visibilitychange', onVisibility);
    reducedQuery.removeEventListener('change', onReducedChange);
    canvas.removeEventListener('webglcontextlost', onLost);
    canvas.removeEventListener('webglcontextrestored', onRestored);
    pointer.destroy();
    for (const name of STAGE_PROPERTIES) options.publish?.style.removeProperty(name);
    freeGpu(gl, gpu);
    gpu.textures.fill(null);
    gpu.covers.fill(null);
    gpu.matches.clear();
    homeData.fill(null);
    releaseHomeCaches();
    gl.getExtension('WEBGL_lose_context')?.loseContext();
  };

  const handle: HeroHandle = {
    destroy,
    setPaused(value: boolean) {
      paused = value;
      if (running()) wake();
    },
    get info() {
      return { particles: drawCount, renderer };
    },
  };

  heroDevHooks.set(handle, {
    show(index: number) {
      if (destroyed || index < 0 || index >= order.length) return;
      if (reduced) {
        current = index;
        if (!ready(index)) request(index);
        drawStill();
        return;
      }
      forced = index;
      if (!ready(index)) request(index);
      wake();
    },
    pin(seconds: number | null) {
      pinned = seconds;
      if (seconds !== null) time = seconds;
      refresh();
      if (!running() && started) render();
    },
    travel(from: number, to: number, progress: number) {
      if (destroyed || !ready(from) || !ready(to) || from === to) return false;
      if (!matched(from, to)) {
        pairsWanted.add(pairKey(from, to));
        requestMatches();
        return false;
      }
      forced = to;
      current = from;
      travelling = true;
      travelFrom = from;
      travelTo = to;
      travelSpan = TRAVEL;
      travelStart = time - Math.min(0.999, Math.max(0, progress)) * TRAVEL;
      pinned = time;
      refresh();
      if (!running()) render();
      return true;
    },
    gather(progress: number) {
      if (destroyed || !ready(0)) return false;
      forced = 0;
      current = 0;
      travelling = true;
      travelFrom = -1;
      travelTo = 0;
      travelSpan = GATHER;
      travelStart = time - Math.min(0.999, Math.max(0, progress)) * GATHER;
      pinned = time;
      refresh();
      if (!running()) render();
      return true;
    },
    timings() {
      const count = Math.min(statCount, STATS);
      const first = statCount - count;
      const outIntervals: number[] = [];
      const outScript: number[] = [];
      for (let i = 0; i < count; i++) {
        const slot = (first + i) % STATS;
        outIntervals.push(intervals[slot]!);
        outScript.push(scripts[slot]!);
      }
      return { intervals: outIntervals, script: outScript };
    },
    pictures: order,
    get state() {
      return {
        time,
        picture: travelling ? travelTo : current,
        travelling,
        progress: travelling ? Math.min(1, (time - travelStart) / travelSpan) : 1,
        ready: started,
        particles: drawCount,
        built: order.filter((_, i) => ready(i) && (order.length < 2 || matched(i, (i + 1) % order.length))).length,
        frames: statCount,
        shown: order.map((_, i) => Math.round(drawCount * (keepShare[i] ?? 1))),
        pushing,
        srgbBuffer: direct,
        stage: { ...view },
      };
    },
  });

  return handle;
}

/**
 * Still fallback for browsers without WebGL2: the sphere, drawn once with
 * Canvas 2D in the same grains, brightness and stage as the live piece.
 * Returns false if no 2D context is available.
 */
export function drawFallback(canvas: HTMLCanvasElement, options: Pick<HeroOptions, 'avoid'> = {}): boolean {
  const context = canvas.getContext('2d', { alpha: false });
  if (!context) return false;
  const view = readView(canvas, options.avoid);
  const width = Math.max(1, Math.round(view.width * view.dpr));
  const height = Math.max(1, Math.round(view.height * view.dpr));
  canvas.width = width;
  canvas.height = height;
  const { built, draw: count } = chooseCounts(view);
  const homes = sampleHomes(evaluatePicture('sphere', GRID), built, seedFor('sphere')).data;
  const light = new Float32Array(width * height);
  const gain = grainGain(view, count);
  const half = (view.grain + 1) / 2;
  for (let i = 0; i < count; i++) {
    const tone = unpackHome(homes[i * 4 + 3]!).tone;
    const x = view.cx + homes[i * 4]! * view.unit;
    const y = view.cy - homes[i * 4 + 1]! * view.unit;
    const inside = Math.min(x - view.left, view.right - x, y - view.top, view.bottom - y) - half / view.dpr;
    const fade = Math.min(1, Math.max(0, inside / 24));
    const value = gain * fade * fade * (3 - 2 * fade) * (DIM + (1 - DIM) * tone);
    if (value <= 0) continue;
    // The same grain as the shader, at its exact place.
    const px = x * view.dpr;
    const py = y * view.dpr;
    for (let row = Math.ceil(py - half - 0.5); row < py + half - 0.5; row++) {
      if (row < 0 || row >= height) continue;
      const ty = Math.min(1, half - Math.abs(row + 0.5 - py));
      for (let col = Math.ceil(px - half - 0.5); col < px + half - 0.5; col++) {
        if (col < 0 || col >= width) continue;
        const src = Math.min(1, ty * Math.min(1, half - Math.abs(col + 0.5 - px)) * value);
        const index = row * width + col;
        light[index] = src + light[index]! * (1 - src);
      }
    }
  }
  const encode = (c: number): number => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055) * 255;
  const image = context.createImageData(width, height);
  const data = image.data;
  for (let p = 0; p < width * height; p++) {
    for (let c = 0; c < 3; c++) data[p * 4 + c] = encode(GROUND[c]! + light[p]! * (LIT[c]! - GROUND[c]!));
    data[p * 4 + 3] = 255;
  }
  context.putImageData(image, 0, 0);
  releaseHomeCaches();
  return true;
}

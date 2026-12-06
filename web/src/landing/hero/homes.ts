/**
 * Turns a picture field into grain homes. Brighter cells get more grains:
 * the cells are visited along a Hilbert curve and the grains are dealt by
 * systematic sampling, which spreads them evenly with no clumps and no grid.
 * Because every picture is dealt along the same curve, grain k of one picture
 * and grain k of the next lie in the same part of the curve, so a travel
 * between pictures moves most grains a short way.
 *
 * Output per grain, packed as RGBA floats: x, y, z (picture units) and w,
 * which packs three things (see packHome): the grain's tone (how bright it
 * is, 0 to 1, always the same white), plus 2 for a mist grain (mist
 * breathes), plus 4 times its hold level (how firmly it stays home when dust
 * lifts, 0 to HOLD_LEVELS). The k-th grain along the curve is stored at
 * slot bitreverse(k), so the first n slots, for any n, are spread evenly over
 * the picture: drawing fewer grains thins the picture without holes.
 */
import type { Field } from './pictures';

/** Steps of a grain's hold, packed in w (the shader divides by the same number). */
export const HOLD_LEVELS = 255;

/** w of a home: tone, plus 2 for mist, plus 4 times the hold level. */
export function packHome(tone: number, mist: boolean, hold: number): number {
  const level = Math.round(Math.min(1, Math.max(0, hold)) * HOLD_LEVELS);
  return Math.min(1, Math.max(0, tone)) + (mist ? 2 : 0) + 4 * level;
}

/** The parts of a packed w, as the shader reads them. */
export function unpackHome(w: number): { tone: number; mist: boolean; hold: number } {
  const level = Math.floor(w / 4);
  const rest = w - 4 * level;
  const mist = rest >= 1.5;
  return { tone: mist ? rest - 2 : rest, mist, hold: level / HOLD_LEVELS };
}

const hilbertCache = new Map<number, Uint32Array>();

/** Cell index (row * size + col) for each step of the Hilbert curve. */
function hilbertOrder(size: number): Uint32Array {
  const cached = hilbertCache.get(size);
  if (cached) return cached;
  const total = size * size;
  const order = new Uint32Array(total);
  for (let d = 0; d < total; d++) {
    let rx: number;
    let ry: number;
    let t = d;
    let x = 0;
    let y = 0;
    for (let s = 1; s < size; s *= 2) {
      rx = 1 & (t >> 1);
      ry = 1 & (t ^ rx);
      if (ry === 0) {
        if (rx === 1) {
          x = s - 1 - x;
          y = s - 1 - y;
        }
        const swap = x;
        x = y;
        y = swap;
      }
      x += s * rx;
      y += s * ry;
      t >>= 2;
    }
    order[d] = y * size + x;
  }
  hilbertCache.set(size, order);
  return order;
}

/** Drops the cached curve orders (they are a few MB). */
export function releaseHomeCaches(): void {
  hilbertCache.clear();
}

/** Small seeded generator (mulberry32). */
export function seeded(seed: number): () => number {
  let state = seed | 0;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export interface Homes {
  /** x, y, z, w per grain (w packs tone, mist and hold, see packHome). */
  readonly data: Float32Array;
  /** Sum of the weights: how much lit area the picture has. */
  readonly area: number;
}

/** Tone of a mist grain: dim, the same for all, so the mist is even. */
const MIST_TONE = 0.15;

/**
 * Weight of a cell: covered cells get grains by how lit they are, so a dim
 * area has fewer grains, with a floor so the dark side still reads, plus
 * extra along edges so outlines stay crisp, plus the mist.
 */
function weightOf(field: Field, index: number, col: number, row: number): { body: number; mist: number } {
  const { size, cover, tone, dust } = field;
  const lum = (i: number): number => cover[i]! * (0.3 + tone[i]!);
  const here = lum(index);
  const right = col + 1 < size ? lum(index + 1) : here;
  const left = col > 0 ? lum(index - 1) : here;
  const below = row + 1 < size ? lum(index + size) : here;
  const above = row > 0 ? lum(index - size) : here;
  const edge = Math.min(1, 1.4 * Math.max(Math.abs(right - left), Math.abs(below - above)));
  const c = cover[index]!;
  const t = tone[index]!;
  const body = c > 0 || edge > 0 ? c * (0.1 + 0.9 * Math.pow(t, 1.6)) + 0.4 * edge * (0.15 + t) : 0;
  return { body, mist: dust[index]! };
}

/** k with its lowest `bits` bits in reverse order. */
function reverseBits(k: number, bits: number): number {
  let out = 0;
  for (let i = 0; i < bits; i++) out = (out << 1) | ((k >>> i) & 1);
  return out;
}

/** `count` must be a power of two. */
export function sampleHomes(field: Field, count: number, seed: number): Homes {
  const { size, tone, z, hold } = field;
  const cells = size * size;
  const body = new Float32Array(cells);
  const mist = new Float32Array(cells);
  let total = 0;
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      const index = row * size + col;
      const w = weightOf(field, index, col, row);
      body[index] = w.body;
      mist[index] = w.mist;
      total += w.body + w.mist;
    }
  }

  const homes = new Float32Array(count * 4);
  const area = total / cells;
  if (total <= 0) return { data: homes, area };
  const random = seeded(seed);
  const order = hilbertOrder(size);
  const step = total / count;
  let next = random() * step;
  let running = 0;
  let placed = 0;
  const cellSize = 2 / size;
  const bits = Math.round(Math.log2(count));
  const along = new Float32Array(count * 4);
  for (let d = 0; d < cells && placed < count; d++) {
    const index = order[d]!;
    const w = body[index]! + mist[index]!;
    if (w <= 0) continue;
    running += w;
    while (running > next && placed < count) {
      const col = index % size;
      const row = (index - col) / size;
      const o = placed * 4;
      // A little past the cell, so the curve's path never shows.
      along[o] = -1 + (col - 0.4 + 1.8 * random()) * cellSize;
      along[o + 1] = 1 - (row - 0.4 + 1.8 * random()) * cellSize;
      along[o + 2] = z[index]! + (random() - 0.5) * 0.01;
      const isMist = random() * w < mist[index]!;
      along[o + 3] = packHome(isMist ? MIST_TONE : tone[index]!, isMist, hold[index]!);
      placed++;
      next += step;
    }
  }
  // Rounding can leave the last grain or two unplaced: put them on placed ones.
  for (let k = placed; k < count; k++) {
    const from = Math.floor(random() * Math.max(1, placed)) * 4;
    along.copyWithin(k * 4, from, from + 4);
  }
  for (let k = 0; k < count; k++) homes.set(along.subarray(k * 4, k * 4 + 4), reverseBits(k, bits) * 4);
  return { data: homes, area };
}

/** Side of a picture's cover map, in cells (see coverMap). */
export const COVER_SIZE = 64;

/**
 * Where a picture lies, from its homes: a COVER_SIZE x COVER_SIZE map over
 * the square from -1 to +1, row 0 at the bottom (y = -1), so a texture
 * coordinate is (x, y) / 2 + 0.5. Each cell is 0 well outside the picture
 * and 255 well inside it, with a soft ramp about a tenth of a unit wide
 * across its edge. Mist does not count. Travels use it to tell which grains
 * leave a place the next picture does not fill, and which land where the
 * last one was not (see shaders.ts), and the soft ramp keeps that from
 * drawing either picture's outline.
 */
export function coverMap(data: Float32Array, count: number): Uint8Array {
  const size = COVER_SIZE;
  const cells = size * size;
  const density = new Float32Array(cells);
  for (let k = 0; k < count; k++) {
    if (unpackHome(data[k * 4 + 3]!).mist) continue;
    const col = Math.floor(((data[k * 4]! + 1) / 2) * size);
    const row = Math.floor(((data[k * 4 + 1]! + 1) / 2) * size);
    if (col >= 0 && col < size && row >= 0 && row < size) density[row * size + col]!++;
  }
  // Inside where a cell holds a fair share of the mean of the cells with
  // grains, so a dim part of a picture (fewer grains) still counts.
  let total = 0;
  let filled = 0;
  for (const value of density) {
    if (value > 0) {
      total += value;
      filled++;
    }
  }
  const floor = filled > 0 ? (0.1 * total) / filled : 1;
  let mask = new Float32Array(cells);
  for (let i = 0; i < cells; i++) mask[i] = density[i]! >= floor ? 1 : 0;
  // A Gaussian blur of the mask, sigma 2 cells, one axis at a time.
  const reach = 5;
  const raw = Array.from({ length: 2 * reach + 1 }, (_, i) => Math.exp(-((i - reach) ** 2) / 8));
  const norm = raw.reduce((sum, w) => sum + w, 0);
  const weights = raw.map((w) => w / norm);
  for (let axis = 0; axis < 2; axis++) {
    const out = new Float32Array(cells);
    for (let row = 0; row < size; row++) {
      for (let col = 0; col < size; col++) {
        let sum = 0;
        for (let t = -reach; t <= reach; t++) {
          const c = axis === 0 ? col + t : col;
          const r = axis === 0 ? row : row + t;
          if (c >= 0 && c < size && r >= 0 && r < size) sum += weights[t + reach]! * mask[r * size + c]!;
        }
        out[row * size + col] = sum;
      }
    }
    mask = out;
  }
  // Full a little inside the edge, so a thin part (the ring's tube) counts as inside too.
  const cover = new Uint8Array(cells);
  for (let i = 0; i < cells; i++) cover[i] = Math.round(255 * Math.min(1, Math.max(0, mask[i]! / 0.8)));
  return cover;
}

/**
 * Pairs the grain homes of two pictures one to one, so that a travel from one
 * picture to the next moves every grain a short way and neighbouring grains
 * move nearly alike: the old picture flows into the new one as one smooth
 * field, with no streams, clumps or straight seams.
 *
 * Every picture has the same number of homes (see homes.ts). The homes of
 * both are split in half at the median along x, each half at its median
 * along y, and so on down to single homes, the same way in both pictures,
 * and the halves are paired in order. That is close to the shortest overall
 * motion but leaves seams along the lines of the splits, so a few passes of
 * swaps follow: two grains near each other in the old picture trade their
 * new homes whenever that shortens their two trips together, which smooths
 * the seams away. Where the new picture has a gap the old one did not (the
 * two parts of the symbol), the old picture parts along one soft curve.
 * Pure and deterministic, so a worker can run it: about half a second for
 * 2^16 grains on a laptop.
 */

/** Passes of swaps after the split, the first WIDE of them between grains a little farther apart. */
const PASSES = 12;
const WIDE = 4;
/** Partners tried per grain and pass. */
const TRIES = 4;
/** Cells per side of the grid used to find a grain's neighbours. */
const GRID = 128;

/** Orders idx[lo, hi) partly so that idx[k] holds the k-th smallest key, smaller keys before it. */
function select(idx: Uint32Array, key: Float32Array, lo: number, hi: number, k: number): void {
  let left = lo;
  let right = hi - 1;
  while (right > left) {
    const pivot = key[idx[(left + right) >> 1]!]!;
    let i = left;
    let j = right;
    while (i <= j) {
      while (key[idx[i]!]! < pivot) i++;
      while (key[idx[j]!]! > pivot) j--;
      if (i <= j) {
        const swap = idx[i]!;
        idx[i] = idx[j]!;
        idx[j] = swap;
        i++;
        j--;
      }
    }
    if (k <= j) right = j;
    else if (k >= i) left = i;
    else break;
  }
}

/**
 * For homes `from` and `to` (x, y, z, w per grain, `count` of each, a power
 * of two), the home in `to` that grain i of `from` goes to: a permutation
 * of 0 to count - 1.
 */
export function matchHomes(from: Float32Array, to: Float32Array, count: number): Uint32Array {
  const ax = new Float32Array(count);
  const ay = new Float32Array(count);
  const bx = new Float32Array(count);
  const by = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    ax[i] = from[i * 4]!;
    ay[i] = from[i * 4 + 1]!;
    bx[i] = to[i * 4]!;
    by[i] = to[i * 4 + 1]!;
  }
  const match = new Uint32Array(count);
  const ia = new Uint32Array(count);
  const ib = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    ia[i] = i;
    ib[i] = i;
  }
  // Ranges still to split: start, end and depth, three numbers each.
  const stack: number[] = [0, count, 0];
  while (stack.length > 0) {
    const depth = stack.pop()!;
    const hi = stack.pop()!;
    const lo = stack.pop()!;
    if (hi - lo === 1) {
      match[ia[lo]!] = ib[lo]!;
      continue;
    }
    const mid = lo + ((hi - lo) >> 1);
    const alongX = (depth & 1) === 0;
    select(ia, alongX ? ax : ay, lo, hi, mid);
    select(ib, alongX ? bx : by, lo, hi, mid);
    stack.push(lo, mid, depth + 1, mid, hi, depth + 1);
  }

  // Grains of `from` by grid cell, to find each one's neighbours.
  const cellOf = new Uint32Array(count);
  const starts = new Uint32Array(GRID * GRID + 1);
  for (let i = 0; i < count; i++) {
    const col = Math.min(GRID - 1, Math.max(0, Math.floor(((ax[i]! + 1) / 2) * GRID)));
    const row = Math.min(GRID - 1, Math.max(0, Math.floor(((ay[i]! + 1) / 2) * GRID)));
    cellOf[i] = row * GRID + col;
    starts[cellOf[i]! + 1]!++;
  }
  for (let c = 0; c < GRID * GRID; c++) starts[c + 1]! += starts[c]!;
  const byCell = new Uint32Array(count);
  const fill = starts.slice(0, GRID * GRID);
  for (let i = 0; i < count; i++) byCell[fill[cellOf[i]!]!++] = i;

  // Two grains i and j trade new homes when (a_i - a_j) . (b_i - b_j) < 0:
  // the sum of their squared trips is then shorter.
  let seed = 0x9e3779b9;
  for (let pass = 0; pass < PASSES; pass++) {
    for (let k = 0; k < count; k++) {
      const i = byCell[k]!;
      const cell = cellOf[i]!;
      const col = cell % GRID;
      const row = (cell - col) / GRID;
      for (let t = 0; t < TRIES; t++) {
        seed ^= seed << 13;
        seed ^= seed >>> 17;
        seed ^= seed << 5;
        const r = seed >>> 0;
        const reach = pass < WIDE ? 3 : 1;
        const nc = col + ((r % (2 * reach + 1)) - reach);
        const nr = row + (((r >>> 3) % (2 * reach + 1)) - reach);
        if (nc < 0 || nr < 0 || nc >= GRID || nr >= GRID) continue;
        const other = nr * GRID + nc;
        const size = starts[other + 1]! - starts[other]!;
        if (size === 0) continue;
        const j = byCell[starts[other]! + ((r >>> 6) % size)]!;
        if (j === i) continue;
        const mi = match[i]!;
        const mj = match[j]!;
        if ((ax[i]! - ax[j]!) * (bx[mi]! - bx[mj]!) + (ay[i]! - ay[j]!) * (by[mi]! - by[mj]!) < 0) {
          match[i] = mj;
          match[j] = mi;
        }
      }
    }
  }
  return match;
}

/**
 * Pointer samples for the grain stir. Listens on window (passive) and never
 * captures, prevents or blocks anything: the canvas itself ignores pointer
 * events. Touch is ignored, because on a phone a touch is a scroll.
 *
 * Each sample is a short piece of the pointer's path, so a fast stroke
 * stirs a continuous band instead of a row of beads, and few samples cover
 * a long stroke. A piece is two straight halves that meet at its bend, the
 * point of the path with the longest way from the piece's start to it and
 * on to its end, so a fast curve or circle stays round instead of being cut
 * short by straight chords, and a stroke that turns back within a piece
 * bends where it turned. A piece stirs by how fast the pointer travelled
 * along its path, not by the line between its ends, so turning back never
 * drops the stir for a moment.
 *
 * The newest piece is open: every move carries its end to the pointer, so
 * the stir keeps up with the pointer and nothing of a stroke is lost when
 * the pointer stops or leaves. Once a piece spans MIN_GAP it is closed and
 * the next one starts at its end. Pieces are therefore at least MIN_GAP
 * apart, so by the time the ring is full its oldest piece has settled
 * (under RECYCLE of its stir): it is reused for the newest.
 *
 * A piece records when the pointer was at its start and at its end. The
 * shader works out when the pointer passed the middle of each half, and the
 * stir of that half rises over RISE s from then and settles back over
 * SETTLE s, both with a smooth start and end and no overshoot. So the
 * grains start to swirl just behind the pointer and ease home in the order
 * it passed them, and an open piece that grows never moves the grains it
 * reaches all at once. Only the columns of the texture that changed are
 * handed to the GPU. Samples live in a fixed pool: moving the pointer and
 * drawing a frame allocate nothing.
 */

/** Most samples alive at once (the shader visits them only while one is live). */
export const POINTER_SAMPLES = 12;
/** Rows of the pointer texture, POINTER_SAMPLES texels (RGBA, float) each (see PointerField.fill). */
export const POINTER_ROWS = 3;

const SLOW = 30; // CSS px per second, at or below this a move stirs nothing
const MIN_SPEED = 90; // CSS px per second, from here a move stirs at least MIN_STRENGTH
const FULL_SPEED = 900; // CSS px per second, above this the stir stops growing
export const MIN_STRENGTH = 0.8; // a slow pass stirs almost as much as a fast one
const MIN_GAP = 150; // ms a piece spans before it closes, so a whole sample life of motion fits in the pool
export const RISE = 0.24; // s
export const SETTLE = 1.4; // s
export const LIFE = RISE + SETTLE; // s
const RECYCLE = 0.03; // a full ring reuses its oldest sample once its stir is under this share
const TRAIL = 32; // path points kept for the piece being drawn, to find the bend
const BEND_MIN = 2; // CSS px, a path this much longer than the line between its ends bends fully

const smooth = (t: number): number => (t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t));

/** Stir over a sample's life: 0, up to 1 at RISE, back to 0 at LIFE. */
export const envelope = (age: number): number => smooth(age / RISE) * (1 - smooth((age - RISE) / SETTLE));

export interface PointerField {
  /** Samples still stirring at this clock, 0 when every grain is home. Drops the settled ones. */
  live(nowMs: number): number;
  /**
   * Writes the slots that changed since the last call into `texels`
   * (POINTER_ROWS rows of POINTER_SAMPLES RGBA texels, one column per slot)
   * and returns them as a bit mask, bit j for slot j (0 when none changed).
   * Row 0: the ends of the piece of path, x0, y0, x1, y1 (CSS px). Row 1: its
   * bend x, y (CSS px), and the direction of motion from start to end. Row
   * 2: its strength (0 to 1, 0 for an empty slot), when the pointer was at
   * its start (s on the piece's clock), the full stir `push` (CSS px), and
   * when the pointer was at its end (s).
   */
  fill(texels: Float32Array, push: number): number;
  /**
   * The whole object's lean and turn at this clock, written into `out`: the
   * lean x and y (CSS px) along the motion of the live samples, and the turn
   * (radians, clockwise on screen) a stroke past the centre gives it, as a
   * hand brushing past turns a ball. The object's centre is cx, cy and its
   * radius r (CSS px). Strokes near it count most, a stroke about one radius
   * long through the middle gives about two thirds of `lean` (CSS px), one
   * past the middle a share of `turn` (CSS px at the rim), and no stroke
   * gives more than the whole. Each piece rises and settles with envelope(),
   * so both are 0 once every grain is home.
   */
  lean(nowMs: number, cx: number, cy: number, r: number, lean: number, turn: number, out: Float32Array): void;
  setEnabled(enabled: boolean): void;
  destroy(): void;
}

// Fields of one sample in the pool.
const X0 = 0;
const Y0 = 1;
const X1 = 2;
const Y1 = 3;
const DX = 4;
const DY = 5;
const STRENGTH = 6;
const BORN = 7; // ms, the pointer at the start
const BEND_X = 8;
const BEND_Y = 9;
const END = 10; // ms, the pointer at the end
const FIELDS = 11;

const ALL = (1 << POINTER_SAMPLES) - 1;

/** Strength of a piece from its speed in CSS px per second. */
const strengthOf = (speed: number): number =>
  smooth((speed - SLOW) / (MIN_SPEED - SLOW)) * Math.min(1, Math.max(MIN_STRENGTH, speed / FULL_SPEED));

export function createPointerField(
  canvas: HTMLCanvasElement,
  clock: () => number,
  onActivity: () => void,
): PointerField {
  // A ring of samples, oldest at `head`.
  const pool = new Float64Array(POINTER_SAMPLES * FIELDS);
  let head = 0;
  let size = 0;
  let enabled = true;
  let dirty = ALL; // slots that differ from what fill() last wrote
  let rect: DOMRect | null = null;
  let anchorX = 0; // start of the piece being drawn
  let anchorY = 0;
  let anchorT = -1;
  let lastT = -1;
  let open = -1; // pool slot of the open piece, -1 when none
  // Path points since the start of the piece being drawn.
  const trail = new Float64Array(TRAIL * 2);
  let trailCount = 0;
  let travelled = 0; // CSS px along the path since the start of the piece being drawn
  let lastX = 0; // the pointer at the last move
  let lastY = 0;

  const slotIndex = (k: number): number => (head + k) % POINTER_SAMPLES;

  const invalidate = (): void => {
    rect = null;
  };

  /** Starts the next piece at (x, y), at time t. */
  const restart = (x: number, y: number, t: number): void => {
    anchorX = x;
    anchorY = y;
    anchorT = t;
    trailCount = 0;
    travelled = 0;
    lastX = x;
    lastY = y;
    open = -1;
  };

  /** A slot for a new piece, or -1 when the ring is full of pieces still stirring. */
  const take = (now: number): number => {
    // A full ring reuses its oldest sample once that one has all but settled.
    if (size >= POINTER_SAMPLES && envelope((now - pool[slotIndex(0) * FIELDS + END]!) / 1000) < RECYCLE) {
      head = (head + 1) % POINTER_SAMPLES;
      size--;
    }
    if (size >= POINTER_SAMPLES) return -1;
    const index = slotIndex(size);
    size++;
    return index;
  };

  const onMove = (event: PointerEvent): void => {
    if (!enabled || event.pointerType === 'touch') return;
    const now = clock();
    if (!rect) rect = canvas.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;
    const outside = Math.max(-x, x - rect.width, -y, y - rect.height);
    const gap = now - lastT;
    // A pause or a jump starts a fresh stroke.
    if (lastT < 0 || gap > 200 || outside > 150) {
      lastT = now;
      restart(x, y, now);
      return;
    }
    lastT = now;
    if (outside >= 120) {
      // Far past the canvas: the piece being drawn ends where it was.
      restart(x, y, now);
      return;
    }
    if (trailCount < TRAIL) {
      trail[trailCount * 2] = x;
      trail[trailCount * 2 + 1] = y;
      trailCount++;
    }
    travelled += Math.hypot(x - lastX, y - lastY);
    lastX = x;
    lastY = y;
    const sx = x - anchorX;
    const sy = y - anchorY;
    const length = Math.hypot(sx, sy);
    const span = Math.max(1, now - anchorT);
    // By the way travelled, not the line between the ends, so a stroke that
    // turns back within a piece keeps its stir.
    const strength = strengthOf(travelled / (span / 1000));
    if (open < 0 && strength > 0) open = take(now);
    if (open >= 0) {
      // The open piece now ends at the pointer.
      const o = open * FIELDS;
      pool[o + X0] = anchorX;
      pool[o + Y0] = anchorY;
      pool[o + X1] = x;
      pool[o + Y1] = y;
      pool[o + DX] = length > 1e-6 ? sx / length : 0;
      pool[o + DY] = length > 1e-6 ? sy / length : 0;
      pool[o + STRENGTH] = strength;
      pool[o + BORN] = anchorT;
      pool[o + END] = now;
      // The bend: the path point with the longest way from the start to it
      // and on to the end, so it stays on the path also where the stroke
      // turned back. While that way is less than BEND_MIN longer than the
      // line between the ends (a path about straight), the bend eases
      // toward the middle of that line, so it never jumps.
      const midX = (anchorX + x) / 2;
      const midY = (anchorY + y) / 2;
      let bendX = midX;
      let bendY = midY;
      let longest = length;
      for (let k = 0; k < trailCount; k++) {
        const px = trail[k * 2]!;
        const py = trail[k * 2 + 1]!;
        const way = Math.hypot(px - anchorX, py - anchorY) + Math.hypot(x - px, y - py);
        if (way > longest) {
          longest = way;
          bendX = px;
          bendY = py;
        }
      }
      const bent = smooth((longest - length) / BEND_MIN);
      pool[o + BEND_X] = midX + bent * (bendX - midX);
      pool[o + BEND_Y] = midY + bent * (bendY - midY);
      dirty |= 1 << open;
      if (strength > 0) onActivity();
    }
    // Close the piece once it spans MIN_GAP: the next one starts here. With
    // the ring full (only if pieces came faster than MIN_GAP allows) this bit
    // of motion adds nothing. A long chord across the cloud would be worse.
    if (now - anchorT >= MIN_GAP) restart(x, y, now);
  };

  window.addEventListener('pointermove', onMove, { passive: true });
  window.addEventListener('scroll', invalidate, { passive: true });
  window.addEventListener('resize', invalidate, { passive: true });

  return {
    live(nowMs) {
      // Drop samples that have settled all along their path.
      while (size > 0 && nowMs - pool[slotIndex(0) * FIELDS + END]! > LIFE * 1000) {
        const index = slotIndex(0);
        if (index === open) open = -1;
        head = (head + 1) % POINTER_SAMPLES;
        size--;
      }
      let live = 0;
      for (let k = 0; k < size; k++) {
        const o = slotIndex(k) * FIELDS;
        if (pool[o + STRENGTH]! > 0 && nowMs - pool[o + END]! < LIFE * 1000) live++;
      }
      return live;
    },
    fill(texels, push) {
      const changed = dirty;
      if (changed === 0) return 0;
      dirty = 0;
      for (let j = 0; j < POINTER_SAMPLES; j++) {
        if ((changed & (1 << j)) === 0) continue;
        const o = j * FIELDS;
        // Slot j holds a sample when it lies in the ring from head on.
        const used = (j - head + POINTER_SAMPLES) % POINTER_SAMPLES < size;
        const path = j * 4;
        const bend = (POINTER_SAMPLES + j) * 4;
        const made = (2 * POINTER_SAMPLES + j) * 4;
        texels[path] = pool[o + X0]!;
        texels[path + 1] = pool[o + Y0]!;
        texels[path + 2] = pool[o + X1]!;
        texels[path + 3] = pool[o + Y1]!;
        texels[bend] = pool[o + BEND_X]!;
        texels[bend + 1] = pool[o + BEND_Y]!;
        texels[bend + 2] = pool[o + DX]!;
        texels[bend + 3] = pool[o + DY]!;
        texels[made] = used ? pool[o + STRENGTH]! : 0;
        texels[made + 1] = pool[o + BORN]! / 1000;
        texels[made + 2] = push;
        texels[made + 3] = pool[o + END]! / 1000;
      }
      return changed;
    },
    lean(nowMs, cx, cy, r, lean, turn, out) {
      let x = 0;
      let y = 0;
      let spin = 0;
      const reach = 2 * (1.5 * r) * (1.5 * r);
      for (let k = 0; k < size; k++) {
        const o = slotIndex(k) * FIELDS;
        const strength = pool[o + STRENGTH]!;
        if (strength <= 0) continue;
        const e = envelope((nowMs - 0.5 * (pool[o + BORN]! + pool[o + END]!)) / 1000);
        if (e <= 0) continue;
        const ox = pool[o + BEND_X]! - cx;
        const oy = pool[o + BEND_Y]! - cy;
        const length = Math.hypot(pool[o + X1]! - pool[o + X0]!, pool[o + Y1]! - pool[o + Y0]!);
        const w = (strength * e * Math.exp(-(ox * ox + oy * oy) / reach) * length) / r;
        x += w * pool[o + DX]!;
        y += w * pool[o + DY]!;
        spin += (w * (ox * pool[o + DY]! - oy * pool[o + DX]!)) / r;
      }
      // Soft saturation: about linear for a short stroke, never past the whole.
      const sway = lean / Math.sqrt(1 + x * x + y * y);
      out[0] = x * sway;
      out[1] = y * sway;
      out[2] = (turn / r) * (spin / Math.sqrt(1 + spin * spin));
    },
    setEnabled(value) {
      enabled = value;
      if (!value) {
        size = 0;
        open = -1;
        lastT = -1;
        dirty = ALL;
      }
    },
    destroy() {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('scroll', invalidate);
      window.removeEventListener('resize', invalidate);
      size = 0;
      open = -1;
    },
  };
}

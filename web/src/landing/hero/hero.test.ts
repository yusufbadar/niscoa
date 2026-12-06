import { describe, expect, it } from 'vitest';
import { COVER_SIZE, coverMap, HOLD_LEVELS, packHome, sampleHomes, unpackHome } from './homes';
import { SPHERE_AREA } from './index';
import { CLEAR, EXTENT, FADE, stageFor } from './layout';
import { matchHomes } from './match';
import { BOX, DEFAULT_ORDER, evaluatePicture, LOOKS, PICTURE_KINDS, THIRD_PICTURES, WIND } from './pictures';
import { createPointerField, envelope, LIFE, MIN_STRENGTH, POINTER_ROWS, POINTER_SAMPLES } from './pointer';
import { VERTEX_SHADER } from './shaders';

describe('hero layout', () => {
  // Canvas sizes and the lines measured on the landing page at the viewports the brief names.
  const cases = [
    { width: 360, height: 515, top: 0, bottom: 515, unitShare: 0.42 },
    { width: 390, height: 535, top: 0, bottom: 535, unitShare: 0.42 },
    { width: 768, height: 600, top: 0, bottom: 600, unitShare: 0.36 },
    { width: 1024, height: 545, top: 0, bottom: 545, unitShare: 0.36 },
    { width: 1280, height: 400, top: 0, bottom: 400, unitShare: 0.36 },
    { width: 1440, height: 290, top: 0, bottom: 290, unitShare: 0.36 },
    { width: 1440, height: 605, top: 0, bottom: 605, unitShare: 0.36 },
    { width: 2560, height: 750, top: 0, bottom: 750, unitShare: 0.36 },
  ];

  it('keeps the held object inside the fully visible part of the stage', () => {
    for (const input of cases) {
      const stage = stageFor({ ...input, place: 0.5 });
      expect(stage.top).toBe(input.top + CLEAR);
      expect(stage.bottom).toBe(input.bottom - CLEAR);
      expect(stage.left).toBe(CLEAR);
      expect(stage.right).toBe(input.width - CLEAR);
      expect(stage.cy - EXTENT.up * stage.unit).toBeGreaterThanOrEqual(stage.top + FADE - 1e-6);
      expect(stage.cy + EXTENT.down * stage.unit).toBeLessThanOrEqual(stage.bottom - FADE + 1e-6);
      expect(stage.cx - EXTENT.left * stage.unit).toBeGreaterThanOrEqual(stage.left + FADE - 1e-6);
      expect(stage.cx + EXTENT.right * stage.unit).toBeLessThanOrEqual(stage.right - FADE + 1e-6);
    }
  });

  it('uses the unit share when there is room and shrinks the object in a short stage', () => {
    const roomy = stageFor({ width: 1440, height: 605, top: 0, bottom: 605, unitShare: 0.36, place: 0.5 });
    expect(roomy.unit).toBeCloseTo(0.36 * 605, 6);
    const short = stageFor({ width: 1440, height: 220, top: 0, bottom: 220, unitShare: 0.36, place: 0.5 });
    expect(short.unit).toBeLessThan(0.36 * 220);
    expect(short.unit).toBeGreaterThan(0);
  });

  it('gives a phone the full unit share of its width', () => {
    for (const width of [360, 390]) {
      const stage = stageFor({ width, height: 535, top: 0, bottom: 535, unitShare: 0.42, place: 0.55 });
      expect(stage.unit).toBeCloseTo(0.42 * width, 6);
      expect(stage.cx).toBe(width / 2);
    }
  });

  it('never gives a negative size when the lines leave no room', () => {
    const stage = stageFor({ width: 300, height: 80, top: 30, bottom: 60, unitShare: 0.36, place: 0.5 });
    expect(stage.unit).toBe(0);
    expect(stage.bottom).toBeGreaterThanOrEqual(stage.top);
  });
});

describe('hero pictures', () => {
  it('keeps SPHERE_AREA equal to the sphere it stands for', () => {
    const area = sampleHomes(evaluatePicture('sphere', 512), 1 << 12, 1).area;
    expect(Math.abs(area / SPHERE_AREA - 1)).toBeLessThan(0.01);
  });

  it('keeps every grain of every picture inside the shared box', () => {
    for (const kind of PICTURE_KINDS) {
      const field = evaluatePicture(kind, 128);
      const homes = sampleHomes(field, 1 << 12, 3).data;
      for (let i = 0; i < homes.length; i += 4) {
        // Homes are jittered by under one cell of the 128 grid past their cell.
        const slack = 2 / 128;
        expect(Math.abs(homes[i]!), kind).toBeLessThanOrEqual(BOX + 0.04 + slack);
        expect(Math.abs(homes[i + 1]!), kind).toBeLessThanOrEqual(BOX + 0.04 + slack);
        expect(Number.isFinite(homes[i + 2]!), kind).toBe(true);
        const { tone, hold } = unpackHome(homes[i + 3]!);
        expect(tone, kind).toBeGreaterThanOrEqual(0);
        expect(tone, kind).toBeLessThanOrEqual(1);
        expect(hold, kind).toBeGreaterThanOrEqual(0);
        expect(hold, kind).toBeLessThanOrEqual(1);
      }
    }
    // Five pictures sampled in full: slow on a busy machine.
  }, 60_000);

  it('loops through the sphere, the symbol, the ring and the ribbon, and gives every picture a look', () => {
    expect(THIRD_PICTURES).toEqual(['ring', 'ribbon', 'plume']);
    expect(DEFAULT_ORDER).toEqual(['sphere', 'symbol', 'ring', 'ribbon']);
    for (const kind of PICTURE_KINDS) {
      const look = LOOKS[kind];
      expect(look, kind).toBeDefined();
      for (const share of [look.spray, look.push, look.rim, look.breath]) {
        expect(share, kind).toBeGreaterThanOrEqual(0);
        expect(share, kind).toBeLessThanOrEqual(1);
      }
    }
  });

  it('leaves the middle of the ring empty', () => {
    const homes = sampleHomes(evaluatePicture('ring', 128), 1 << 12, 3).data;
    let middle = 0;
    // The hole is about 0.28 across its short side: nothing within 0.2 of the centre.
    for (let i = 0; i < homes.length; i += 4) if (Math.hypot(homes[i]!, homes[i + 1]!) < 0.2) middle++;
    expect(middle).toBe(0);
  });

  it('lights the ring as a round tube, brighter at its windward end', () => {
    const field = evaluatePicture('ring', 128);
    const tones: number[] = [];
    for (let i = 0; i < field.cover.length; i++) if (field.cover[i]! > 0.5) tones.push(field.tone[i]!);
    tones.sort((a, b) => a - b);
    // A wide spread of light round the tube: a dim underside and a lit side.
    expect(tones[Math.floor(tones.length * 0.1)]!).toBeLessThan(0.15);
    expect(tones[Math.floor(tones.length * 0.9)]!).toBeGreaterThan(0.6);
    // More grains at the end the light and the wind come from than at the other.
    const homes = sampleHomes(field, 1 << 12, 3).data;
    let windward = 0;
    let leeward = 0;
    for (let i = 0; i < homes.length; i += 4) {
      const along = homes[i]! * WIND[0] + homes[i + 1]! * WIND[1];
      if (along > 0.25) windward++;
      else if (along < -0.25) leeward++;
    }
    expect(windward / leeward).toBeGreaterThan(1.25);
  });

  it('lets dust lift off the ring only where the wind blows away from it', () => {
    const size = 128;
    const field = evaluatePicture('ring', size);
    let lifting = 0;
    for (let row = 0; row < size; row++) {
      for (let col = 0; col < size; col++) {
        const i = row * size + col;
        if (field.cover[i]! <= 0 || field.hold[i]! > 0.5) continue;
        const x = ((col + 0.5) / size) * 2 - 1;
        const y = 1 - ((row + 0.5) / size) * 2;
        // A cell free to lift lies on the windward half.
        expect(x * WIND[0] + y * WIND[1]).toBeGreaterThan(0);
        lifting++;
      }
    }
    expect(lifting).toBeGreaterThan(20);
  });

  it('gives every third picture some lit area and no more than the sphere', () => {
    for (const kind of THIRD_PICTURES) {
      const area = sampleHomes(evaluatePicture(kind, 128), 1 << 10, 5).area;
      expect(area, kind).toBeGreaterThan(0.01);
      expect(area, kind).toBeLessThan(SPHERE_AREA);
    }
  }, 30_000);

  it('packs tone, mist and hold into one number and reads them back', () => {
    for (const tone of [0, 0.15, 0.5, 1]) {
      for (const mist of [false, true]) {
        for (const hold of [0, 0.3, 1]) {
          const out = unpackHome(packHome(tone, mist, hold));
          expect(out.tone).toBeCloseTo(tone, 4);
          expect(out.mist).toBe(mist);
          expect(out.hold).toBeCloseTo(Math.round(hold * HOLD_LEVELS) / HOLD_LEVELS, 6);
        }
      }
    }
    // As a 32-bit float, as the GPU reads it.
    const w = Math.fround(packHome(0.7, false, 1));
    expect(unpackHome(w).tone).toBeCloseTo(0.7, 4);
    expect(unpackHome(w).hold).toBe(1);
  });

  it('keeps the sphere rim held as before: grains at the silhouette never lift', () => {
    const field = evaluatePicture('sphere', 64);
    const size = 64;
    // The centre faces the viewer: nothing held. The corner is outside: all held.
    expect(field.hold[(size / 2) * size + size / 2]).toBeCloseTo(0, 6);
    expect(field.hold[0]).toBe(1);
  });

  it('holds the symbol only along its outline, so dust lifts from inside both discs', () => {
    const size = 256;
    const field = evaluatePicture('symbol', size);
    let edge = 0;
    let inside = 0;
    let free = 0;
    for (let row = 1; row < size - 1; row++) {
      for (let col = 1; col < size - 1; col++) {
        const i = row * size + col;
        if (field.cover[i]! <= 0) continue;
        // A covered cell next to an empty one lies on the outline: held.
        const rim = [i - 1, i + 1, i - size, i + size].some((n) => field.cover[n]! <= 0);
        if (rim) {
          edge++;
          expect(field.hold[i]).toBe(1);
        } else if (field.cover[i]! >= 1) {
          inside++;
          if (field.hold[i]! === 0) free++;
        }
      }
    }
    expect(edge).toBeGreaterThan(100);
    // All but a band about three cells wide inside the outline (about a tenth of this grid) is free to lift.
    expect(free / inside).toBeGreaterThan(0.85);
  });
});

describe('hero travels', () => {
  const count = 1 << 12;
  const homesOf = (kind: (typeof PICTURE_KINDS)[number], seed: number) => sampleHomes(evaluatePicture(kind, 128), count, seed).data;

  it('pairs the homes of two pictures one to one, with short trips that neighbours share', () => {
    for (const [from, to] of [['symbol', 'ring'], ['ribbon', 'sphere']] as const) {
      const a = homesOf(from, 3);
      const b = homesOf(to, 5);
      const match = matchHomes(a, b, count);
      const seen = new Uint8Array(count);
      for (const j of match) seen[j]!++;
      expect(seen.every((n) => n === 1), `${from} to ${to}`).toBe(true);
      // Far shorter trips than home i to home i, the pairing the homes are dealt with.
      const trip = (pick: (i: number) => number): number => {
        let sum = 0;
        for (let i = 0; i < count; i++) sum += Math.hypot(b[pick(i) * 4]! - a[i * 4]!, b[pick(i) * 4 + 1]! - a[i * 4 + 1]!);
        return sum / count;
      };
      const paired = trip((i) => match[i]!);
      expect(paired, `${from} to ${to}`).toBeLessThan(0.8 * trip((i) => i));
      // Neighbours in the old picture move nearly alike: for most grains the
      // nearest other grain's trip differs by much less than a trip.
      const order = Array.from({ length: count }, (_, i) => i).sort((p, q) => a[p * 4]! - a[q * 4]!);
      const gaps: number[] = [];
      for (let k = 0; k < count; k++) {
        const i = order[k]!;
        let best = -1;
        let near = Infinity;
        for (let t = Math.max(0, k - 40); t < Math.min(count, k + 40); t++) {
          const j = order[t]!;
          if (j === i) continue;
          const d = Math.hypot(a[j * 4]! - a[i * 4]!, a[j * 4 + 1]! - a[i * 4 + 1]!);
          if (d < near) {
            near = d;
            best = j;
          }
        }
        const mi = match[i]! * 4;
        const mj = match[best]! * 4;
        gaps.push(Math.hypot(b[mi]! - a[i * 4]! - (b[mj]! - a[best * 4]!), b[mi + 1]! - a[i * 4 + 1]! - (b[mj + 1]! - a[best * 4 + 1]!)));
      }
      gaps.sort((p, q) => p - q);
      expect(gaps[Math.floor(count * 0.75)]!, `${from} to ${to}`).toBeLessThan(0.25 * paired);
    }
  }, 30_000);

  it('maps where a picture lies, softly, with nothing in the middle of the ring', () => {
    const map = coverMap(homesOf('ring', 3), count);
    expect(map.length).toBe(COVER_SIZE * COVER_SIZE);
    const at = (x: number, y: number): number => map[Math.floor(((y + 1) / 2) * COVER_SIZE) * COVER_SIZE + Math.floor(((x + 1) / 2) * COVER_SIZE)]!;
    expect(at(0, 0)).toBeLessThan(40);
    expect(at(0.95, -0.95)).toBe(0);
    expect(Math.max(...map)).toBe(255);
    // A soft edge: some cells part way.
    expect(map.filter((v) => v > 20 && v < 235).length).toBeGreaterThan(50);
  });
});

/**
 * The shader's stir on the CPU: stirHalf in shaders.ts line for line, summed
 * over the samples as stirFrom does. Returns the stir (CSS px, before the
 * second pass and the soft limit) at a place, from the pointer texels at
 * `time` (s), for a stir spread `sigma` (CSS px).
 */
function stirField(texels: Float32Array, time: number, sigma: number): (x: number, y: number) => [number, number] {
  const spread = 1 / (2 * sigma * sigma);
  const fade = 1.25 * sigma; // STIR_FADE in index.ts
  const cut = 4 * sigma; // STIR_CUT in index.ts
  const step = (t: number): number => t * t * t * (t * (t * 6 - 15) + 10);
  const slope = (t: number): number => 30 * (t * (1 - t)) ** 2;
  const unit = (t: number): number => Math.min(1, Math.max(0, t));
  const S = POINTER_SAMPLES;
  const half = (x: number, y: number, a: [number, number], b: [number, number], n: number, s: number, out: number[]): void => {
    if (n < 0.5 || s <= 0) return;
    const lx = (b[0] - a[0]) / n; // along
    const ly = (b[1] - a[1]) / n;
    const u = (x - a[0]) * lx + (y - a[1]) * ly;
    const v = -(x - a[0]) * ly + (y - a[1]) * lx; // across is (-ly, lx)
    if (u < -fade || u > n + fade || Math.abs(v) > cut) return;
    const p = unit((u + fade) / (2 * fade));
    const q = unit((u - n + fade) / (2 * fade));
    const e = step(p) - step(q);
    const de = (slope(p) - slope(q)) / (2 * fade);
    const h = v * v * spread;
    const g = Math.exp(-h) * s;
    const forward = g * (1 - 2 * h) * e;
    const side = v * g * de;
    out[0]! += lx * forward + ly * side;
    out[1]! += ly * forward - lx * side;
  };
  return (x, y) => {
    const out = [0, 0];
    for (let i = 0; i < S; i++) {
      const made = (2 * S + i) * 4;
      const strength = texels[made]!;
      const born = texels[made + 1]!;
      const push = texels[made + 2]!;
      const end = texels[made + 3]!;
      if (strength <= 0 || time - end >= LIFE) continue;
      const start: [number, number] = [texels[i * 4]!, texels[i * 4 + 1]!];
      const stop: [number, number] = [texels[i * 4 + 2]!, texels[i * 4 + 3]!];
      const bend: [number, number] = [texels[(S + i) * 4]!, texels[(S + i) * 4 + 1]!];
      const n1 = Math.hypot(bend[0] - start[0], bend[1] - start[1]);
      const n2 = Math.hypot(stop[0] - bend[0], stop[1] - bend[1]);
      const at = born + (end - born) * (n1 / Math.max(n1 + n2, 1e-3));
      const part = [0, 0];
      half(x, y, start, bend, n1, strength * envelope(time - 0.5 * (born + at)), part);
      half(x, y, bend, stop, n2, strength * envelope(time - 0.5 * (at + end)), part);
      out[0]! += push * part[0]!;
      out[1]! += push * part[1]!;
    }
    return [out[0]!, out[1]!];
  };
}

describe('hero pointer', () => {
  /** A pointer field driven by hand: pointer events at 60 Hz on a fake window and canvas. */
  const drive = (path: (k: number) => [number, number], ms: number) => {
    let move: ((event: Partial<PointerEvent>) => void) | null = null;
    const fakeWindow = {
      addEventListener: (type: string, listener: (event: Partial<PointerEvent>) => void) => {
        if (type === 'pointermove') move = listener;
      },
      removeEventListener: () => {},
    };
    const saved = (globalThis as { window?: unknown }).window;
    (globalThis as { window?: unknown }).window = fakeWindow;
    let now = 0;
    const canvas = { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1440, height: 600 }) } as HTMLCanvasElement;
    const field = createPointerField(canvas, () => now, () => {});
    for (now = 0; now <= ms; now += 1000 / 60) {
      const [clientX, clientY] = path(now / ms);
      move!({ pointerType: 'mouse', clientX, clientY });
    }
    const texels = new Float32Array(POINTER_SAMPLES * POINTER_ROWS * 4);
    const live = field.live(now);
    const filled = field.fill(texels, 11);
    const again = field.fill(texels, 11);
    const last = path(Math.min(1, (now - 1000 / 60) / ms));
    // The whole object's lean and turn, for an object 136 px round at (720, 300).
    const lean = new Float32Array(3);
    field.lean(now, 720, 300, 136, 1.5, 1.5, lean);
    const leanLater = new Float32Array(3);
    field.lean(now + LIFE * 1000 + 1, 720, 300, 136, 1.5, 1.5, leanLater);
    field.destroy();
    (globalThis as { window?: unknown }).window = saved;
    // Slots (texture columns) whose sample still pushes somewhere along it.
    const slots: number[] = [];
    for (let j = 0; j < POINTER_SAMPLES; j++) {
      const made = (2 * POINTER_SAMPLES + j) * 4;
      if (texels[made]! > 0 && now / 1000 - texels[made + 3]! < LIFE) slots.push(j);
    }
    return { texels, live, slots, filled, again, last, now, lean, leanLater };
  };

  it('hands over only the slots that changed, with live ones in the texture', () => {
    const { live, slots, filled, again } = drive((k) => [400 + 600 * k, 250], 800);
    expect(filled).toBe((1 << POINTER_SAMPLES) - 1);
    expect(again).toBe(0);
    expect(slots.length).toBe(live);
  });

  it('keeps the newest piece open to the pointer, so the stir keeps up with it', () => {
    for (const ms of [300, 800, 1500]) {
      const { texels, slots, last } = drive((k) => [300 + 900 * k, 240 + 60 * k], ms);
      // The newest piece: the one the pointer was at last.
      let newest = -1;
      for (const j of slots) if (newest < 0 || texels[(2 * POINTER_SAMPLES + j) * 4 + 3]! > texels[(2 * POINTER_SAMPLES + newest) * 4 + 3]!) newest = j;
      expect(newest).toBeGreaterThanOrEqual(0);
      expect(Math.hypot(texels[newest * 4 + 2]! - last[0], texels[newest * 4 + 3]! - last[1])).toBeLessThan(1e-3);
      // Each piece starts where the one before it ended, so the stirred band has no gaps.
      const ordered = [...slots].sort((a, b) => texels[(2 * POINTER_SAMPLES + a) * 4 + 1]! - texels[(2 * POINTER_SAMPLES + b) * 4 + 1]!);
      for (let i = 1; i < ordered.length; i++) {
        const a = ordered[i - 1]!;
        const b = ordered[i]!;
        expect(texels[b * 4]).toBeCloseTo(texels[a * 4 + 2]!, 6);
        expect(texels[b * 4 + 1]).toBeCloseTo(texels[a * 4 + 3]!, 6);
        expect(texels[(2 * POINTER_SAMPLES + b) * 4 + 1]).toBeCloseTo(texels[(2 * POINTER_SAMPLES + a) * 4 + 3]!, 6);
      }
    }
  });

  it('bends each piece of a fast circle so it stays on the circle', () => {
    // Three turns in 1.5 s, 174 px round: the stroke that used to flatten the sphere.
    const r = 174;
    const { texels, live, slots } = drive((k) => [720 + Math.cos(k * 6 * Math.PI) * r, 300 + Math.sin(k * 6 * Math.PI) * r], 1500);
    expect(live).toBeGreaterThan(6);
    for (const i of slots) {
      const made = (2 * POINTER_SAMPLES + i) * 4;
      // The open piece at the end of the stroke may be a single step of the path, a straight line.
      if (texels[made + 3]! - texels[made + 1]! < 0.1) continue;
      const bend = (POINTER_SAMPLES + i) * 4;
      // The bend is a point of the path, so it lies on the circle.
      expect(Math.abs(Math.hypot(texels[bend]! - 720, texels[bend + 1]! - 300) - r)).toBeLessThan(0.5);
      // The two halves stay close to the arc. A piece spans about 108
      // degrees, so one straight chord would cut about 70 px inside it. Each
      // half spans at most about 60 degrees (the bend falls on a 60 Hz
      // event), about 23 px inside: well within the stir's spread (sigma
      // about 75 px on the landing page), so the swirl stays round.
      const ends: [number, number][] = [
        [texels[i * 4]!, texels[i * 4 + 1]!],
        [texels[i * 4 + 2]!, texels[i * 4 + 3]!],
      ];
      for (const [ax, ay] of ends) {
        const mid = Math.hypot((ax + texels[bend]!) / 2 - 720, (ay + texels[bend + 1]!) / 2 - 300);
        expect(r - mid).toBeLessThan(26);
      }
    }
  });

  it('leans the whole object a little along a stroke and turns it with a stroke past the middle', () => {
    // Through the middle, left to right: a lean to the right, no turn.
    const middle = drive((k) => [500 + 440 * k, 300], 500).lean;
    expect(middle[0]).toBeGreaterThan(0.5);
    expect(middle[0]).toBeLessThanOrEqual(1.5);
    expect(Math.abs(middle[1]!)).toBeLessThan(1e-6);
    expect(Math.abs(middle[2]!)).toBeLessThan(1e-6);
    // Above the middle the top is carried right: clockwise on screen. Below, the other way.
    const above = drive((k) => [500 + 440 * k, 230], 500).lean;
    const below = drive((k) => [500 + 440 * k, 370], 500).lean;
    expect(above[2]).toBeGreaterThan(0);
    expect(below[2]).toBeLessThan(0);
    // Never more than the whole turn (1.5 px at the rim).
    expect(Math.abs(above[2]!) * 136).toBeLessThanOrEqual(1.5);
    // Long, fast strokes round and round never lean or turn it past the whole.
    const circle = drive((k) => [720 + Math.cos(k * 6 * Math.PI) * 100, 300 + Math.sin(k * 6 * Math.PI) * 100], 1500).lean;
    expect(Math.hypot(circle[0]!, circle[1]!)).toBeLessThanOrEqual(1.5);
    expect(Math.abs(circle[2]!) * 136).toBeLessThanOrEqual(1.5);
    // Once every grain is home, nothing.
    expect([...drive((k) => [500 + 440 * k, 230], 500).leanLater]).toEqual([0, 0, 0]);
  });

  it('puts the bend of a straight stroke on the line', () => {
    const { texels, live, slots } = drive((k) => [400 + 600 * k, 250], 800);
    expect(live).toBeGreaterThan(2);
    for (const i of slots) {
      const bend = (POINTER_SAMPLES + i) * 4;
      expect(texels[bend + 1]).toBeCloseTo(250, 6);
      expect(texels[bend]!).toBeGreaterThanOrEqual(Math.min(texels[i * 4]!, texels[i * 4 + 2]!));
      expect(texels[bend]!).toBeLessThanOrEqual(Math.max(texels[i * 4]!, texels[i * 4 + 2]!));
    }
  });

  it('keeps the stir through a turn back within a piece and bends where the stroke turned', () => {
    // Out and back about every 150 ms, in whole pixels: each piece ends about where it began.
    const ms = 1200;
    const at = (seconds: number): [number, number] => [
      Math.round(600 + 70 * Math.sin((2 * Math.PI * seconds) / 0.3)),
      Math.round(300 + 6 * Math.sin((2 * Math.PI * seconds) / 0.6)),
    ];
    const { texels } = drive((k) => at((k * ms) / 1000), ms);
    let pieces = 0;
    let turns = 0;
    for (let i = 0; i < POINTER_SAMPLES; i++) {
      const made = (2 * POINTER_SAMPLES + i) * 4;
      const born = texels[made + 1]!;
      const end = texels[made + 3]!;
      // Every piece of the stroke (a slot never used ends at 0), whatever its strength.
      if (end <= 0) continue;
      pieces++;
      expect(texels[made]!).toBeGreaterThanOrEqual(MIN_STRENGTH);
      // The open piece at the end of the stroke may be a step or two of the path.
      if (end - born < 0.12) continue;
      // Where the pointer was while this piece was drawn (drive() moves it at 60 Hz).
      const points: [number, number][] = [];
      for (let now = 0; now <= ms; now += 1000 / 60) {
        if (now / 1000 >= born - 1e-4 && now / 1000 <= end + 1e-4) points.push(at(now / 1000));
      }
      const bend: [number, number] = [texels[(POINTER_SAMPLES + i) * 4]!, texels[(POINTER_SAMPLES + i) * 4 + 1]!];
      // The bend lies on the travelled path.
      let near = Infinity;
      for (let k = 1; k < points.length; k++) {
        const [ax, ay] = points[k - 1]!;
        const [bx, by] = points[k]!;
        const length2 = (bx - ax) ** 2 + (by - ay) ** 2;
        const t = length2 > 0 ? Math.min(1, Math.max(0, ((bend[0] - ax) * (bx - ax) + (bend[1] - ay) * (by - ay)) / length2)) : 0;
        near = Math.min(near, Math.hypot(bend[0] - ax - t * (bx - ax), bend[1] - ay - t * (by - ay)));
      }
      expect(near).toBeLessThan(0.5);
      // A piece that went out and came most of the way back bends at the
      // turn: about as far from its start as the path went.
      const [sx, sy] = [texels[i * 4]!, texels[i * 4 + 1]!];
      const farthest = Math.max(...points.map(([x, y]) => Math.hypot(x - sx, y - sy)));
      if (Math.hypot(texels[i * 4 + 2]! - sx, texels[i * 4 + 3]! - sy) > 0.5 * farthest) continue;
      expect(Math.hypot(bend[0] - sx, bend[1] - sy)).toBeGreaterThan(0.8 * farthest);
      turns++;
    }
    expect(pieces).toBeGreaterThanOrEqual(7);
    expect(turns).toBeGreaterThanOrEqual(3);
  });

  it('stirs with no seam: the field is continuous across the ends of every half', () => {
    // The CPU copy below follows these lines of the shader.
    for (const line of [
      'vec2 stirHalf(vec2 css, vec2 a, vec2 b, float n, float s) {',
      'float e = stirStep(p) - stirStep(q);',
      'float de = (stirSlope(p) - stirSlope(q)) / (2.0 * fade);',
      'float g = exp(-h) * s;',
      'return along * (g * (1.0 - 2.0 * h) * e) - across * (v * g * de);',
      'float s1 = made.x * stirEnvelope(uTime - 0.5 * (made.y + at));',
      'float s2 = made.x * stirEnvelope(uTime - 0.5 * (at + made.w));',
    ]) {
      expect(VERTEX_SHADER).toContain(line);
    }
    // A slow diagonal stroke in whole pixels, as a mouse sends it, read as it ends.
    const { texels, now } = drive((k) => [Math.round(400 + 300 * k), Math.round(200 + 150 * k)], 1500);
    const sigma = 59; // CSS px, the stir's spread on the landing page at 1440 x 900
    const field = stirField(texels, now / 1000, sigma);
    let checked = 0;
    for (let i = 0; i < POINTER_SAMPLES; i++) {
      const made = (2 * POINTER_SAMPLES + i) * 4;
      if (texels[made]! <= 0 || now / 1000 - texels[made + 3]! >= LIFE) continue;
      const start: [number, number] = [texels[i * 4]!, texels[i * 4 + 1]!];
      const bend: [number, number] = [texels[(POINTER_SAMPLES + i) * 4]!, texels[(POINTER_SAMPLES + i) * 4 + 1]!];
      const end: [number, number] = [texels[i * 4 + 2]!, texels[i * 4 + 3]!];
      for (const [a, b] of [[start, bend], [bend, end]] as const) {
        const n = Math.hypot(b[0] - a[0], b[1] - a[1]);
        if (n < 0.5) continue;
        const along = [(b[0] - a[0]) / n, (b[1] - a[1]) / n] as const;
        // Just before and just after u = 0 and u = n, across the whole band: no
        // step (the cut there before jumped by up to about 0.5 px on this stroke).
        for (const u of [0, n]) {
          for (let v = -3 * sigma; v <= 3 * sigma; v += sigma / 4) {
            const x = a[0] + along[0] * u - along[1] * v;
            const y = a[1] + along[1] * u + along[0] * v;
            const before = field(x - along[0] * 0.01, y - along[1] * 0.01);
            const after = field(x + along[0] * 0.01, y + along[1] * 0.01);
            expect(Math.hypot(after[0] - before[0], after[1] - before[1])).toBeLessThan(0.05);
            checked++;
          }
        }
      }
    }
    expect(checked).toBeGreaterThan(100);
    // And the stroke does stir: a few px on its path.
    expect(Math.hypot(...field(550, 275))).toBeGreaterThan(2);
  });

  it('rises softly over 0.24 s and settles home over 1.4 s with no overshoot', () => {
    expect(envelope(0)).toBe(0);
    expect(envelope(0.24)).toBeCloseTo(1, 6);
    expect(envelope(0.12)).toBeCloseTo(0.5, 6);
    expect(envelope(0.94)).toBeCloseTo(0.5, 6);
    expect(envelope(1.64)).toBe(0);
    expect(envelope(2)).toBe(0);
    // Up, then only down, never past 1 or below 0: no bounce.
    let last = 0;
    for (let k = 0; k <= 340; k++) {
      const age = k / 200;
      const value = envelope(age);
      expect(value).toBeGreaterThanOrEqual(0);
      expect(value).toBeLessThanOrEqual(1);
      if (age <= 0.24) expect(value).toBeGreaterThanOrEqual(last - 1e-12);
      else expect(value).toBeLessThanOrEqual(last + 1e-12);
      last = value;
    }
  });
});

/**
 * The pictures of the hero, made in code: a lit sphere, the Niscoa symbol, a
 * ring and a ribbon, the page's loop (DEFAULT_ORDER), and a plume kept as
 * another choice for the dev pages (THIRD_PICTURES). Each one is a field on
 * the square from -1 to +1 (x right, y up, z toward the viewer), evaluated on
 * an R x R grid whose row 0 is the top. For every cell a picture writes:
 *   cover  0 to 1, how much of the cell the object covers
 *   tone   0 to 1, how lit the object is there: lit parts get more grains
 *          and brighter grains, never another colour
 *   z      height toward the viewer in picture units, used by the camera
 *   dust   weight of the faint mist outside the object, usually 0
 *   hold   0 to 1, how firmly grains stay home when dust lifts off: 1 at a
 *          curved silhouette, so the edge stays crisp, and 1 where dust
 *          blown on the wind would cross the object (used where the
 *          picture's look has rim 1)
 * All of them fill the same square, from -BOX to +BOX on both axes, so none
 * looks bigger than the others. Every grain is the same white: tone comes
 * from how densely grains sit and how bright they are, and it follows the
 * light smoothly, with no noise, so a lit area reads as an even gradient.
 * Every picture is a pure function of the grid size. No image files.
 */

/** The choices for a third picture on the dev pages (the page itself shows the ring and the ribbon). */
export const THIRD_PICTURES = ['ring', 'ribbon', 'plume'] as const;
export type ThirdPicture = (typeof THIRD_PICTURES)[number];

export const PICTURE_KINDS = ['sphere', 'symbol', ...THIRD_PICTURES] as const;
export type PictureKind = (typeof PICTURE_KINDS)[number];

/** The third picture the dev pages show first. */
export const DEFAULT_THIRD: ThirdPicture = 'ring';

/** Three pictures, for the dev pages: the sphere, the Niscoa symbol and one third picture. */
export const pictureOrder = (third: ThirdPicture = DEFAULT_THIRD): readonly PictureKind[] => ['sphere', 'symbol', third];

/** The order on the page: sphere, Niscoa symbol, ring, ribbon, then round again. */
export const DEFAULT_ORDER: readonly PictureKind[] = ['sphere', 'symbol', 'ring', 'ribbon'];

export const isPictureKind = (value: unknown): value is PictureKind =>
  typeof value === 'string' && (PICTURE_KINDS as readonly string[]).includes(value);

export const isThirdPicture = (value: unknown): value is ThirdPicture =>
  typeof value === 'string' && (THIRD_PICTURES as readonly string[]).includes(value);

/** Half the side of the square every picture fills, in picture units. */
export const BOX = 0.62;

/** Direction the spray drifts in picture space (y up): up and to the left. */
export const WIND: readonly [number, number] = [-0.7219, 0.6920];

export interface Field {
  readonly size: number;
  readonly cover: Float32Array;
  readonly tone: Float32Array;
  readonly z: Float32Array;
  readonly dust: Float32Array;
  readonly hold: Float32Array;
}

/** How a picture behaves while it is held. */
export interface PictureLook {
  /** Share of the dust that drifts off on the wind, 0 to 1. */
  readonly spray: number;
  /** Where along the wind the dust starts to lift, as a share of BOX. */
  readonly line: number;
  /** How hard the pointer stirs the grains, 0 to 1. */
  readonly push: number;
  /** 1 when grains keep to Field.hold (a crisp rim, no dust blown across the object). */
  readonly rim: number;
  /** 1 when the mist breathes slowly. */
  readonly breath: number;
  /** Grains per unit of lit area against the sphere: 1 the same, less for a calmer picture. */
  readonly grains: number;
}

export const LOOKS: Record<PictureKind, PictureLook> = {
  sphere: { spray: 1, line: 0.42, push: 1, rim: 1, breath: 0, grains: 1 },
  symbol: { spray: 1, line: 0.15, push: 0.9, rim: 1, breath: 0, grains: 1 },
  // A thin tube: the dust lifts off its whole windward half. Its grains sit
  // a little closer than the sphere's, so with far less area it still gives
  // off about a quarter of the sphere's light and holds its beat in the cycle.
  ring: { spray: 0.6, line: 0.2, push: 0.9, rim: 1, breath: 0, grains: 1.85 },
  ribbon: { spray: 0.5, line: 0.2, push: 0.9, rim: 0, breath: 0, grains: 0.9 },
  plume: { spray: 0.6, line: 0.15, push: 0.85, rim: 0, breath: 1, grains: 0.85 },
};

function makeField(size: number): Field {
  const cells = size * size;
  return {
    size,
    cover: new Float32Array(cells),
    tone: new Float32Array(cells),
    z: new Float32Array(cells),
    dust: new Float32Array(cells),
    hold: new Float32Array(cells),
  };
}

const clamp01 = (value: number): number => (value < 0 ? 0 : value > 1 ? 1 : value);
const smoothstep = (a: number, b: number, x: number): number => {
  const t = clamp01((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};

/** Picture x of a grid column and y of a grid row (row 0 is the top). */
const cellX = (col: number, size: number): number => ((col + 0.5) / size) * 2 - 1;
const cellY = (row: number, size: number): number => 1 - ((row + 0.5) / size) * 2;

// Light from the upper left and the front, so the far side is dim but still reads.
const LIGHT = (() => {
  const x = -0.52;
  const y = 0.46;
  const z = 0.72;
  const length = Math.hypot(x, y, z);
  return [x / length, y / length, z / length] as const;
})();

/** Wrapped light on a unit normal: the terminator is a long gradient, not a line. */
const lambert = (nx: number, ny: number, nz: number, wrap: number): number =>
  clamp01((nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2] + wrap) / (1 + wrap));

/** The sphere's own shading: tone from its wrapped light. */
const sphereTone = (nx: number, ny: number, nz: number): number => 0.1 + 0.9 * Math.pow(lambert(nx, ny, nz, 0.22), 1.2);

/** How firmly the sphere keeps its grains home, from its height z: 1 at the rim, 0 facing the viewer. */
const holdFromHeight = (z: number): number => 1 - smoothstep(0.02, 0.24, z);

/** Weight of a mist grain that takes over a fading body cell, so the grain count runs on smoothly. */
const mistWeight = (cover: number, tone: number): number => cover * (0.1 + 0.9 * Math.pow(tone, 1.6));

/** A lit sphere: a soft terminator and a thin dusty halo outside the rim. */
function sphere(size: number): Field {
  const field = makeField(size);
  const r = BOX;
  for (let row = 0; row < size; row++) {
    const y = cellY(row, size);
    for (let col = 0; col < size; col++) {
      const x = cellX(col, size);
      const index = row * size + col;
      const d = Math.hypot(x, y);
      if (d < r) {
        const nx = x / r;
        const ny = y / r;
        const nz = Math.sqrt(Math.max(0, 1 - nx * nx - ny * ny));
        // Antialiased rim, one cell wide.
        field.cover[index] = clamp01((r - d) * size * 0.5);
        field.tone[index] = sphereTone(nx, ny, nz);
        field.z[index] = nz * r;
      } else {
        // A faint halo that falls off within a few hundredths of a unit.
        field.dust[index] = 0.035 * Math.exp(-(d - r) / 0.016);
      }
      field.hold[index] = holdFromHeight(field.z[index]!);
    }
  }
  return field;
}

/**
 * The Niscoa symbol: two quarter discs in an 80 unit box (y down),
 * `M0 80V20A60 60 0 0 1 60 80Z` and `M80 0V40A40 40 0 0 1 40 0Z`.
 * Each disc is shaded as a quarter of a dome lit from the upper left, like
 * the sphere, so the symbol reads as two lit objects rather than a flat
 * stencil. The 80 unit box spans the same square as the sphere.
 */
function symbol(size: number): Field {
  const field = makeField(size);
  const span = 2 * BOX; // picture units covered by the 80 unit box
  const cellBox = ((2 / size) * 80) / span; // one grid cell in box units
  // Shade of a dome centred at (cu, cv) with radius r, at box point (u, v).
  const dome = (u: number, v: number, cu: number, cv: number, r: number): [number, number] => {
    const nx = (u - cu) / r;
    const ny = -(v - cv) / r; // y up
    const nz = Math.sqrt(Math.max(0, 1 - nx * nx - ny * ny));
    const lit = lambert(nx, ny, nz, 0.35);
    return [0.16 + 0.84 * Math.pow(lit, 1.1), nz];
  };
  for (let row = 0; row < size; row++) {
    const y = cellY(row, size);
    const v = 40 - (y / span) * 80;
    for (let col = 0; col < size; col++) {
      const x = cellX(col, size);
      const u = 40 + (x / span) * 80;
      const index = row * size + col;
      field.hold[index] = 1;
      // Signed distances (negative inside), in box units.
      const big = Math.max(Math.hypot(u, v - 80) - 60, -u, v - 80);
      const small = Math.max(Math.hypot(u - 80, v) - 40, u - 80, -v);
      const coverBig = clamp01(0.5 - big / (cellBox * 1.2));
      const coverSmall = clamp01(0.5 - small / (cellBox * 1.2));
      if (coverBig <= 0 && coverSmall <= 0) continue;
      if (coverSmall >= coverBig) {
        const [tone, nz] = dome(u, v, 80, 0, 40);
        field.cover[index] = coverSmall;
        field.tone[index] = tone;
        field.z[index] = 0.05 + nz * 0.16;
      } else {
        const [tone, nz] = dome(u, v, 0, 80, 60);
        field.cover[index] = coverBig;
        field.tone[index] = 0.94 * tone;
        field.z[index] = -0.04 + nz * 0.22;
      }
      // Held only along the outline (cells from it, inside), so the straight
      // edges and the arcs stay crisp while dust lifts from inside the
      // windward half of each disc and drifts out past the rim.
      field.hold[index] = 1 - smoothstep(1, 3, -Math.min(big, small) / cellBox);
    }
  }
  return field;
}

// --- Turning shapes in space ---------------------------------------------

/** A 3 x 3 rotation, rows first. */
type Mat3 = readonly [number, number, number, number, number, number, number, number, number];

const rotX = (a: number): Mat3 => {
  const c = Math.cos(a);
  const s = Math.sin(a);
  return [1, 0, 0, 0, c, -s, 0, s, c];
};

const rotZ = (a: number): Mat3 => {
  const c = Math.cos(a);
  const s = Math.sin(a);
  return [c, -s, 0, s, c, 0, 0, 0, 1];
};

function multiply(a: Mat3, b: Mat3): Mat3 {
  const at = (m: Mat3, r: number, c: number): number => m[r * 3 + c]!;
  const cell = (r: number, c: number): number => at(a, r, 0) * at(b, 0, c) + at(a, r, 1) * at(b, 1, c) + at(a, r, 2) * at(b, 2, c);
  return [cell(0, 0), cell(0, 1), cell(0, 2), cell(1, 0), cell(1, 1), cell(1, 2), cell(2, 0), cell(2, 1), cell(2, 2)];
}

/** Rotations applied right to left: the last one listed turns the shape first. */
const turn = (...steps: Mat3[]): Mat3 => steps.reduce((m, step) => multiply(m, step), [1, 0, 0, 0, 1, 0, 0, 0, 1] as Mat3);

type Vec3 = [number, number, number];

/** m times v, into out. */
function rotate(m: Mat3, v: Vec3, out: Vec3): void {
  const [x, y, z] = v;
  out[0] = m[0] * x + m[1] * y + m[2] * z;
  out[1] = m[3] * x + m[4] * y + m[5] * z;
  out[2] = m[6] * x + m[7] * y + m[8] * z;
}

// --- The ring ----------------------------------------------------------------

/** Rays per cell along each axis: 9 rays give the silhouette a smooth, antialiased edge. */
const RING_RAYS = 3;

/**
 * The ring's shape and light. A torus of major radius `major` and tube radius
 * `minor`, its plane tipped back by `tilt` (radians), then turned in the
 * picture by `turn`, so its long axis lies on the wind's diagonal and the
 * dust leaves from its upper left end. Its light has no wrap and a steeper
 * fall than the sphere's: tone runs from the darkest at `low` (the cosine of
 * the angle to the light) to the brightest facing the light, so the tube
 * reads as round. Under one far light a ring's two ends would be lit alike,
 * so the light also falls off by `near` across the ring, as from a light
 * near the upper left: the windward end is the brighter one.
 */
const RING = { major: 0.53, minor: 0.06, tilt: 0.96, turn: -0.42, low: 0.1, fall: 1.6, near: 0.28 } as const;

/**
 * A thin ring of light at a tilt, empty in the middle, seen from a little
 * above its plane. For each cell a few rays are marched down the view axis
 * to the tube's surface: cover is the share that hit, z the depth of the
 * hit, and tone the light on the surface there, bright on the ring's outer
 * upper left, with the underside and the inner face of the far arc much
 * dimmer, so it reads as a lit tube and not a flat outline.
 *
 * Hold (see Field.hold) is 1 at the tube's silhouette, measured across the
 * tube so the edges stay crisp all round, even where it turns toward the
 * viewer. It is also 1 where the ring's outward side faces away from the
 * wind, so dust lifts only off the windward end and never blows across the
 * empty middle. Cells the tube misses get the sphere's thin halo by their
 * distance to it, except inside the ring: the middle stays empty.
 */
function ring(size: number): Field {
  const { major, minor } = RING;
  const field = makeField(size);
  const toWorld = turn(rotZ(RING.turn), rotX(-RING.tilt));
  const cell = 2 / size;
  const reach = major + minor;
  const top = reach + 0.02;
  // The view axis (0, 0, -1) and a ray's start in the ring's frame (the inverse turn is the transpose).
  const dx = -toWorld[6];
  const dy = -toWorld[7];
  const dz = -toWorld[8];
  const start = (x: number, y: number, out: Vec3): void => {
    out[0] = toWorld[0] * x + toWorld[3] * y + toWorld[6] * top;
    out[1] = toWorld[1] * x + toWorld[4] * y + toWorld[7] * top;
    out[2] = toWorld[2] * x + toWorld[5] * y + toWorld[8] * top;
  };
  const distance = (x: number, y: number, z: number): number => Math.hypot(Math.hypot(x, y) - major, z) - minor;
  const origin: Vec3 = [0, 0, 0];
  const local: Vec3 = [0, 0, 0];
  const n: Vec3 = [0, 0, 0];
  const a: Vec3 = [0, 0, 0];
  const out: Vec3 = [0, 0, 0];
  for (let row = 0; row < size; row++) {
    const y0 = cellY(row, size);
    for (let col = 0; col < size; col++) {
      const x0 = cellX(col, size);
      const index = row * size + col;
      if (Math.hypot(x0, y0) > reach + 2 * cell) continue;
      let hits = 0;
      let tone = 0;
      let depth = 0;
      let hold = 0;
      let nearest = Infinity;
      for (let sy = 0; sy < RING_RAYS; sy++) {
        for (let sx = 0; sx < RING_RAYS; sx++) {
          start(x0 + ((sx + 0.5) / RING_RAYS - 0.5) * cell, y0 - ((sy + 0.5) / RING_RAYS - 0.5) * cell, origin);
          let t = 0;
          let hit = false;
          for (let step = 0; step < 160 && t < 2 * top; step++) {
            const d = distance(origin[0] + dx * t, origin[1] + dy * t, origin[2] + dz * t);
            if (d < nearest) nearest = d;
            if (d < 1e-5) {
              hit = true;
              break;
            }
            t += d;
          }
          if (!hit) continue;
          const px = origin[0] + dx * t;
          const py = origin[1] + dy * t;
          const pz = origin[2] + dz * t;
          const rho = Math.max(1e-9, Math.hypot(px, py));
          // The surface normal, the direction along the tube and the ring's
          // outward direction there, turned into the picture.
          const nx = px - (major * px) / rho;
          const ny = py - (major * py) / rho;
          const nl = Math.max(1e-9, Math.hypot(nx, ny, pz));
          local[0] = nx / nl;
          local[1] = ny / nl;
          local[2] = pz / nl;
          rotate(toWorld, local, n);
          local[0] = -py / rho;
          local[1] = px / rho;
          local[2] = 0;
          rotate(toWorld, local, a);
          local[0] = px / rho;
          local[1] = py / rho;
          rotate(toWorld, local, out);
          const facing = n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2];
          tone += 0.06 + 0.94 * Math.pow(clamp01((facing - RING.low) / (1 - RING.low)), RING.fall);
          depth += top - t;
          // How squarely the hit faces the viewer, across the tube: 0 at the
          // silhouette, 1 on the line nearest the viewer.
          const across = Math.sqrt(Math.max(1e-4, 1 - a[2] * a[2]));
          const silhouette = 1 - smoothstep(0.35, 0.75, Math.abs(n[2]) / across);
          // How squarely the ring's outward side faces the wind there.
          const windward = (out[0] * WIND[0] + out[1] * WIND[1]) / Math.max(1e-9, Math.hypot(out[0], out[1]));
          hold += Math.max(silhouette, 1 - smoothstep(0.2, 0.55, windward));
          hits++;
        }
      }
      if (hits > 0) {
        // 1 at the end nearest the light, 0 at the far end.
        const toward = clamp01(0.5 + (0.5 * (x0 * LIGHT[0] + y0 * LIGHT[1])) / (Math.hypot(LIGHT[0], LIGHT[1]) * reach));
        field.cover[index] = hits / (RING_RAYS * RING_RAYS);
        field.tone[index] = (tone / hits) * (1 - RING.near * (1 - toward));
        field.z[index] = depth / hits;
        field.hold[index] = hold / hits;
        continue;
      }
      // Where the centre ray crosses the ring's plane tells inside from outside.
      start(x0, y0, origin);
      const along = Math.abs(dz) > 1e-6 ? -origin[2] / dz : 0;
      const inside = Math.hypot(origin[0] + dx * along, origin[1] + dy * along) < major;
      field.dust[index] = inside ? 0 : 0.035 * Math.exp(-Math.max(0, nearest) / 0.016);
      field.hold[index] = 1;
    }
  }
  return field;
}

// --- The plume ---------------------------------------------------------------

/**
 * A breath of white dust held in the air: a soft, gently curved stroke that
 * rises from the lower right to the upper left along the wind. Its spine
 * bows evenly, so the two ends match: both taper to the same fine point and
 * the stroke is densest at the middle of its length. No head, no hard edge.
 * Across its spine the density falls off faster on the lit upper side than
 * below. The faint fringe is mist, so it breathes.
 */
function plume(size: number): Field {
  const field = makeField(size);
  // The spine: a quadratic curve from A through the pull of C to B.
  // C lies on the line halfway between A and B, so the bow is even.
  const ax = 0.52;
  const ay = -0.42;
  const cx = -0.15;
  const cy = -0.19;
  const bx = -0.52;
  const by = 0.42;
  const point = (s: number): [number, number] => {
    const u = 1 - s;
    return [u * u * ax + 2 * s * u * cx + s * s * bx, u * u * ay + 2 * s * u * cy + s * s * by];
  };
  const slope = (s: number): [number, number] => [
    2 * (1 - s) * (cx - ax) + 2 * s * (bx - cx),
    2 * (1 - s) * (cy - ay) + 2 * s * (by - cy),
  ];
  const curve = [2 * (ax - 2 * cx + bx), 2 * (ay - 2 * cy + by)] as const;
  const COARSE = 48;
  const samples = Array.from({ length: COARSE + 1 }, (_, i) => point(i / COARSE));
  // Share of the spine's length up to s. The curve runs slower near its lower
  // right end, so measuring by length keeps the two ends equally gentle: by s
  // alone the lower right end would be blunt and read as the head of a comet.
  const LENGTHS = 256;
  const lengths = new Float64Array(LENGTHS + 1);
  for (let i = 1; i <= LENGTHS; i++) {
    const [x0, y0] = point((i - 1) / LENGTHS);
    const [x1, y1] = point(i / LENGTHS);
    lengths[i] = lengths[i - 1]! + Math.hypot(x1 - x0, y1 - y0);
  }
  const lengthShare = (s: number): number => {
    const at = s * LENGTHS;
    const i = Math.min(LENGTHS - 1, Math.floor(at));
    return (lengths[i]! + (lengths[i + 1]! - lengths[i]!) * (at - i)) / lengths[LENGTHS]!;
  };
  for (let row = 0; row < size; row++) {
    const y = cellY(row, size);
    for (let col = 0; col < size; col++) {
      const x = cellX(col, size);
      // Well clear of the stroke and its fringe (never wider than 0.3 from the spine).
      if (x < bx - 0.35 || x > ax + 0.35 || y < -0.75 || y > by + 0.35) continue;
      // Nearest point of the spine: the nearest sample, then a few Newton steps.
      let best = Infinity;
      let s = 0;
      for (let i = 0; i <= COARSE; i++) {
        const [px, py] = samples[i]!;
        const d = (x - px) * (x - px) + (y - py) * (y - py);
        if (d < best) {
          best = d;
          s = i / COARSE;
        }
      }
      for (let k = 0; k < 4; k++) {
        const [px, py] = point(s);
        const [tx, ty] = slope(s);
        const f = (px - x) * tx + (py - y) * ty;
        const g = tx * tx + ty * ty + (px - x) * curve[0] + (py - y) * curve[1];
        if (g <= 1e-9) break;
        s = clamp01(s - f / g);
      }
      const [px, py] = point(s);
      const [tx, ty] = slope(s);
      const ox = x - px;
      const oy = y - py;
      const d = Math.hypot(ox, oy);
      const swell = Math.sin(Math.PI * lengthShare(s));
      const width = 0.03 + 0.1 * swell;
      // The upper side is the one on the right of the spine's way, up and to
      // the right of it: it faces the light and keeps a firmer edge. Below,
      // the dust thins over a little more distance. Both sides fall smoothly
      // to nothing at a set distance, so no loose grains scatter around it.
      const upper = ox * ty - oy * tx > 0;
      const reach = width * (upper ? 1.45 : 2);
      if (d >= reach) continue;
      const fall = 1 - (d / reach) * (d / reach);
      const along = Math.pow(swell, 1.6);
      const density = fall * fall * fall * along;
      if (density < 1e-3) continue;
      const index = row * size + col;
      const tone = 0.3 + 0.7 * along;
      const fringe = 1 - smoothstep(0.12, 0.32, density);
      field.cover[index] = density * (1 - fringe);
      field.tone[index] = tone;
      field.z[index] = 0.05 * density;
      field.dust[index] = fringe * mistWeight(density, tone);
    }
  }
  return field;
}

// --- The ribbon --------------------------------------------------------------

/**
 * A broad band of fine sand floating in a slow S, seen in perspective. It
 * turns about 60 degrees along its length, never far from face on, so it
 * keeps nearly the same width to both ends while the light travels along it,
 * brighter at the lower left, where its face turns to the light. Both faces
 * are lit. The long edges stay clean, and both square ends fade the same way
 * over their last 14 percent, by fewer grains only. It sits centred in the
 * box.
 *
 * Drawn by laying many points of the band into a grid twice as fine, the
 * nearest face winning, then each block of four fine cells becomes one cell,
 * so the edges are antialiased.
 */
function ribbon(size: number): Field {
  const field = makeField(size);
  const HALF = 0.14;
  const ALONG = 3200;
  const ACROSS = 480;
  const fine = size * 2;
  const depth = new Float32Array(fine * fine).fill(-Infinity);
  const fineTone = new Float32Array(fine * fine);
  const fineCover = new Float32Array(fine * fine);
  const spine = (u: number): Vec3 => [
    -0.47 + 1.0 * u,
    -0.28 + 0.56 * u + 0.12 * Math.sin(2 * Math.PI * u),
    0.24 * Math.sin(Math.PI * u),
  ];
  // Along the spine: its point and the band's cross direction.
  const centre = new Float64Array((ALONG + 3) * 3);
  const cross = new Float64Array((ALONG + 3) * 3);
  for (let i = -1; i <= ALONG + 1; i++) {
    const u = i / ALONG;
    const c = spine(u);
    const next = spine(u + 1e-4);
    let tx = next[0] - c[0];
    let ty = next[1] - c[1];
    let tz = next[2] - c[2];
    const tl = Math.hypot(tx, ty, tz);
    tx /= tl;
    ty /= tl;
    tz /= tl;
    // b1 lies in the picture plane across the spine, b2 = t x b1 completes the frame.
    const bl = Math.hypot(tx, ty);
    const b1x = -ty / bl;
    const b1y = tx / bl;
    const b2x = -tz * b1y;
    const b2y = tz * b1x;
    const b2z = tx * b1y - ty * b1x;
    const th = -0.5 + 1.05 * smoothstep(0.1, 0.9, u);
    const o = (i + 1) * 3;
    centre[o] = c[0];
    centre[o + 1] = c[1];
    centre[o + 2] = c[2];
    cross[o] = Math.cos(th) * b1x + Math.sin(th) * b2x;
    cross[o + 1] = Math.cos(th) * b1y + Math.sin(th) * b2y;
    cross[o + 2] = Math.sin(th) * b2z;
  }
  for (let i = 0; i <= ALONG; i++) {
    const u = i / ALONG;
    // The square ends thin out over the first and last 14 per cent.
    const ends = smoothstep(0, 0.14, u) * (1 - smoothstep(0.86, 1, u));
    if (ends <= 0) continue;
    const o = (i + 1) * 3;
    const before = i * 3;
    const after = (i + 2) * 3;
    for (let j = 0; j <= ACROSS; j++) {
      const w = ((j / ACROSS) * 2 - 1) * HALF;
      const px = centre[o]! + w * cross[o]!;
      const py = centre[o + 1]! + w * cross[o + 1]!;
      const pz = centre[o + 2]! + w * cross[o + 2]!;
      const col = Math.floor(((px + 1) / 2) * fine);
      const row = Math.floor(((1 - py) / 2) * fine);
      if (col < 0 || row < 0 || col >= fine || row >= fine) continue;
      const k = row * fine + col;
      if (pz <= depth[k]!) continue;
      // The surface's normal: across the band times along it, turned to face the viewer.
      const ux = centre[after]! - centre[before]! + w * (cross[after]! - cross[before]!);
      const uy = centre[after + 1]! - centre[before + 1]! + w * (cross[after + 1]! - cross[before + 1]!);
      const uz = centre[after + 2]! - centre[before + 2]! + w * (cross[after + 2]! - cross[before + 2]!);
      let nx = uy * cross[o + 2]! - uz * cross[o + 1]!;
      let ny = uz * cross[o]! - ux * cross[o + 2]!;
      let nz = ux * cross[o + 1]! - uy * cross[o]!;
      const nl = Math.hypot(nx, ny, nz) * (nz < 0 ? -1 : 1);
      nx /= nl;
      ny /= nl;
      nz /= nl;
      depth[k] = pz;
      fineTone[k] = 0.06 + 0.94 * Math.pow(lambert(nx, ny, nz, 0.25), 1.4);
      fineCover[k] = ends;
    }
  }
  for (let row = 0; row < size; row++) {
    for (let col = 0; col < size; col++) {
      let hits = 0;
      let cover = 0;
      let tone = 0;
      let z = 0;
      for (let k = 0; k < 4; k++) {
        const f = (row * 2 + (k >> 1)) * fine + col * 2 + (k & 1);
        if (depth[f] === -Infinity) continue;
        hits++;
        cover += fineCover[f]!;
        tone += fineTone[f]!;
        z += depth[f]!;
      }
      if (hits === 0) continue;
      const index = row * size + col;
      field.cover[index] = cover / 4;
      field.tone[index] = tone / hits;
      field.z[index] = z / hits;
    }
  }
  return field;
}

export function evaluatePicture(kind: PictureKind, size: number): Field {
  switch (kind) {
    case 'sphere':
      return sphere(size);
    case 'symbol':
      return symbol(size);
    case 'ring':
      return ring(size);
    case 'plume':
      return plume(size);
    case 'ribbon':
      return ribbon(size);
  }
}

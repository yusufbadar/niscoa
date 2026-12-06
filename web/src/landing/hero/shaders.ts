/**
 * Shaders for the hero grains. No vertex buffers: each grain's position is
 * worked out every frame from its homes in two pictures, the clock and a few
 * uniforms. Nothing is simulated step by step, so the motion is exact at any
 * frame rate, and pausing, reduced motion and captures are exact too.
 *
 * Every grain is the same white. A grain's brightness follows the light of
 * its picture smoothly, and edges, mist and dust fade out by transparency.
 * Grains are drawn into sRGB storage, so overlaps add up in linear light:
 * straight onto the ground colour in an sRGB drawing buffer where the
 * browser offers one, else into an sRGB texture that a last pass puts on the
 * ground colour.
 * Each grain is a box a whole number of device px wide (at least 2), blurred
 * over 1 px so it has a soft edge all round. Such a grain spreads exactly
 * the same light over the pixels wherever it sits, so slow motion glides
 * without stepping or twinkle, and its position is never rounded.
 */
import { HOLD_LEVELS } from './homes';
import { LIFE, POINTER_SAMPLES, RISE, SETTLE } from './pointer';

const glslFloat = (value: number): string => (Number.isInteger(value) ? value.toFixed(1) : String(value));

export const VERTEX_SHADER = /* glsl */ `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

uniform sampler2D uFrom;
uniform sampler2D uTo;
uniform sampler2D uCoverFrom; // where the picture left lies, 0 to 1 (see coverMap in homes.ts)
uniform sampler2D uCoverTo;   // the same for the picture arriving
uniform highp usampler2D uMatch; // for grain i, the home in the picture arriving that home i of the
                                 // picture left is paired with (see match.ts)
uniform int uMatched;      // 1 when a travel between two pictures uses that pairing
uniform uint uRowShift;    // log2 of the texture width
uniform float uFromCloud;  // 1 while gathering from the opening haze
uniform float uProgress;   // travel progress 0 to 1, 1 when settled
uniform float uTime;       // seconds on the piece's own clock
uniform vec4 uLookFrom;    // spray share, push, rim keep, mist breath of the picture left
uniform vec4 uLookTo;      // the same for the picture arriving (or held)
uniform vec2 uLine;        // where the dust starts to lift (x picture left, y arriving)
uniform float uGain;       // brightness of one grain
uniform vec2 uKeep;        // grains shown in the picture left and in the one arriving (the first n)
uniform vec2 uWind;        // spray direction in picture space (y up)
uniform vec2 uView;        // canvas size in CSS px
uniform vec3 uFrame;       // object centre x, y and CSS px per picture unit
uniform vec4 uBox;         // a grain fades to nothing at these lines: left, top, right, bottom (CSS px)
uniform float uFade;       // CSS px of that fade
uniform float uRadius;     // half a grain in CSS px
uniform float uPointSize;  // grain size in device px: the flat top plus 1
uniform vec4 uCamera;      // cos and sin of the yaw, cos and sin of the pitch
uniform uint uDropFrom;    // grains from this id on are fading out (the watchdog)
uniform vec2 uDrop;        // brightness factor of the grains fading out and of the rest
// The pointer's recent path, one column per slot of its pool (see
// pointer.ts): row 0 a piece of the path, x0, y0, x1, y1 (CSS px), row 1
// where it bends (CSS px, it runs start, bend, end) and its direction of
// motion, row 2 its strength (0 for an empty slot), when the pointer was at
// its start (s, the clock of uTime), the full stir (CSS px) and when the
// pointer was at its end (s). Only the column of a piece that changed is
// written: the stir is shaped by time here. Uploading every sample every
// frame made the browser wait for the GPU while the pointer moved (in
// Chrome with ANGLE on Metal, frame limit off: the 95th percentile frame
// went from about 3.5 ms to 6 ms with uniform arrays).
uniform sampler2D uPointer;
uniform vec3 uStir;        // 1 / (2 sigma^2), sigma the stir's spread across the path (CSS px), how
                           // far it fades in and out along the path at each end (CSS px), and the
                           // distance from the path past which it is nothing (CSS px)
uniform int uPointerCount; // live samples (the pool is visited only when some are)
uniform float uPushInv2;   // 1 / limit^2, the limit in CSS px: no grain is moved farther
uniform vec3 uLean;        // the whole object's lean x, y (CSS px) and turn (radians, clockwise on screen)

out float vLight;

const float PI = 3.14159265;
const float RADIUS = 0.62;      // the square every picture fills, half side
const float DIM = 0.3;          // brightness of a grain of tone 0 (tone 1 is full)
const float SPRAY_SHARE = 0.36; // share of the grains past the spray line that leave
const float SPRAY_REACH = 1.3;  // farthest trip, in radii
const float FLIGHT = 0.2;       // the opening gather: share of it each grain spends in the air
// A travel between two pictures (shares of the travel): every grain flies
// from a place in the old picture to a place in the new one.
const float LEAVE_OUT = 0.12;   // a grain whose old place the new picture does not fill sets off before this
const float LEAVE_IN = 0.5;     // any other grain, before this
const float LAND_OUT = 0.25;    // a grain whose new place the old picture did not fill lands in the last share this long
const float LAND_IN = 0.5;      // any other grain, in the last half
const float MIN_FLIGHT = 0.3;   // the shortest time in the air
const float THIN = 0.5;         // how much a grain on a long trip dims in mid air
const float THIN_OUT = 0.2;     // and one that leaves a place the new picture does not fill, more
const float DRIFT = 0.045;      // picture units, the sideways drift in mid air of a travel between pictures
const float ARC = 0.035;        // bow of a travel path, share of its length (0.4 to 1.6 times this per grain)
const float SCATTER = 0.03;     // picture units, a sideways drift mid flight that does not grow with the trip
const float CLOUD_SIGMA = 0.3;  // the opening haze: spread of its round Gaussian (picture units)
const float CLOUD_CUT = 0.956;  // share of that Gaussian inside 0.75 units, where it is cut
const float CLOUD_LIGHT = 0.18; // brightness of a haze grain against a held one

uint hash(uint x) {
  x ^= x >> 16;
  x *= 0x7feb352du;
  x ^= x >> 15;
  x *= 0x846ca68bu;
  x ^= x >> 16;
  return x;
}

// Sixteen random bytes per grain from four hashes, filled once in main().
uint gRandom[4];

void fillRandom(uint id) {
  uint h = hash(id * 0x9e3779b9u + 0x632be5abu);
  for (int i = 0; i < 4; i++) {
    gRandom[i] = h;
    h = hash(h + 0x85ebca6bu);
  }
}

// Random byte i of this grain as a number from 0 to 1.
float rb(int i) {
  return (float((gRandom[i >> 2] >> uint((i & 3) * 8)) & 255u) + 0.5) / 256.0;
}

// A full 24-bit random number from 0 to 1, where 256 steps would show.
float rf(uint id, uint salt) {
  return (float(hash(id * 0x2545f491u + salt) >> 8) + 0.5) / 16777216.0;
}

ivec2 texel(uint index) {
  uint width = 1u << uRowShift;
  return ivec2(int(index & (width - 1u)), int(index >> uRowShift));
}

vec4 home(sampler2D tex, uint index) {
  return texelFetch(tex, texel(index), 0);
}

// The opening haze: a soft round cloud, densest in the middle and thinning
// smoothly outward, with no hole, no lobes and no edge (main() also fades
// its grains out toward 0.75 units).
vec4 cloud(uint id) {
  float a = rf(id, 0x1b873593u) * 2.0 * PI;
  float u = rf(id, 0xcc9e2d51u);
  // The radius a share u of the grains lies within, for a round Gaussian cut at 0.75.
  float r = CLOUD_SIGMA * sqrt(-2.0 * log(1.0 - u * CLOUD_CUT));
  return vec4(cos(a) * r, sin(a) * r * 0.9, 0.0, 0.2);
}

// One grain of a held picture: its place (xyz), its tone (w) and, in
// 'light', how much of it shows. Some grains on the windward side drift out
// along the wind, each on its own slow loop of 10 to 16 s: they fade in at
// home, ease out over about 70 percent of the loop while they thin out by
// transparency, come back unseen and start again, so nothing pops and no
// grain hurries. Mist grains breathe slowly. Nothing else moves.
// A home's w packs the tone (0 to 1), plus 2 for a mist grain, plus 4 times
// the grain's hold level (see homes.ts).
vec4 held(vec4 h, vec4 look, float line, out float light) {
  light = 1.0;
  float level = floor(h.w * 0.25);
  float rest = h.w - 4.0 * level;
  float mist = step(1.5, rest);
  vec3 p = h.xyz;
  float tone = rest - 2.0 * mist;
  if (look.x > 0.0) {
    float past = dot(p.xy, uWind) / RADIUS + (rb(2) - 0.5) * 0.18;
    float pick = step(rb(13), SPRAY_SHARE * look.x) * smoothstep(line, line + 0.5, past);
    // On a curved rim the grains right at the silhouette stay, so the rim
    // reads as a clean line while the dust lifts off just inside it.
    pick *= 1.0 - look.z * level * ${glslFloat(1 / HOLD_LEVELS)};
    if (pick > 0.0) {
      float period = 10.0 + 6.0 * rb(3);
      float phase = fract(uTime / period + rb(4));
      float g = clamp((phase - 0.1) / 0.9, 0.0, 1.0);
      float away = smoothstep(0.0, 0.8, g) * (1.0 - smoothstep(0.82, 1.0, g));
      float r = rb(5);
      float reach = RADIUS * SPRAY_REACH * pick * (0.25 + 0.75 * r * r);
      vec2 dir = normalize(uWind + vec2(-uWind.y, uWind.x) * (rb(6) - 0.5) * 0.8);
      p.xy += dir * reach * away;
      light = smoothstep(0.0, 0.1, phase) * (1.0 - smoothstep(0.1, 0.8, g));
    }
  }
  if (mist > 0.0 && look.w > 0.0) {
    float b = sin(uTime * (2.0 * PI / 11.0) + rb(14) * 1.4);
    p.xy *= 1.0 + 0.035 * look.w * b;
    light *= 1.0 + 0.12 * look.w * b;
  }
  return vec4(p, tone);
}

// Pointer: a soft stir, as of a spoon drawn slowly through a liquid. Along
// the pointer's recent path the grains drift a little with its motion, and a
// little way out to each side they drift back, so the cloud turns in two
// slow eddies, one each side of the path. The stir is the curl of smooth
// stream functions (see stirHalf), so it has no divergence: it never opens a
// lane or packs grains into a ridge, and neighbouring grains move nearly the
// same way. Each half of a piece of the path rises over STIR_RISE s from
// when the pointer passed its middle and settles back over STIR_SETTLE s, as
// envelope() in pointer.ts.
const float STIR_RISE = ${glslFloat(RISE)};
const float STIR_SETTLE = ${glslFloat(SETTLE)};
const float STIR_LIFE = ${glslFloat(LIFE)};

// The envelope at this age.
float stirEnvelope(float age) {
  float a = clamp(age / STIR_RISE, 0.0, 1.0);
  float b = clamp((age - STIR_RISE) / STIR_SETTLE, 0.0, 1.0);
  return a * a * (3.0 - 2.0 * a) * (1.0 - b * b * (3.0 - 2.0 * b));
}

// A quintic step from 0 to 1 and its slope.
float stirStep(float t) {
  return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}
float stirSlope(float t) {
  float m = t * (1.0 - t);
  return 30.0 * m * m;
}

// The stir of one straight half of a piece of path, from a to b, n long, at
// strength s. In the half's own frame (u along it, v across it) the stream
// function is psi = s v G(v) E(u). G is a Gaussian across the path and E
// fades the band in and out over uStir.y at the half's ends, so the halves
// of a stroke join into one even band. The stir is d psi / dv along the
// half minus d psi / du across it: forward on the path, slightly back past
// one sigma to each side, and a little across where the band begins or
// ends. Both are smooth everywhere, also across the half's ends, so the
// stir has no seam. s is one number for the whole half: a strength that
// changed along the half would turn the grains sideways where it changed
// fastest, which on a slow stroke is a short way behind the pointer, and
// they would part there.
vec2 stirHalf(vec2 css, vec2 a, vec2 b, float n, float s) {
  if (n < 0.5 || s <= 0.0) return vec2(0.0);
  vec2 along = (b - a) / n;
  vec2 across = vec2(-along.y, along.x);
  vec2 r = css - a;
  float u = dot(r, along);
  float v = dot(r, across);
  float fade = uStir.y;
  if (u < -fade || u > n + fade || abs(v) > uStir.z) return vec2(0.0);
  float p = clamp((u + fade) / (2.0 * fade), 0.0, 1.0);
  float q = clamp((u - n + fade) / (2.0 * fade), 0.0, 1.0);
  float e = stirStep(p) - stirStep(q);
  float de = (stirSlope(p) - stirSlope(q)) / (2.0 * fade);
  float h = v * v * uStir.x;
  float g = exp(-h) * s;
  return along * (g * (1.0 - 2.0 * h) * e) - across * (v * g * de);
}

// Pointer sample i: adds the stir of both halves of its piece at this grain.
void stirFrom(int i, vec2 css, inout vec2 stir) {
  vec4 made = texelFetch(uPointer, ivec2(i, 2), 0);
  // An empty slot, or a piece settled all along.
  if (made.x <= 0.0 || uTime - made.w >= STIR_LIFE) return;
  vec4 seg = texelFetch(uPointer, ivec2(i, 0), 0);
  vec2 bend = texelFetch(uPointer, ivec2(i, 1), 0).xy;
  float n1 = distance(seg.xy, bend);
  float n2 = distance(bend, seg.zw);
  // When the pointer was at the bend, by length along the piece.
  float at = mix(made.y, made.w, n1 / max(n1 + n2, 1e-3));
  // Each half by when the pointer passed its middle.
  float s1 = made.x * stirEnvelope(uTime - 0.5 * (made.y + at));
  float s2 = made.x * stirEnvelope(uTime - 0.5 * (at + made.w));
  if (s1 + s2 <= 0.0) return;
  stir += made.z * (stirHalf(css, seg.xy, bend, n1, s1) + stirHalf(css, bend, seg.zw, n2, s2));
}

float quintic(float t) {
  return t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
}

void hide() {
  gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
  gl_PointSize = 1.0;
  vLight = 0.0;
}

void main() {
  uint id = uint(gl_VertexID);
  float fid = float(id);
  bool moving = uProgress < 1.0;
  bool cloudy = uFromCloud > 0.5;
  // Grain i has home i in a held picture. In a travel from one picture to
  // another it leaves home i of the old picture for the home of the new one
  // it is paired with, so every grain moves a short way and neighbours move
  // nearly alike (see match.ts). Every picture has a home for every grain,
  // also for those it does not show (see homes.ts).
  uint slot = moving && !cloudy && uMatched == 1 ? texelFetch(uMatch, texel(id), 0).r : id;
  // A picture with less area shows fewer grains (the first homes), so every
  // picture has the same grain. Grains in neither picture do no work.
  bool inFrom = moving && fid < uKeep.x;
  bool inTo = float(slot) < uKeep.y;
  if (!inFrom && !inTo) {
    hide();
    return;
  }
  // A home's own randoms (its dust and mist) go with the home, so a travel
  // ends exactly on the held picture.
  fillRandom(slot);
  float light;
  vec4 g = held(home(uTo, slot), uLookTo, uLine.y, light);
  vec3 p = g.xyz;
  float tone = g.w;
  light *= inTo ? uGain : 0.0;
  float pushScale = uLookTo.y;

  // The watchdog's cross fade (below) follows the home too.
  float dropShare = 1.0;

  if (moving) {
    fillRandom(id);
    float lightFrom = 0.0;
    vec4 f = cloudy ? cloud(id) : held(home(uFrom, id), uLookFrom, uLine.x, lightFrom);
    // The haze fades in as it starts to gather, and thins out toward its edge.
    if (cloudy) lightFrom = CLOUD_LIGHT * smoothstep(0.0, 0.3, uProgress) * (1.0 - smoothstep(0.35, 0.75, length(f.xy)));
    lightFrom *= inFrom ? uGain : 0.0;
    vec3 d = p - f.xyz;
    float trip = length(d.xy);
    // The opening gather: each grain sets off at its own time and makes a
    // short trip.
    float begin = rb(12) * (1.0 - FLIGHT);
    float end = begin + FLIGHT;
    float thin = 0.45;
    float drift = SCATTER;
    float rise = 1.0;
    if (!cloudy) {
      // Between two pictures every grain flies from its home in the old one
      // to its home in the new one, a grain only the old picture shows
      // fading out on the way and one only the new picture shows fading in,
      // so the old picture flows into the new one and the light never drops
      // to an empty stage. A grain leaves early where the new picture will
      // not be, and lands late where the old picture was not, so the parts
      // of the old picture outside the new one have broken up before the new
      // one's own outline forms: no hard edge of one shows around the other.
      // Grains on the windward side go a little sooner. A grain on a long
      // trip thins out in the air, so the streams read as dust.
      float outFrom = 1.0 - texture(uCoverTo, f.xy * 0.5 + 0.5).r;
      float outTo = 1.0 - texture(uCoverFrom, p.xy * 0.5 + 0.5).r;
      float sweep = clamp(0.5 + 0.5 * dot(f.xy, uWind) / RADIUS, 0.0, 1.0);
      begin = mix(rf(id, 0x9e3779b1u), 1.0 - sweep, 0.3) * mix(LEAVE_IN, LEAVE_OUT, outFrom);
      end = 1.0 - rf(id, 0x7f4a7c15u) * mix(LAND_IN, LAND_OUT, outTo);
      float span = max(end - begin, MIN_FLIGHT);
      begin = clamp(0.5 * (begin + end - span), 0.0, 1.0 - span);
      end = begin + span;
      thin = THIN * smoothstep(0.05, 0.4, trip) + THIN_OUT * outFrom;
      drift = DRIFT;
      rise = 0.6;
    }
    float local = clamp((uProgress - begin) / (end - begin), 0.0, 1.0);
    float e = quintic(local);
    // A low bow off the straight path, to a side of the grain's own and of a
    // size of its own, plus a small drift that does not grow with the trip,
    // so neighbours that travel together spread apart and the streams of
    // grains overlap instead of leaving seams between them.
    float angle = rf(id, 0x68e31da4u) * 2.0 * PI;
    vec3 side = normalize(cross(d + vec3(0.0, 0.0, 1e-4), vec3(cos(angle), sin(angle), 0.6)) + 1e-5);
    float bow = ARC * (0.4 + 1.2 * rb(8)) * length(d) + drift * rb(11);
    // Between pictures the drift grows soon after a grain sets off, so where
    // neighbours part the gap fills with dust instead of opening as a crack.
    p = mix(f.xyz, p, e) + side * sin(PI * pow(e, rise)) * bow;
    // The light follows the distance travelled.
    bool both = cloudy || (inFrom && inTo);
    if (both) light = mix(lightFrom, light, e) * (1.0 - thin * sin(PI * e));
    else if (inFrom) light = lightFrom * (1.0 - smoothstep(0.0, 0.8, e));
    else light *= smoothstep(0.1, 0.9, e);
    tone = both ? mix(f.w, tone, e) : inFrom ? f.w : tone;
    dropShare = e;
    pushScale = mix(cloudy ? uLookTo.y : uLookFrom.y, pushScale, e);
  }

  // The watchdog's cross fade: grains past the new count fade out while the
  // rest brighten, so the tone never jumps.
  light *= mix(id >= uDropFrom ? uDrop.x : uDrop.y, slot >= uDropFrom ? uDrop.x : uDrop.y, dropShare);
  // One white for every grain: brighter where the picture is lit.
  light *= DIM + (1.0 - DIM) * tone;

  if (light < 0.002) {
    hide();
    return;
  }

  // Camera: a very slow sway, never from input.
  p = vec3(uCamera.x * p.x + uCamera.y * p.z, p.y, -uCamera.y * p.x + uCamera.x * p.z);
  p = vec3(p.x, uCamera.z * p.y - uCamera.w * p.z, uCamera.w * p.y + uCamera.z * p.z);
  float persp = 6.0 / (6.0 - p.z);
  vec2 css = uFrame.xy + vec2(p.x, -p.y) * uFrame.z * persp;

  // Pointer: a soft stir round its recent path (see stirHalf). Every grain
  // takes the same stir at its place, so the cloud moves as one gently
  // stirred liquid and never parts. The halves and pieces of a stroke add up
  // to one even band, and the sum is still free of divergence. A stroke that
  // circles back over the same grains adds to the stir, and a soft limit
  // keeps that small. No springs, no velocity. Only live samples are
  // visited, and none at all while the pointer rests.
  if (uPointerCount > 0) {
    // The whole object leans and turns a pixel or two with the stroke.
    vec2 home = css;
    vec2 off = css - uFrame.xy;
    css = uFrame.xy + uLean.xy + off + uLean.z * vec2(-off.y, off.x);
    vec2 stir = vec2(0.0);
    for (int s = 0; s < ${POINTER_SAMPLES}; s++) stirFrom(s, css, stir);
    // Each grain follows the stir rather than stepping straight along it:
    // the stir again, half way along. A straight step along a swirl carries
    // every grain outward a little and thins the swirl's middle. This keeps
    // the grains as dense as they were.
    vec2 mid = css + (0.5 * pushScale) * stir;
    stir = vec2(0.0);
    for (int s = 0; s < ${POINTER_SAMPLES}; s++) stirFrom(s, mid, stir);
    // A soft limit on the whole move, lean and turn included: about linear
    // for small moves, never past the limit.
    vec2 move = css - home + stir * pushScale;
    float q = dot(move, move) * uPushInv2;
    css = home + move * inversesqrt(sqrt(1.0 + q * q));
  }

  // Fade to nothing before the clear zone around the header, the words and
  // the canvas edges.
  float inside = min(min(css.x - uBox.x, uBox.z - css.x), min(css.y - uBox.y, uBox.w - css.y)) - uRadius;
  light *= smoothstep(0.0, uFade, inside);
  if (light < 0.002) {
    hide();
    return;
  }

  gl_PointSize = uPointSize;
  vLight = min(light, 1.0);
  vec2 clip = css / uView * 2.0 - 1.0;
  gl_Position = vec4(clip.x, -clip.y, 0.0, 1.0);
}
`;

export const FRAGMENT_SHADER = /* glsl */ `#version 300 es
precision mediump float;

uniform float uHalf; // half the grain size in device px
uniform vec3 uTint;  // linear: the grains' colour on the ground, or white into the light texture

in float vLight;
out vec4 outColor;

void main() {
  // Flat top, then 1 px down to nothing at the edge, on each axis: the same
  // total light wherever the grain sits on the pixel grid.
  vec2 t = clamp(uHalf * (1.0 - abs(gl_PointCoord * 2.0 - 1.0)), 0.0, 1.0);
  float light = vLight * t.x * t.y;
  // Premultiplied and blended over what is there in linear light, so each
  // grain moves the colour a share 'light' of the way to its tint. Into the
  // light texture (white) that is a "screen" of the grains' light.
  outColor = vec4(uTint * light, light);
}
`;

/** One triangle that covers the canvas. */
export const COMPOSE_VERTEX_SHADER = /* glsl */ `#version 300 es
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
`;

/** Puts the grains' light on the ground colour and encodes it for the canvas. */
export const COMPOSE_FRAGMENT_SHADER = /* glsl */ `#version 300 es
precision highp float;

uniform sampler2D uScene;
uniform vec3 uGround; // linear
uniform vec3 uLit;    // linear, the grains' one colour (#f5f5f7)

out vec4 outColor;

vec3 encode(vec3 c) {
  return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
}

void main() {
  vec3 light = texelFetch(uScene, ivec2(gl_FragCoord.xy), 0).rgb;
  outColor = vec4(encode(uGround + light * (uLit - uGround)), 1.0);
}
`;

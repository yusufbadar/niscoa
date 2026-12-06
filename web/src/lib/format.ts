/**
 * Decimal-string helpers.
 *
 * Prices, quantities and balances are fixed-point integers at 10^-8 in the Rust
 * core and travel as decimal strings in JSON (ARCHITECTURE.md, rule 4). Money
 * never passes through a JavaScript `number` here: every helper works on the
 * digits of the string, and uses `BigInt` where a carry or a product is needed.
 *
 * Two kinds of function:
 *   - strict ones (normalizeDecimal, roundDecimal, compareDecimal, the arithmetic
 *     and the fixed-point conversions) throw a TypeError on a malformed string;
 *   - display ones (formatDecimal, formatCompact, formatPercent) never throw:
 *     a missing or malformed value renders as NO_VALUE.
 */

/** Fraction digits of the core's fixed-point numbers (SCALE = 10^8). */
export const SCALE_DIGITS = 8;

/** What display helpers return for a missing or malformed value. */
export const NO_VALUE = '—';

/**
 * How to drop digits.
 *   down       toward zero (truncate)
 *   up         away from zero
 *   half-even  to nearest, ties to the even digit (the core's `Rounding::HalfEven`)
 *   half-up    to nearest, ties away from zero
 */
export type Rounding = 'down' | 'up' | 'half-even' | 'half-up';

/** A decimal split into sign, integer digits and fraction digits. `int` is never empty. */
interface Parts {
  negative: boolean;
  int: string;
  frac: string;
}

const DECIMAL = /^([+-])?(?:(\d+)(?:\.(\d*))?|\.(\d+))(?:[eE]([+-]?\d+))?$/;
const NON_ZERO = /[1-9]/;
/** Exponents beyond this are rejected instead of allocating huge strings. */
const MAX_EXPONENT = 512;

function stripLeadingZeros(digits: string): string {
  return digits.replace(/^0+(?=\d)/, '') || '0';
}

/** Moves the decimal point `places` digits to the right (negative: to the left). */
function shift(parts: Parts, places: number): Parts {
  let { int, frac } = parts;
  if (places > 0) {
    const padded = frac.padEnd(places, '0');
    int += padded.slice(0, places);
    frac = padded.slice(places);
  } else if (places < 0) {
    const padded = int.padStart(-places, '0');
    frac = padded.slice(padded.length + places) + frac;
    int = padded.slice(0, padded.length + places);
  }
  return { negative: parts.negative, int: stripLeadingZeros(int), frac };
}

function parse(value: string): Parts | null {
  const match = DECIMAL.exec(value);
  if (!match) return null;
  const sign = match[1];
  const parts: Parts = { negative: false, int: match[2] ?? '0', frac: match[3] ?? match[4] ?? '' };
  // The exponent is a count of digits, not an amount, so a JS integer is fine here.
  const exponent = match[5] === undefined ? 0 : Number(match[5]);
  if (Math.abs(exponent) > MAX_EXPONENT) return null;
  const shifted = shift(parts, exponent);
  shifted.negative = sign === '-' && NON_ZERO.test(shifted.int + shifted.frac);
  return shifted;
}

function parseStrict(value: string): Parts {
  const parts = typeof value === 'string' ? parse(value) : null;
  if (!parts) throw new TypeError(`not a decimal string: ${JSON.stringify(value)}`);
  return parts;
}

function join(parts: Parts): string {
  return `${parts.negative ? '-' : ''}${parts.int}${parts.frac ? `.${parts.frac}` : ''}`;
}

function trimmed(parts: Parts): Parts {
  return { ...parts, frac: parts.frac.replace(/0+$/, '') };
}

function checkPlaces(places: number, name: string): void {
  if (!Number.isInteger(places) || places < 0) {
    throw new RangeError(`${name} must be a non-negative integer, got ${places}`);
  }
}

/** Rounds to exactly `places` fraction digits (pads with zeros when there are fewer). */
function round(parts: Parts, places: number, rounding: Rounding): Parts {
  if (parts.frac.length <= places) {
    return { ...parts, frac: parts.frac.padEnd(places, '0') };
  }
  const dropped = parts.frac.slice(places);
  let magnitude = BigInt(parts.int + parts.frac.slice(0, places));
  const first = dropped.charCodeAt(0) - 48;
  let increment: boolean;
  switch (rounding) {
    case 'down':
      increment = false;
      break;
    case 'up':
      increment = NON_ZERO.test(dropped);
      break;
    case 'half-up':
      increment = first >= 5;
      break;
    case 'half-even':
      increment = first > 5 || (first === 5 && (NON_ZERO.test(dropped.slice(1)) || (magnitude & 1n) === 1n));
      break;
  }
  if (increment) magnitude += 1n;
  const digits = magnitude.toString().padStart(places + 1, '0');
  return {
    negative: parts.negative && magnitude !== 0n,
    int: digits.slice(0, digits.length - places),
    frac: places === 0 ? '' : digits.slice(digits.length - places),
  };
}

function toScaled(parts: Parts, scale: number): bigint {
  const magnitude = BigInt(parts.int + parts.frac.padEnd(scale, '0'));
  return parts.negative ? -magnitude : magnitude;
}

function fromScaled(raw: bigint, scale: number): Parts {
  const negative = raw < 0n;
  const digits = (negative ? -raw : raw).toString().padStart(scale + 1, '0');
  return trimmed({
    negative,
    int: digits.slice(0, digits.length - scale),
    frac: scale === 0 ? '' : digits.slice(digits.length - scale),
  });
}

function group(int: string, separator: string): string {
  return int.replace(/\B(?=(\d{3})+(?!\d))/g, separator);
}

// ---------------------------------------------------------------------------
// Strict helpers
// ---------------------------------------------------------------------------

/** True for strings such as "12", "-0.5", ".5", "1e-8". No spaces, no separators. */
export function isDecimal(value: unknown): value is string {
  return typeof value === 'string' && parse(value) !== null;
}

/**
 * Canonical plain form: no exponent, no leading zeros, no trailing fraction
 * zeros, no "+" and no "-0". This is the form the Rust `Display` impls print.
 */
export function normalizeDecimal(value: string): string {
  return join(trimmed(parseStrict(value)));
}

/** Drops trailing zeros of the fraction: "1.2300" gives "1.23", "5.000" gives "5". */
export function trimZeros(value: string): string {
  return normalizeDecimal(value);
}

/** Thousands separators in the integer part: "1234567.891" gives "1,234,567.891". */
export function groupDigits(value: string, separator = ','): string {
  const parts = parseStrict(value);
  return join({ ...parts, int: group(parts.int, separator) });
}

/** Rounds to exactly `places` fraction digits: roundDecimal("2.5", 0) gives "2". */
export function roundDecimal(value: string, places: number, rounding: Rounding = 'half-even'): string {
  checkPlaces(places, 'places');
  return join(round(parseStrict(value), places, rounding));
}

/** Multiplies by 10^places by moving the decimal point: shiftDecimal("0.0123", 2) gives "1.23". */
export function shiftDecimal(value: string, places: number): string {
  if (!Number.isInteger(places)) throw new RangeError(`places must be an integer, got ${places}`);
  const shifted = trimmed(shift(parseStrict(value), places));
  shifted.negative = shifted.negative && NON_ZERO.test(shifted.int + shifted.frac);
  return join(shifted);
}

/** -1 when a < b, 0 when equal, 1 when a > b. "1.0" and "1" are equal. */
export function compareDecimal(a: string, b: string): -1 | 0 | 1 {
  const x = trimmed(parseStrict(a));
  const y = trimmed(parseStrict(b));
  const scale = Math.max(x.frac.length, y.frac.length);
  const left = toScaled(x, scale);
  const right = toScaled(y, scale);
  return left < right ? -1 : left > right ? 1 : 0;
}

export function isZero(value: string): boolean {
  const parts = parseStrict(value);
  return !NON_ZERO.test(parts.int + parts.frac);
}

export function isNegative(value: string): boolean {
  return parseStrict(value).negative;
}

/** Exact sum. */
export function addDecimal(a: string, b: string): string {
  const x = parseStrict(a);
  const y = parseStrict(b);
  const scale = Math.max(x.frac.length, y.frac.length);
  return join(fromScaled(toScaled(x, scale) + toScaled(y, scale), scale));
}

/** Exact difference, a minus b. */
export function subDecimal(a: string, b: string): string {
  const x = parseStrict(a);
  const y = parseStrict(b);
  const scale = Math.max(x.frac.length, y.frac.length);
  return join(fromScaled(toScaled(x, scale) - toScaled(y, scale), scale));
}

/** Exact product. Round the result with roundDecimal when a fixed scale is needed. */
export function mulDecimal(a: string, b: string): string {
  const x = parseStrict(a);
  const y = parseStrict(b);
  const scale = x.frac.length + y.frac.length;
  return join(fromScaled(toScaled(x, x.frac.length) * toScaled(y, y.frac.length), scale));
}

/**
 * A decimal string as the raw fixed-point integer: toFixedPoint("1.5") is 150000000n.
 * Exact, like the core's `parse_fixed`: a value with more than `scale` significant
 * fraction digits throws a RangeError instead of being rounded.
 */
export function toFixedPoint(value: string, scale: number = SCALE_DIGITS): bigint {
  checkPlaces(scale, 'scale');
  const parts = trimmed(parseStrict(value));
  if (parts.frac.length > scale) {
    throw new RangeError(`${JSON.stringify(value)} has more than ${scale} fraction digits`);
  }
  return toScaled(parts, scale);
}

/** A raw fixed-point integer as a plain decimal string: fromFixedPoint(150000000n) is "1.5". */
export function fromFixedPoint(raw: bigint, scale: number = SCALE_DIGITS): string {
  checkPlaces(scale, 'scale');
  return join(fromScaled(raw, scale));
}

// ---------------------------------------------------------------------------
// Display helpers
// ---------------------------------------------------------------------------

export interface FormatOptions {
  /** Exact number of fraction digits. Shorthand for minPlaces = maxPlaces. */
  places?: number;
  /** Pad the fraction with zeros up to this many digits. Default 0. */
  minPlaces?: number;
  /** Round the fraction to at most this many digits. Default: keep every digit. */
  maxPlaces?: number;
  /** Default 'half-even'. */
  rounding?: Rounding;
  /** Thousands separators in the integer part. Default true. */
  group?: boolean;
  /** 'always' puts "+" in front of positive values. Default 'auto' (only "-"). */
  sign?: 'auto' | 'always';
}

function render(parts: Parts, options: FormatOptions): string {
  const min = options.places ?? options.minPlaces ?? 0;
  const max = options.places ?? options.maxPlaces ?? Number.POSITIVE_INFINITY;
  checkPlaces(min, 'minPlaces');
  if (max !== Number.POSITIVE_INFINITY) checkPlaces(max, 'maxPlaces');
  if (max < min) throw new RangeError(`maxPlaces (${max}) is below minPlaces (${min})`);

  let out = parts;
  if (out.frac.length > max) out = round(out, max, options.rounding ?? 'half-even');
  const frac = out.frac.replace(/0+$/, '').padEnd(min, '0');
  const zero = !NON_ZERO.test(out.int + frac);
  const negative = out.negative && !zero;
  const int = options.group === false ? out.int : group(out.int, ',');
  const sign = negative ? '-' : options.sign === 'always' && !zero ? '+' : '';
  return `${sign}${int}${frac ? `.${frac}` : ''}`;
}

/**
 * A decimal string for display.
 *
 *   formatDecimal("1234567.5")                    "1,234,567.5"
 *   formatDecimal("97000.1", { places: 2 })       "97,000.10"
 *   formatDecimal("0.123456789", { maxPlaces: 4 }) "0.1235"
 *   formatDecimal("12", { sign: 'always' })       "+12"
 */
export function formatDecimal(value: string | null | undefined, options: FormatOptions = {}): string {
  const parts = typeof value === 'string' ? parse(value) : null;
  return parts ? render(parts, options) : NO_VALUE;
}

const COMPACT_UNITS = ['', 'K', 'M', 'B', 'T'] as const;

export interface CompactOptions {
  /** Fraction digits shown with a unit: "1.25M". Default 2. */
  places?: number;
  /** Largest number of fraction digits for values under 1,000, zeros trimmed. Default 4. */
  smallPlaces?: number;
  /** Default 'half-even'. */
  rounding?: Rounding;
}

/**
 * Compact volume: "1532.4" gives "1.53K", "2500000" gives "2.50M", "0.01530" gives "0.0153".
 * Units are K (10^3), M (10^6), B (10^9) and T (10^12).
 */
export function formatCompact(value: string | null | undefined, options: CompactOptions = {}): string {
  const parts = typeof value === 'string' ? parse(value) : null;
  if (!parts) return NO_VALUE;
  const places = options.places ?? 2;
  const smallPlaces = options.smallPlaces ?? 4;
  const rounding = options.rounding ?? 'half-even';
  checkPlaces(places, 'places');
  checkPlaces(smallPlaces, 'smallPlaces');

  const last = COMPACT_UNITS.length - 1;
  let unit = Math.min(Math.floor((parts.int.length - 1) / 3), last);
  let scaled = round(shift(parts, -3 * unit), unit === 0 ? smallPlaces : places, rounding);
  // Rounding can carry into the next unit: 999,999 is "1.00M", not "1,000.00K".
  if (scaled.int.length > 3 && unit < last) {
    unit += 1;
    scaled = round(shift(parts, -3 * unit), places, rounding);
  }
  return unit === 0
    ? render(scaled, { minPlaces: 0 })
    : `${render(scaled, { places })}${COMPACT_UNITS[unit]}`;
}

export interface PercentOptions {
  /** Fraction digits. Default 2. */
  places?: number;
  /** Default 'half-even'. */
  rounding?: Rounding;
  /** 'always' puts "+" in front of positive values. Default 'auto'. */
  sign?: 'auto' | 'always';
}

/**
 * A ratio as a percentage: "0.0123" gives "1.23%", and with `sign: 'always'`, "+1.23%".
 * The input is a fraction of one, so "1" is "100.00%".
 */
export function formatPercent(ratio: string | null | undefined, options: PercentOptions = {}): string {
  const parts = typeof ratio === 'string' ? parse(ratio) : null;
  if (!parts) return NO_VALUE;
  const places = options.places ?? 2;
  checkPlaces(places, 'places');
  const percent = round(shift(parts, 2), places, options.rounding ?? 'half-even');
  return `${render(percent, { places, sign: options.sign ?? 'auto' })}%`;
}

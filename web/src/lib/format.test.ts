import { describe, expect, it } from 'vitest';
import {
  NO_VALUE,
  SCALE_DIGITS,
  addDecimal,
  compareDecimal,
  formatCompact,
  formatDecimal,
  formatPercent,
  fromFixedPoint,
  groupDigits,
  isDecimal,
  isNegative,
  isZero,
  mulDecimal,
  normalizeDecimal,
  roundDecimal,
  shiftDecimal,
  subDecimal,
  toFixedPoint,
  trimZeros,
} from './format';

describe('isDecimal', () => {
  it('accepts plain and exponent forms', () => {
    for (const value of ['0', '12', '-0.5', '+3.25', '.5', '5.', '1e-8', '2.5E3', '000123.4500']) {
      expect(isDecimal(value), value).toBe(true);
    }
  });

  it('rejects everything else', () => {
    for (const value of ['', '.', '-', '1,000', ' 1', '1 ', '0x10', 'NaN', 'Infinity', '1.2.3', '1e', 'abc', '1e9999']) {
      expect(isDecimal(value), JSON.stringify(value)).toBe(false);
    }
    expect(isDecimal(12)).toBe(false);
    expect(isDecimal(null)).toBe(false);
    expect(isDecimal(undefined)).toBe(false);
  });
});

describe('normalizeDecimal and trimZeros', () => {
  it('prints the canonical plain form', () => {
    expect(normalizeDecimal('000123.4500')).toBe('123.45');
    expect(normalizeDecimal('5.000')).toBe('5');
    expect(normalizeDecimal('.5')).toBe('0.5');
    expect(normalizeDecimal('5.')).toBe('5');
    expect(normalizeDecimal('+7')).toBe('7');
    expect(normalizeDecimal('-0.0')).toBe('0');
    expect(normalizeDecimal('-0.10')).toBe('-0.1');
  });

  it('expands exponents without losing digits', () => {
    expect(normalizeDecimal('1e-8')).toBe('0.00000001');
    expect(normalizeDecimal('1.5e-7')).toBe('0.00000015');
    expect(normalizeDecimal('2.5E3')).toBe('2500');
    expect(normalizeDecimal('123.456e2')).toBe('12345.6');
    expect(normalizeDecimal('-12345e-2')).toBe('-123.45');
  });

  it('keeps digits a float would lose', () => {
    expect(normalizeDecimal('0.1234567890123456789012345678')).toBe('0.1234567890123456789012345678');
    expect(normalizeDecimal('340282366920938463463374607431768211455')).toBe('340282366920938463463374607431768211455');
  });

  it('trimZeros drops trailing fraction zeros only', () => {
    expect(trimZeros('1.2300')).toBe('1.23');
    expect(trimZeros('1200')).toBe('1200');
    expect(trimZeros('0.000')).toBe('0');
  });

  it('throws on malformed input', () => {
    expect(() => normalizeDecimal('1,000')).toThrow(TypeError);
    expect(() => normalizeDecimal('')).toThrow(TypeError);
    // @ts-expect-error numbers are not accepted: money never passes through a float
    expect(() => normalizeDecimal(1.5)).toThrow(TypeError);
  });
});

describe('groupDigits', () => {
  it('groups the integer part in threes', () => {
    expect(groupDigits('1')).toBe('1');
    expect(groupDigits('123')).toBe('123');
    expect(groupDigits('1234')).toBe('1,234');
    expect(groupDigits('1234567.891')).toBe('1,234,567.891');
    expect(groupDigits('-1234567')).toBe('-1,234,567');
  });

  it('leaves the fraction alone and takes another separator', () => {
    expect(groupDigits('1234.56789')).toBe('1,234.56789');
    expect(groupDigits('1234567', ' ')).toBe('1 234 567');
  });
});

describe('roundDecimal', () => {
  it('pads when there are fewer digits than asked', () => {
    expect(roundDecimal('1.5', 3)).toBe('1.500');
    expect(roundDecimal('7', 2)).toBe('7.00');
  });

  it('rounds half to even by default', () => {
    expect(roundDecimal('0.5', 0)).toBe('0');
    expect(roundDecimal('1.5', 0)).toBe('2');
    expect(roundDecimal('2.5', 0)).toBe('2');
    expect(roundDecimal('2.51', 0)).toBe('3');
    expect(roundDecimal('1.005', 2)).toBe('1.00');
    expect(roundDecimal('1.015', 2)).toBe('1.02');
    expect(roundDecimal('1.0050000001', 2)).toBe('1.01');
  });

  it('supports the other modes', () => {
    expect(roundDecimal('2.5', 0, 'half-up')).toBe('3');
    expect(roundDecimal('-2.5', 0, 'half-up')).toBe('-3');
    expect(roundDecimal('1.999', 2, 'down')).toBe('1.99');
    expect(roundDecimal('-1.999', 2, 'down')).toBe('-1.99');
    expect(roundDecimal('1.001', 2, 'up')).toBe('1.01');
    expect(roundDecimal('1.000', 2, 'up')).toBe('1.00');
    expect(roundDecimal('-1.001', 2, 'up')).toBe('-1.01');
  });

  it('carries across the decimal point', () => {
    expect(roundDecimal('9.999', 2)).toBe('10.00');
    expect(roundDecimal('999.9996', 3)).toBe('1000.000');
    expect(roundDecimal('0.99999999', 4)).toBe('1.0000');
  });

  it('never prints a negative zero', () => {
    expect(roundDecimal('-0.001', 2)).toBe('0.00');
    expect(roundDecimal('-0.004', 2, 'down')).toBe('0.00');
  });

  it('is exact where binary floats are not', () => {
    // (1.005).toFixed(2) is "1.00" only because 1.005 is stored as 1.00499...; half-up shows the difference.
    expect(roundDecimal('1.005', 2, 'half-up')).toBe('1.01');
    expect(roundDecimal('8.345', 2, 'half-up')).toBe('8.35');
    expect(roundDecimal('123456789012345678.123456785', 8, 'half-up')).toBe('123456789012345678.12345679');
  });

  it('rejects a bad number of places', () => {
    expect(() => roundDecimal('1', -1)).toThrow(RangeError);
    expect(() => roundDecimal('1', 1.5)).toThrow(RangeError);
  });
});

describe('shiftDecimal', () => {
  it('moves the point in both directions', () => {
    expect(shiftDecimal('0.0123', 2)).toBe('1.23');
    expect(shiftDecimal('1.5', 8)).toBe('150000000');
    expect(shiftDecimal('150000000', -8)).toBe('1.5');
    expect(shiftDecimal('5', -3)).toBe('0.005');
    expect(shiftDecimal('-12.5', 1)).toBe('-125');
    expect(shiftDecimal('0', 4)).toBe('0');
  });
});

describe('compareDecimal, isZero, isNegative', () => {
  it('orders by value, not by spelling', () => {
    expect(compareDecimal('1', '1.0')).toBe(0);
    expect(compareDecimal('0.1', '0.10')).toBe(0);
    expect(compareDecimal('9', '10')).toBe(-1);
    expect(compareDecimal('10', '9')).toBe(1);
    expect(compareDecimal('-1', '1')).toBe(-1);
    expect(compareDecimal('-2', '-10')).toBe(1);
    expect(compareDecimal('0.00000001', '0.00000002')).toBe(-1);
    expect(compareDecimal('-0', '0')).toBe(0);
  });

  it('tells apart values a float would merge', () => {
    expect(compareDecimal('9007199254740993', '9007199254740992')).toBe(1);
    expect(compareDecimal('0.30000000000000004', '0.3')).toBe(1);
  });

  it('isZero and isNegative', () => {
    expect(isZero('0')).toBe(true);
    expect(isZero('-0.000')).toBe(true);
    expect(isZero('0.00000001')).toBe(false);
    expect(isNegative('-0.1')).toBe(true);
    expect(isNegative('-0')).toBe(false);
    expect(isNegative('3')).toBe(false);
  });
});

describe('addDecimal, subDecimal, mulDecimal', () => {
  it('is exact', () => {
    expect(addDecimal('0.1', '0.2')).toBe('0.3');
    expect(addDecimal('1.25', '-1.25')).toBe('0');
    expect(addDecimal('999999999999999999.99999999', '0.00000001')).toBe('1000000000000000000');
    expect(subDecimal('0.3', '0.1')).toBe('0.2');
    expect(subDecimal('1', '1.00000001')).toBe('-0.00000001');
    expect(mulDecimal('0.1', '0.2')).toBe('0.02');
    expect(mulDecimal('97000.5', '0.015')).toBe('1455.0075');
    expect(mulDecimal('-3', '0.5')).toBe('-1.5');
    expect(mulDecimal('0', '-5')).toBe('0');
  });
});

describe('fixed-point conversion', () => {
  it('uses the core scale of 10^-8 by default', () => {
    expect(SCALE_DIGITS).toBe(8);
    expect(toFixedPoint('1.5')).toBe(150000000n);
    expect(toFixedPoint('0.00000001')).toBe(1n);
    expect(toFixedPoint('-2')).toBe(-200000000n);
    expect(toFixedPoint('1.50000000000')).toBe(150000000n);
    expect(fromFixedPoint(150000000n)).toBe('1.5');
    expect(fromFixedPoint(1n)).toBe('0.00000001');
    expect(fromFixedPoint(-200000000n)).toBe('-2');
    expect(fromFixedPoint(0n)).toBe('0');
  });

  it('refuses to round, like parse_fixed in the core', () => {
    expect(() => toFixedPoint('0.000000001')).toThrow(RangeError);
    expect(() => toFixedPoint('1.123456789')).toThrow(RangeError);
  });

  it('round-trips u128-sized balances', () => {
    const max = 340282366920938463463374607431768211455n; // u128::MAX
    expect(toFixedPoint(fromFixedPoint(max))).toBe(max);
    expect(fromFixedPoint(max)).toBe('3402823669209384634633746074317.68211455');
  });

  it('takes another scale', () => {
    expect(toFixedPoint('12.34', 2)).toBe(1234n);
    expect(fromFixedPoint(1234n, 2)).toBe('12.34');
    expect(fromFixedPoint(1234n, 0)).toBe('1234');
  });
});

describe('formatDecimal', () => {
  it('groups and keeps every digit by default', () => {
    expect(formatDecimal('1234567.5')).toBe('1,234,567.5');
    expect(formatDecimal('0.00000001')).toBe('0.00000001');
    expect(formatDecimal('-1234.5')).toBe('-1,234.5');
    expect(formatDecimal('1.2300')).toBe('1.23');
  });

  it('fixes the number of places', () => {
    expect(formatDecimal('97000.1', { places: 2 })).toBe('97,000.10');
    expect(formatDecimal('97000.125', { places: 2 })).toBe('97,000.12');
    expect(formatDecimal('97000.135', { places: 2 })).toBe('97,000.14');
    expect(formatDecimal('5', { places: 0 })).toBe('5');
    expect(formatDecimal('5.5', { places: 0, rounding: 'half-up' })).toBe('6');
  });

  it('takes a range of places', () => {
    expect(formatDecimal('0.123456789', { maxPlaces: 4 })).toBe('0.1235');
    expect(formatDecimal('0.5', { minPlaces: 2, maxPlaces: 8 })).toBe('0.50');
    expect(formatDecimal('0.123456789', { minPlaces: 2, maxPlaces: 8 })).toBe('0.12345679');
    expect(formatDecimal('1.10000', { minPlaces: 0, maxPlaces: 8 })).toBe('1.1');
  });

  it('handles signs', () => {
    expect(formatDecimal('12', { sign: 'always' })).toBe('+12');
    expect(formatDecimal('-12', { sign: 'always' })).toBe('-12');
    expect(formatDecimal('0', { sign: 'always' })).toBe('0');
    expect(formatDecimal('-0.001', { places: 2 })).toBe('0.00');
    expect(formatDecimal('0.001', { places: 2, sign: 'always' })).toBe('0.00');
  });

  it('can leave the integer ungrouped', () => {
    expect(formatDecimal('1234567.5', { group: false })).toBe('1234567.5');
  });

  it('renders a missing or malformed value as a dash and never throws', () => {
    expect(formatDecimal(null)).toBe(NO_VALUE);
    expect(formatDecimal(undefined)).toBe(NO_VALUE);
    expect(formatDecimal('')).toBe(NO_VALUE);
    expect(formatDecimal('abc')).toBe(NO_VALUE);
    expect(formatDecimal('NaN', { places: 2 })).toBe(NO_VALUE);
  });

  it('rejects contradictory options', () => {
    expect(() => formatDecimal('1', { minPlaces: 4, maxPlaces: 2 })).toThrow(RangeError);
  });
});

describe('formatCompact', () => {
  it('shows small values plainly, up to four places', () => {
    expect(formatCompact('0')).toBe('0');
    expect(formatCompact('0.01530')).toBe('0.0153');
    expect(formatCompact('0.000049')).toBe('0');
    expect(formatCompact('0.00005')).toBe('0');
    expect(formatCompact('0.00015')).toBe('0.0002');
    expect(formatCompact('12.5')).toBe('12.5');
    expect(formatCompact('999')).toBe('999');
  });

  it('uses K, M, B and T', () => {
    expect(formatCompact('1000')).toBe('1.00K');
    expect(formatCompact('1532.4')).toBe('1.53K');
    expect(formatCompact('2500000')).toBe('2.50M');
    expect(formatCompact('7123456789')).toBe('7.12B');
    expect(formatCompact('4200000000000')).toBe('4.20T');
    expect(formatCompact('-1532.4')).toBe('-1.53K');
  });

  it('carries into the next unit instead of printing 1,000.00K', () => {
    expect(formatCompact('999999')).toBe('1.00M');
    expect(formatCompact('999994')).toBe('999.99K');
    expect(formatCompact('999.99996')).toBe('1.00K');
    expect(formatCompact('999.99994')).toBe('999.9999');
  });

  it('keeps going past trillions with grouped digits', () => {
    expect(formatCompact('1234567000000000')).toBe('1,234.57T');
  });

  it('takes places and rounding', () => {
    expect(formatCompact('1532.4', { places: 0 })).toBe('2K');
    expect(formatCompact('1599', { places: 1, rounding: 'down' })).toBe('1.5K');
    expect(formatCompact('0.123456', { smallPlaces: 2 })).toBe('0.12');
  });

  it('renders a missing value as a dash', () => {
    expect(formatCompact(null)).toBe(NO_VALUE);
    expect(formatCompact('n/a')).toBe(NO_VALUE);
  });
});

describe('formatPercent', () => {
  it('reads a ratio of one', () => {
    expect(formatPercent('0.0123')).toBe('1.23%');
    expect(formatPercent('1')).toBe('100.00%');
    expect(formatPercent('0')).toBe('0.00%');
    expect(formatPercent('-0.05')).toBe('-5.00%');
    expect(formatPercent('12.5')).toBe('1,250.00%');
  });

  it('rounds half to even on the shifted value', () => {
    expect(formatPercent('0.012345')).toBe('1.23%');
    expect(formatPercent('0.012355')).toBe('1.24%');
    expect(formatPercent('0.012345', { rounding: 'half-up' })).toBe('1.23%');
    expect(formatPercent('0.0123451', { places: 3 })).toBe('1.235%');
  });

  it('handles signs and places', () => {
    expect(formatPercent('0.0123', { sign: 'always' })).toBe('+1.23%');
    expect(formatPercent('-0.0123', { sign: 'always' })).toBe('-1.23%');
    expect(formatPercent('0', { sign: 'always' })).toBe('0.00%');
    expect(formatPercent('-0.00001')).toBe('0.00%');
    expect(formatPercent('0.5', { places: 0 })).toBe('50%');
  });

  it('renders a missing value as a dash', () => {
    expect(formatPercent(undefined)).toBe(NO_VALUE);
    expect(formatPercent('ten')).toBe(NO_VALUE);
  });
});

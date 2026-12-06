import { describe, expect, it } from 'vitest';
import { STAGE_PROPERTIES, stageFor, stageProperties } from './layout';
import { BOX } from './pictures';

describe('hero stage properties', () => {
  const stage = stageFor({ width: 1440, height: 541, top: -64, bottom: 541, unitShare: 0.36, place: 0.5 });

  it('names every property it writes, in px', () => {
    const properties = stageProperties(stage);
    expect(Object.keys(properties).sort()).toEqual([...STAGE_PROPERTIES].sort());
    for (const value of Object.values(properties)) expect(value).toMatch(/^-?\d+(\.\d{1,2})?px$/);
  });

  it('carries the object centre, the unit, the box and the stage lines', () => {
    const properties = stageProperties(stage);
    const read = (name: keyof typeof properties): number => Number.parseFloat(properties[name]);
    expect(read('--hero-cx')).toBeCloseTo(stage.cx, 2);
    expect(read('--hero-cy')).toBeCloseTo(stage.cy, 2);
    expect(read('--hero-unit-px')).toBeCloseTo(stage.unit, 2);
    expect(read('--hero-radius')).toBeCloseTo(BOX * stage.unit, 2);
    expect(read('--hero-stage-top')).toBeCloseTo(stage.top, 2);
    expect(read('--hero-stage-bottom')).toBeCloseTo(stage.bottom, 2);
  });
});

import { describe, expect, it } from 'vitest';
import {
  FLUX_LINES_DEFAULTS,
  FLUX_LINES_PRESETS,
  resolveFluxLinesProps,
  resolveThreadsProps,
  shouldHide,
  shouldPause,
  THREADS_DEFAULTS,
  THREADS_MAX_RENDER_DIM,
  THREADS_PRESETS,
  threadsWeight,
  threadsWeightOf,
  TONE,
  weighThreads,
  type MotionEnv,
} from './motion';

const live: MotionEnv = { onScreen: true, tabHidden: false, reducedMotion: false };
const offScreen: MotionEnv = { ...live, onScreen: false };
const hiddenTab: MotionEnv = { ...live, tabHidden: true };
const reduced: MotionEnv = { ...live, reducedMotion: true };

/** The ramp of src/styles/tokens.css that the islands may draw with. */
const RAMP = new Set<string>(['#4b4b4f', '#707684', '#b9b9bb', '#d0d0d2', '#f5f5f7']);

describe('shouldPause', () => {
  it('moves only on screen, in a visible tab, without reduced motion', () => {
    expect(shouldPause(live)).toBe(false);
    expect(shouldPause(offScreen)).toBe(true);
    expect(shouldPause(hiddenTab)).toBe(true);
    expect(shouldPause(reduced)).toBe(true);
  });

  it('holds when asked, whatever the browser state', () => {
    expect(shouldPause(live, true)).toBe(true);
  });
});

describe('shouldHide', () => {
  it('hides only with reduced motion and the hide mode', () => {
    expect(shouldHide(reduced, 'hide')).toBe(true);
    expect(shouldHide(reduced, 'still')).toBe(false);
    expect(shouldHide(reduced)).toBe(false);
    expect(shouldHide(live, 'hide')).toBe(false);
  });
});

describe('brand colours', () => {
  it('match the ramp in tokens.css', () => {
    for (const value of Object.values(TONE)) expect(RAMP.has(value)).toBe(true);
  });

  it('Threads defaults use only the ramp', () => {
    expect(RAMP.has(THREADS_DEFAULTS.color)).toBe(true);
    expect(RAMP.has(THREADS_DEFAULTS.accentColor)).toBe(true);
  });

  it('FluxLines defaults use only the ramp, at most 8 colours', () => {
    expect(FLUX_LINES_DEFAULTS.colors.length).toBeLessThanOrEqual(8);
    for (const value of FLUX_LINES_DEFAULTS.colors) expect(RAMP.has(value)).toBe(true);
  });

  it('no preset brings in another colour', () => {
    for (const preset of Object.values(THREADS_PRESETS)) {
      expect(preset.color).toBeUndefined();
      expect(preset.accentColor).toBeUndefined();
    }
    for (const preset of Object.values(FLUX_LINES_PRESETS)) expect(preset.colors).toBeUndefined();
  });
});

describe('resolveThreadsProps', () => {
  it('starts from the brand defaults and runs on screen', () => {
    const props = resolveThreadsProps({}, live);
    expect(props).toMatchObject({ ...THREADS_DEFAULTS, paused: false });
  });

  it('lets a preset and then own props win, in that order', () => {
    const props = resolveThreadsProps({ preset: 'divider', opacity: 0.3 }, live);
    expect(props.lineCount).toBe(THREADS_PRESETS.divider.lineCount);
    expect(props.enableMouseInteraction).toBe(false);
    expect(props.opacity).toBe(0.3);
    expect(props.color).toBe(THREADS_DEFAULTS.color);
  });

  it('falls back to the defaults for an unknown preset from HTML', () => {
    const props = resolveThreadsProps({ preset: 'nope' as never }, live);
    expect(props.lineCount).toBe(THREADS_DEFAULTS.lineCount);
  });

  it('never passes its own options to the component', () => {
    const props = resolveThreadsProps({ preset: 'divider', reducedMotion: 'hide', lineWidthPx: 1, blurPx: 1 }, live) as Record<string, unknown>;
    expect(props).not.toHaveProperty('preset');
    expect(props).not.toHaveProperty('reducedMotion');
    expect(props).not.toHaveProperty('lineWidthPx');
    expect(props).not.toHaveProperty('blurPx');
  });

  it('the divider preset is the look the motion judges chose', () => {
    expect(THREADS_PRESETS.divider).toEqual({
      lineCount: 24,
      amplitude: 1.6,
      distance: 0.02,
      waves: 0.8,
      speed: 0.16,
      split: 0.18,
      fray: 0.5,
      angle: 0,
      taper: 0.55,
      brightness: 1.5,
      parting: 0,
      enableMouseInteraction: false,
      fade: 0,
      opacity: 0.65,
      seed: 0,
      lineWidthPx: 0.65,
      blurPx: 0.4,
    });
  });

  it('pauses off screen, in a hidden tab and when asked', () => {
    expect(resolveThreadsProps({}, offScreen).paused).toBe(true);
    expect(resolveThreadsProps({}, hiddenTab).paused).toBe(true);
    expect(resolveThreadsProps({ paused: true }, live).paused).toBe(true);
  });

  it('holds still and ignores the pointer with reduced motion', () => {
    const props = resolveThreadsProps({ enableMouseInteraction: true, parting: 0.5 }, reduced);
    expect(props.paused).toBe(true);
    expect(props.enableMouseInteraction).toBe(false);
    expect(props.parting).toBe(0);
  });
});

describe('resolveFluxLinesProps', () => {
  it('starts from the brand defaults, with no click swirl', () => {
    const props = resolveFluxLinesProps({}, live);
    expect(props).toMatchObject({ ...FLUX_LINES_DEFAULTS, paused: false });
    expect(props.clickSwirl).toBe(false);
  });

  it('lets a preset and then own props win, in that order', () => {
    const props = resolveFluxLinesProps({ preset: 'quiet', speed: 0.1 }, live);
    expect(props.glow).toBe(FLUX_LINES_PRESETS.quiet.glow);
    expect(props.mouseInteraction).toBe(false);
    expect(props.speed).toBe(0.1);
  });

  it('pauses off screen, in a hidden tab and when asked', () => {
    expect(resolveFluxLinesProps({}, offScreen).paused).toBe(true);
    expect(resolveFluxLinesProps({}, hiddenTab).paused).toBe(true);
    expect(resolveFluxLinesProps({ paused: true }, live).paused).toBe(true);
  });

  it('holds one frame with no pointer, swirl or intro with reduced motion', () => {
    const props = resolveFluxLinesProps({ mouseInteraction: true, clickSwirl: true, intro: true }, reduced);
    expect(props.paused).toBe(true);
    expect(props.mouseInteraction).toBe(false);
    expect(props.clickSwirl).toBe(false);
    expect(props.intro).toBe(false);
  });
});

describe('Threads line weight in CSS px', () => {
  /** The half width Threads draws, in CSS px, for this thickness in this box (Threads.jsx line shader). */
  const drawn = (thickness: number, box: { width: number; height: number; dpr: number }) => {
    const ratio = Math.min(box.dpr, 2);
    const longest = Math.max(box.width, box.height) * ratio;
    const scale = longest > THREADS_MAX_RENDER_DIM ? (ratio * THREADS_MAX_RENDER_DIM) / longest : ratio;
    return (3.5 * thickness * Math.min(1, box.height / box.width)) / scale;
  };

  it('gives the same line in CSS px in every box and at every pixel ratio', () => {
    const boxes = [
      { width: 600, height: 72, dpr: 2 },
      { width: 1200, height: 72, dpr: 2 },
      { width: 320, height: 48, dpr: 3 },
      { width: 1200, height: 72, dpr: 1 },
      { width: 400, height: 900, dpr: 2 },
    ];
    for (const box of boxes) {
      const { thickness, softness } = threadsWeight(box, 0.65, 0.4);
      expect(drawn(thickness, box)).toBeCloseTo(0.65, 6);
      expect((softness * 10) / 3.5 / thickness).toBeCloseTo(0.4 / 0.65, 6);
    }
  });

  it('changes thickness when the box changes shape, so a resize must weigh again', () => {
    const wide = threadsWeight({ width: 1200, height: 72, dpr: 2 }, 0.65, 0.4);
    const narrow = threadsWeight({ width: 600, height: 72, dpr: 2 }, 0.65, 0.4);
    expect(wide.thickness).not.toBeCloseTo(narrow.thickness, 3);
  });

  it('takes the weight from the preset unless the config gives its own', () => {
    expect(threadsWeightOf({ preset: 'divider' })).toEqual({ lineWidthPx: 0.65, blurPx: 0.4 });
    expect(threadsWeightOf({ preset: 'divider', lineWidthPx: 1 })).toEqual({ lineWidthPx: 1, blurPx: 0.4 });
    expect(threadsWeightOf({})).toEqual({});
  });

  it('overrides only the props it is given a weight for', () => {
    const props = resolveThreadsProps({ thickness: 2, softness: 3 }, live);
    const box = { width: 600, height: 72, dpr: 2 };
    expect(weighThreads(props, {}, box)).toBe(props);
    const lineOnly = weighThreads(props, { lineWidthPx: 0.65 }, box);
    expect(lineOnly.thickness).toBe(threadsWeight(box, 0.65, 0).thickness);
    expect(lineOnly.softness).toBe(3);
  });
});

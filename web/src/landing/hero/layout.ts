/**
 * Where the object sits and how large it is. The object lives in a stage
 * between two lines measured from the page (the header's bottom edge and the
 * top of the words) and the canvas's own edges. No visible grain may come
 * within CLEAR CSS px of any of them: a grain fades to nothing over FADE px
 * before it gets there, and a held picture is sized so it sits fully inside,
 * with room for the spray and the sway. A short window gives a smaller object,
 * never one that slides under the words.
 *
 * Pure functions, so they are easy to test.
 */
import { BOX } from './pictures';

/** CSS px kept empty next to the header, the words, the buttons and the canvas edges. */
export const CLEAR = 24;
/** CSS px over which a grain fades out before it reaches the clear zone. */
export const FADE = 24;

/**
 * Room the object takes around its centre, in picture units: the square every
 * picture fills, the visible part of the spray (up and to the left), and a
 * small margin for the sway. The far, faint end of the spray may go past this
 * and is then faded by the edge of the stage. To the left less room is kept
 * than above: only a narrow phone is ever limited by its width, and there the
 * object keeps its full size while the far dust fades at the side.
 */
export const EXTENT = { up: BOX + 0.34, down: BOX + 0.04, left: BOX + 0.16, right: BOX + 0.04 } as const;

export interface StageInput {
  /** Canvas size in CSS px. */
  width: number;
  height: number;
  /** The line under the header, in canvas CSS px (0 when there is none). */
  top: number;
  /** The line over the words, in canvas CSS px (the height when there is none). */
  bottom: number;
  /** One picture unit as a share of the stage's shorter side. */
  unitShare: number;
  /** Where the object sits in the spare height: 0 at the top, 1 at the bottom. */
  place: number;
}

export interface Stage {
  /** Object centre, CSS px from the canvas's top left. */
  cx: number;
  cy: number;
  /** CSS px per picture unit. */
  unit: number;
  /** The box a grain fades out at: left, top, right, bottom in CSS px. */
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const clamp = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));

export function stageFor(input: StageInput): Stage {
  const width = Math.max(0, input.width);
  const height = Math.max(0, input.height);
  const lineTop = clamp(input.top, 0, height);
  const lineBottom = clamp(input.bottom, lineTop, height);
  const left = CLEAR;
  const right = Math.max(left, width - CLEAR);
  const top = lineTop + CLEAR;
  const bottom = Math.max(top, lineBottom - CLEAR);
  // Fully visible room, inside the fade.
  const innerHeight = Math.max(0, bottom - top - 2 * FADE);
  const cx = width / 2;
  const free = Math.max(0, lineBottom - lineTop);
  const unit = Math.max(
    0,
    Math.min(
      input.unitShare * Math.min(width, free),
      innerHeight / (EXTENT.up + EXTENT.down),
      (cx - left - FADE) / EXTENT.left,
      (right - FADE - cx) / EXTENT.right,
    ),
  );
  const spare = Math.max(0, innerHeight - (EXTENT.up + EXTENT.down) * unit);
  const cy = top + FADE + EXTENT.up * unit + spare * clamp(input.place, 0, 1);
  return { cx, cy, unit, left, top, right, bottom };
}

/**
 * The stage as CSS custom properties, so the page can place things by the
 * object (see HeroOptions.publish). Lengths in CSS px from the canvas's top left:
 *   --hero-cx, --hero-cy                    the object's centre
 *   --hero-unit-px                          one picture unit
 *   --hero-radius                           half the side of the box every picture fills
 *   --hero-stage-top, --hero-stage-bottom   the lines every grain has faded out by
 */
export const STAGE_PROPERTIES = [
  '--hero-cx',
  '--hero-cy',
  '--hero-unit-px',
  '--hero-radius',
  '--hero-stage-top',
  '--hero-stage-bottom',
] as const;

export type StageProperty = (typeof STAGE_PROPERTIES)[number];

export function stageProperties(stage: Stage): Record<StageProperty, string> {
  const px = (value: number): string => `${Math.round(value * 100) / 100}px`;
  return {
    '--hero-cx': px(stage.cx),
    '--hero-cy': px(stage.cy),
    '--hero-unit-px': px(stage.unit),
    '--hero-radius': px(BOX * stage.unit),
    '--hero-stage-top': px(stage.top),
    '--hero-stage-bottom': px(stage.bottom),
  };
}

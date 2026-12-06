/**
 * Dev page: FluxLines in the docs index header slot. Open
 * http://127.0.0.1:5180/dev/flux-docs.html with the dev server running.
 * See flux-common.ts for the query.
 */
import { FLUX_CALM, startFluxPage } from './flux-common';

// No text sits on the slot, so the pointer may curl the lines, very softly.
// The slot is 224 px tall: a larger scale keeps the shapes from getting busy,
// and half opacity keeps it quieter than the heading beside it. It is small,
// so it keeps the screen's pixel ratio (about 1 ms of GPU per frame at 2).
const SLOT = {
  ...FLUX_CALM,
  scale: 3,
  opacity: 0.5,
  mouseInteraction: true,
  mouseStrength: 0.3,
  mouseRadius: 0.3,
} as const;

startFluxPage(
  {
    tile: { label: 'Tile', boxes: { slot: SLOT } },
    soft: { label: 'Soft', boxes: { slot: SLOT } },
  },
  'tile',
);

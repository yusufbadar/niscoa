/**
 * Dev page: FluxLines in the footer, with the ShapeWaves wordmark. Open
 * http://127.0.0.1:5180/dev/flux-footer.html with the dev server running.
 * See flux-common.ts for the query.
 */
import { FLUX_CALM, FLUX_DPR, startFluxPage } from './flux-common';

startFluxPage(
  {
    // A band of lines over the wordmark, on the footer's surface. The band
    // is 96 to 144 px tall, so the scale is large: a few long lines cross it.
    above: {
      label: 'Above',
      boxes: { above: { ...FLUX_CALM, dpr: FLUX_DPR, scale: 6, opacity: 0.6 } },
    },
    // The lines behind the wordmark box. ShapeWaves paints its own #14151b
    // ground, so the lines show around it and through its faded edges.
    behind: {
      label: 'Behind',
      boxes: { behind: { ...FLUX_CALM, dpr: FLUX_DPR, scale: 3, opacity: 0.6 } },
    },
  },
  'above',
);

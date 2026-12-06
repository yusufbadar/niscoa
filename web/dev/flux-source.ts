/**
 * Dev page: FluxLines behind the closing open source block. Open
 * http://127.0.0.1:5180/dev/flux-source.html with the dev server running.
 * See flux-common.ts for the query.
 */
import { FLUX_CALM, FLUX_DPR, startFluxPage } from './flux-common';

startFluxPage(
  {
    // The band of lines, the plate narrower on top of it. No text sits on
    // the lines.
    field: {
      label: 'Field',
      boxes: { band: { ...FLUX_CALM, dpr: FLUX_DPR, opacity: 0.75 } },
    },
    // No plate. The text sits on the lines, which the CSS mask holds at
    // 30 percent behind it, on top of this opacity: at most 0.26 of
    // #f5f5f7 over #050508 behind any letter.
    open: {
      label: 'Open',
      boxes: { band: { ...FLUX_CALM, dpr: FLUX_DPR, opacity: 0.85 } },
    },
    // Ink lines on the plate. In light mode FluxLines draws grey tones as
    // near black ink, so the opacity alone sets how dark they get. A lower
    // glow keeps them from reading as smudges. The plate is about 280 px tall
    // at 1440 and 350 px on a phone.
    ink: {
      label: 'Ink',
      boxes: { plate: { ...FLUX_CALM, dpr: FLUX_DPR, lightMode: true, scale: 2.6, glow: 1.4, opacity: 0.2 } },
    },
  },
  'field',
);

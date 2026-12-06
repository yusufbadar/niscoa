# Niscoa web

Two pages built by one Vite project:

- `/` is the landing page: static HTML and CSS with a few lines of script (`index.html`, `src/landing`). It loads no React.
- `/app/` is the React app: terminal, wallet, port and explorer (`app/index.html`, `src/app`).

Niscoa is a devnet draft. It is unaudited and its test assets have no value.

## Requirements

- Node 22.22 or newer
- pnpm 12

## Run in development

```sh
pnpm install
pnpm dev
```

Open http://localhost:5173/ for the landing page and http://localhost:5173/app/ for the app. Deep links such as `/app/wallet/create` are served the app page.

Requests to `/v1` (REST and the `/v1/ws` WebSocket) are proxied to a local node at `http://127.0.0.1:8787`. Without a node running they answer 502; the pages still load.

## Build

```sh
pnpm build      # type-check, then write dist/
pnpm preview    # serve dist/ locally
```

The build fails if anything the landing page loads contains React, Astryx or app code. It prints a `landing check passed` line with the landing page's script and style sizes.

## Test and type-check

```sh
pnpm test         # vitest
pnpm typecheck
```

## Lint the landing page

```sh
pnpm lint:landing
pnpm lint:landing --render --url http://localhost:5173/   # also checks the rendered page; needs Chrome and a running dev server
```

This runs Hallmark's `sloplint.mjs` over `index.html` and `src/landing`. The linter is not vendored. Point the script at it in one of two ways:

- set `HALLMARK_SLOPLINT` to the path of `sloplint.mjs`, or
- write that path on one line in `web/.sloplint-path` (the file is git-ignored).

Hallmark is at https://github.com/nutlope/hallmark.

## Canvases on the landing page (islands)

The landing page stays static HTML. Its few canvases are React "islands": small React
roots mounted into placeholder elements by `src/landing/islands.ts`. That file imports
nothing heavy. React, `react-dom/client` and each component are fetched with dynamic
`import()` only when an island starts. The build fails if React reaches the landing
page's first load, and prints the size of the first load and of every chunk it can
load later.

A placeholder in `index.html`:

```html
<div class="island hero__threads"
     data-island-name="threads"
     data-island-when="idle"
     data-island-props='{"color":"#b9b9bb","lineCount":40}'></div>
```

- Give the placeholder its final size in CSS. The loader never sizes it, so nothing shifts.
- `data-island-name`: `threads`, `shape-waves`, `letter-glitch`, `dither` or `tech-text`.
- `data-island-when`: `idle` (after first paint, for the hero) or `visible` (default,
  when the box is within one screen of the viewport).
- `data-island-media`: optional media query that must match, to drop a canvas on phones.
- Static content inside, marked `class="island__fallback"`, shows until the canvas is
  ready and stays when it cannot run.

The loader sets `data-island="pending|ready|fallback"` and, for a fallback,
`data-island-reason` (`no-webgl2`, `no-webgpu`, `media`, `save-data`, `error`).
Threads, LetterGlitch and Dither need WebGL2. ShapeWaves needs WebGPU and swaps back to
the static wordmark when its `onError` fires. TechText draws on a 2D canvas. From a script,
call `mountIsland(element, name, props, { when, media, rootMargin })` instead. Styles for
the placeholder states are in `src/landing/islands.css`.

The components themselves are in `src/vendor/react-bits/` (see the README there). They
keep their own licence, MIT plus the Commons Clause, not Apache-2.0.

To see every component on its own, run the dev server and open
http://localhost:5180/dev/react-bits.html. That gallery is not part of the build.

## Screenshots

```sh
pnpm shots --url http://localhost:5180/ --name landing
pnpm shots --url http://localhost:5180/dev/react-bits.html --name gallery --viewports 1440x900 --full
```

Uses the installed Google Chrome. Writes PNGs to `.hallmark/shots/v2/` at 1440x900,
1024x768 and 390x844 (scale 2) by default, after fonts load and every island settles.
It prints each island's state and any console errors.

## Build the WebAssembly package

```sh
pnpm build:wasm
```

This needs `wasm-pack` and the Rust `wasm32-unknown-unknown` target. It builds `crates/niscoa-wasm` and writes the package to `src/wasm/pkg` (git-ignored). Run it before `pnpm dev` or `pnpm build` once the app imports the package.

## Where things are

| Path | What it holds |
| --- | --- |
| `site.config.ts` | Repository URL, node URL, network name, docs URL. The `%REPO_URL%`, `%DOCS_URL%` and `%NETWORK_NAME%` marks in the HTML files are filled from here. |
| `src/styles/tokens.css` | Brand tokens: colours, type, spacing, motion, fonts. One fixed dark theme. |
| `src/styles/figures.css` | The `.num` class for columns of numbers, and why it is needed. |
| `src/landing/` | Landing page styles and script, and the island loader (`islands.ts`, `islands/`). |
| `src/vendor/react-bits/` | Vendored React Bits components (own licence). |
| `dev/` | Development-only pages (the React Bits gallery). Not built. |
| `src/app/shell/` | App frame: top bar, navigation, status bar. |
| `src/app/theme/` | The Astryx theme. Edit `niscoaTheme.ts` and `palette.ts`, then run `pnpm theme:build` to regenerate `niscoa.css` and `niscoa.js`. |
| `src/app/terminal`, `wallet`, `port`, `explorer` | One folder per section of the app. |
| `src/lib/format.ts` | Decimal-string helpers for amounts. No floating-point maths on money. |
| `public/` | Favicons, web manifest, the symbol. |

## Notes

- pnpm 12 does not run dependency install scripts unless they are listed. `pnpm-workspace.yaml` allows `esbuild`, skips the two Astryx postinstall messages, and skips the postinstalls of `@vgpu/adapter-node` and `webgpu` (Node-only parts of vgpu that the browser never loads).
- The app's colours are defined twice, in `tokens.css` and in `src/app/theme/palette.ts`. A unit test fails if they differ.

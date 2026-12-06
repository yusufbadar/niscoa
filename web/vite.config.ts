import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import react from '@vitejs/plugin-react';
import type { Connect, Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { DOCS_URL, NETWORK_NAME, REPO_URL } from './site.config.ts';
import { docsPages } from './vite/docs-pages.ts';

const root = fileURLToPath(new URL('.', import.meta.url));
const LANDING_HTML = resolve(root, 'index.html');
const APP_HTML = resolve(root, 'app/index.html');

/** Where `niscoa-node` listens in development (ARCHITECTURE.md section 6). */
const NODE_TARGET = 'http://127.0.0.1:8787';

/**
 * Astryx "Tier 1" browsers. Vite's default CSS target makes Lightning CSS lower
 * `light-dark()` into polyfill variables, which breaks Astryx theming; pinning the
 * CSS target ships the token CSS as authored.
 */
const CSS_TARGET = ['chrome125', 'edge125', 'safari26', 'firefox147'];

/** REST and WebSocket (`/v1/ws`) calls go to the node. */
const nodeProxy = {
  '/v1': { target: NODE_TARGET, ws: true },
};

/**
 * `%REPO_URL%`, `%DOCS_URL%` and `%NETWORK_NAME%` in the HTML entries are filled
 * from site.config.ts, so the static landing page and the app share one source.
 */
function siteConfigHtml(): Plugin {
  const values: Record<string, string> = { REPO_URL, DOCS_URL, NETWORK_NAME };
  return {
    name: 'niscoa:site-config-html',
    transformIndexHtml: {
      order: 'pre',
      handler: (html) => html.replace(/%([A-Z_]+)%/g, (whole, key: string) => values[key] ?? whole),
    },
  };
}

/**
 * Deep links under /app/ (for example /app/wallet/create) are client-side routes.
 * Serve app/index.html for them in `vite dev` and `vite preview`; in production
 * `niscoa-node --web-dir web/dist` does the same.
 */
function appShellFallback(): Plugin {
  const rewrite: Connect.NextHandleFunction = (req, _res, next) => {
    const accept = req.headers.accept;
    const wantsPage = accept === undefined || accept === '' || accept.includes('text/html') || accept.includes('*/*');
    if ((req.method === 'GET' || req.method === 'HEAD') && req.url && wantsPage) {
      const queryAt = req.url.indexOf('?');
      const path = queryAt === -1 ? req.url : req.url.slice(0, queryAt);
      const query = queryAt === -1 ? '' : req.url.slice(queryAt);
      const isAppRoute = path === '/app' || path.startsWith('/app/');
      const lastSegment = path.slice(path.lastIndexOf('/') + 1);
      // A dot in the last segment means a file request (index.html, an asset), not a route.
      if (isAppRoute && !lastSegment.includes('.')) req.url = `/app/index.html${query}`;
    }
    next();
  };
  return {
    name: 'niscoa:app-shell-fallback',
    configureServer(server) {
      server.middlewares.use(rewrite);
    },
    configurePreviewServer(server) {
      server.middlewares.use(rewrite);
    },
  };
}

/**
 * Preloads the one font file every page needs for its first paint (Albert Sans,
 * latin). The file name carries a content hash, so the tag is written at build
 * time from the bundle. In development there is no preload.
 */
function preloadTextFont(): Plugin {
  let base = '/';
  return {
    name: 'niscoa:preload-text-font',
    apply: 'build',
    configResolved(config) {
      base = config.base;
    },
    transformIndexHtml: {
      order: 'post',
      handler(_html, ctx) {
        const file = Object.keys(ctx.bundle ?? {}).find((name) =>
          /(?:^|\/)albert-sans-latin-wght-normal-[\w-]+\.woff2$/.test(name),
        );
        if (!file) {
          this.warn('font preload: albert-sans-latin-wght-normal woff2 not found in the bundle');
          return [];
        }
        return [
          {
            tag: 'link',
            attrs: { rel: 'preload', href: `${base}${file}`, as: 'font', type: 'font/woff2', crossorigin: true },
            injectTo: 'head',
          },
        ];
      },
    },
  };
}

/**
 * Packages and folders that must never reach the landing page's first load.
 * zustand and lightweight-charts are not used yet. They are kept for the
 * planned terminal.
 */
const APP_ONLY = /[\\/]node_modules[\\/](?:react|react-dom|react-router|scheduler|@astryxdesign|@stylexjs|lucide-react|zustand|lightweight-charts)[\\/]|[\\/]src[\\/]app[\\/]/;

/**
 * Packages and folders that must never reach the landing page at all, not even
 * in a chunk it loads later. React itself may arrive later, for the canvas
 * islands (src/landing/islands.ts), so it is not listed here.
 */
const NEVER_ON_LANDING = /[\\/]node_modules[\\/](?:react-router|@astryxdesign|@stylexjs|lucide-react|zustand|lightweight-charts)[\\/]|[\\/]src[\\/]app[\\/]/;

const kib = (bytes: number): string => `${(bytes / 1024).toFixed(1)} KiB`;

/**
 * Fails the build if the landing page's first load (index.html, its entry
 * script and everything that imports statically) contains React, Astryx or app
 * code, if anything it loads later contains Astryx, the router or app code, or
 * if its CSS contains Astryx rules. Prints the size of the first load and of
 * every chunk the page can load later.
 */
function landingStaysStatic(): Plugin {
  return {
    name: 'niscoa:landing-stays-static',
    apply: 'build',
    enforce: 'post',
    generateBundle(_options, bundle) {
      const entry = Object.values(bundle).find(
        (item) => item.type === 'chunk' && item.isEntry && item.facadeModuleId === LANDING_HTML,
      );
      if (!entry || entry.type !== 'chunk') {
        this.error('landing check: no entry chunk found for index.html');
      }

      const chunkOf = (fileName: string) => {
        const chunk = bundle[fileName];
        return chunk && chunk.type === 'chunk' ? chunk : undefined;
      };

      // First load: the entry and its static imports.
      const first = new Set<string>();
      const firstQueue = [entry.fileName];
      while (firstQueue.length > 0) {
        const fileName = firstQueue.pop();
        if (fileName === undefined || first.has(fileName)) continue;
        const chunk = chunkOf(fileName);
        if (!chunk) continue;
        first.add(fileName);
        const offender = chunk.moduleIds.find((id) => APP_ONLY.test(id));
        if (offender) {
          this.error(`landing check: ${fileName} (in the first load of index.html) contains app-only code: ${offender}`);
        }
        firstQueue.push(...chunk.imports);
      }

      // Everything reachable, including dynamic imports (the islands).
      const all = new Set<string>();
      const queue = [entry.fileName];
      const css = new Set<string>();
      while (queue.length > 0) {
        const fileName = queue.pop();
        if (fileName === undefined || all.has(fileName)) continue;
        const chunk = chunkOf(fileName);
        if (!chunk) continue;
        all.add(fileName);
        const offender = chunk.moduleIds.find((id) => NEVER_ON_LANDING.test(id));
        if (offender) {
          this.error(`landing check: ${fileName} (loaded by index.html) contains app-only code: ${offender}`);
        }
        const meta = (chunk as { viteMetadata?: { importedCss?: Set<string> } }).viteMetadata;
        for (const file of meta?.importedCss ?? []) css.add(file);
        queue.push(...chunk.imports, ...chunk.dynamicImports);
      }

      let cssBytes = 0;
      for (const file of css) {
        const asset = bundle[file];
        if (!asset || asset.type !== 'asset') continue;
        const source = typeof asset.source === 'string' ? asset.source : Buffer.from(asset.source).toString('utf8');
        if (/\.astryx-|data-astryx|--x-/.test(source)) {
          this.error(`landing check: ${file} (loaded by index.html) contains Astryx CSS`);
        }
        cssBytes += Buffer.byteLength(source);
      }

      const size = (fileName: string): { raw: number; gz: number } => {
        const code = chunkOf(fileName)?.code ?? '';
        return { raw: Buffer.byteLength(code), gz: gzipSync(code).byteLength };
      };
      let firstRaw = 0;
      let firstGz = 0;
      for (const fileName of first) {
        const { raw, gz } = size(fileName);
        firstRaw += raw;
        firstGz += gz;
      }
      const later = [...all].filter((fileName) => !first.has(fileName)).sort();
      const lines = later.map((fileName) => {
        const { raw, gz } = size(fileName);
        return `  later  ${fileName}  ${kib(raw)} (${kib(gz)} gzip)`;
      });
      this.info(
        [
          `landing check passed: first load ${first.size} JS file(s), ${kib(firstRaw)} (${kib(firstGz)} gzip), no React, Astryx or app code. ` +
            `${later.length} chunk(s) loaded on demand, no Astryx, router or app code. ${css.size} CSS file(s) across the first load and those chunks, ${cssBytes} B`,
          ...lines,
        ].join('\n'),
      );
    },
  };
}

export default defineConfig({
  // Two HTML entries and no catch-all: unknown paths are a 404, not the landing page.
  appType: 'mpa',
  plugins: [
    react(),
    siteConfigHtml(),
    appShellFallback(),
    docsPages({ webRoot: root, repoRoot: resolve(root, '..'), repoUrl: REPO_URL }),
    preloadTextFont(),
    landingStaysStatic(),
  ],
  server: {
    proxy: nodeProxy,
  },
  preview: {
    proxy: nodeProxy,
  },
  // Workers are ES modules so they can import the wasm-pack package (SLH-DSA signing runs in one).
  worker: {
    format: 'es',
  },
  build: {
    // ES2022 keeps top-level await, which the `wasm-pack --target bundler` glue relies on.
    target: 'es2022',
    cssTarget: CSS_TARGET,
    // Every supported browser preloads modules natively; without the polyfill the
    // landing page ships a single small script.
    modulePreload: { polyfill: false },
    rolldownOptions: {
      input: {
        landing: LANDING_HTML,
        app: APP_HTML,
      },
      output: {
        // Named vendor chunks for the app. The tests name exact packages on purpose:
        // a catch-all `node_modules` group could pull landing code into a React chunk.
        codeSplitting: {
          groups: [
            // Vite's helper for dynamic imports. Both pages use it. Without its own
            // group Rolldown may fold it into a vendor chunk, which would then be
            // part of the landing page's first load.
            {
              name: 'preload-helper',
              test: /vite\/preload-helper/,
              priority: 50,
            },
            // React alone, so the landing page's canvas islands share it with
            // the app without pulling in the router.
            {
              name: 'react',
              test: /[\\/]node_modules[\\/](?:react|react-dom|scheduler)[\\/]/,
              priority: 40,
            },
            {
              name: 'router',
              test: /[\\/]node_modules[\\/]react-router[\\/]/,
              priority: 30,
            },
            {
              name: 'astryx',
              test: /[\\/]node_modules[\\/](?:@astryxdesign|@stylexjs)[\\/]/,
              priority: 20,
            },
            {
              name: 'charts',
              test: /[\\/]node_modules[\\/]lightweight-charts[\\/]/,
              priority: 10,
            },
          ],
        },
      },
    },
  },
  test: {
    environment: 'node',
    include: ['src/**/*.test.ts'],
    // Vitest blanks CSS imports by default. palette.test.ts reads tokens.css as text.
    css: { include: [/tokens\.css\?raw$/] },
  },
});

/**
 * Docs pages under /docs/, generated from the repository's markdown
 * (docs/*.md and README.md) by src/docs/site.ts.
 *
 * - `vite build`: each page is an HTML entry whose file does not exist on disk.
 *   This plugin resolves and loads it, Vite bundles its CSS like any other
 *   page, and it is written to dist/docs/<slug>/index.html.
 * - `vite dev`: the pages are generated on request and rebuilt when a source
 *   document changes, which also reloads the open pages that show it.
 * - `vite preview`: /docs/<slug>/ serves dist/docs/<slug>/index.html.
 */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Connect, Plugin, ViteDevServer } from 'vite';
import { buildDocsSite } from '../src/docs/site.ts';
import { DOC_PAGES, DOCS_BASE, pageUrl, sourcePaths } from '../src/docs/pages.ts';

interface Options {
  /** Folder of the web app (Vite's root). */
  webRoot: string;
  /** Repository root, where README.md and docs/ are. */
  repoRoot: string;
  repoUrl: string;
}

/** Every page URL ("/docs/", "/docs/protocol/", ...). */
const PAGE_URLS = [pageUrl(null), ...DOC_PAGES.map((page) => pageUrl(page.slug))];

export function docsPages({ webRoot, repoRoot, repoUrl }: Options): Plugin {
  const sources = sourcePaths().map((path) => resolve(repoRoot, path));
  const read = (path: string) => readFileSync(resolve(repoRoot, path), 'utf8');
  /** Absolute file id of a page, for example <web>/docs/protocol/index.html. */
  const idOf = (url: string) => resolve(webRoot, `.${url}index.html`);
  const ids = new Map(PAGE_URLS.map((url) => [idOf(url), url]));

  let logger: { warn(message: string): void } = console;
  let cache: Map<string, string> | null = null;
  const site = () => (cache ??= buildDocsSite(read, repoUrl, (message) => logger.warn(message)));

  /** The pages that show a file. Other pages only link to it and pick up changes on their next load. */
  const pagesOf = (file: string) =>
    DOC_PAGES.filter((page) => page.sources.some((source) => resolve(repoRoot, source.path) === file)).map((page) => pageUrl(page.slug));

  /** "/docs/api/" for "/docs/api/", "/docs/api/index.html" and "/docs/api". */
  const pageFor = (path: string): string | undefined => {
    const clean = path.replace(/index\.html$/, '');
    const url = clean.endsWith('/') ? clean : `${clean}/`;
    return PAGE_URLS.includes(url) ? url : undefined;
  };

  const middleware =
    (server: ViteDevServer): Connect.NextHandleFunction =>
    (req, res, next) => {
      if ((req.method !== 'GET' && req.method !== 'HEAD') || !req.url) return next();
      const queryAt = req.url.indexOf('?');
      const path = queryAt === -1 ? req.url : req.url.slice(0, queryAt);
      if (!path.startsWith(DOCS_BASE.slice(0, -1))) return next();
      const url = pageFor(path);
      if (!url) return next();
      if (!path.endsWith('/') && !path.endsWith('.html')) {
        res.statusCode = 301;
        res.setHeader('Location', url + (queryAt === -1 ? '' : req.url.slice(queryAt)));
        res.end();
        return;
      }
      let html: string | undefined;
      try {
        html = site().get(url);
      } catch (error) {
        next(error);
        return;
      }
      if (html === undefined) return next();
      server
        .transformIndexHtml(url, html, req.originalUrl)
        .then((page) => {
          res.statusCode = 200;
          res.setHeader('Content-Type', 'text/html; charset=utf-8');
          res.setHeader('Cache-Control', 'no-cache');
          res.end(req.method === 'HEAD' ? undefined : page);
        })
        .catch(next);
    };

  return {
    name: 'niscoa:docs-pages',
    enforce: 'pre',

    configResolved(config) {
      logger = config.logger;
    },

    config() {
      const input: Record<string, string> = {};
      for (const [id, url] of ids) input[url === DOCS_BASE ? 'docs' : `docs-${url.split('/')[2]}`] = id;
      return { build: { rolldownOptions: { input } } };
    },

    buildStart() {
      cache = null;
      for (const file of sources) this.addWatchFile(file);
    },

    resolveId(id) {
      return ids.has(id) ? id : undefined;
    },

    load(id) {
      const url = ids.get(id);
      if (url === undefined) return undefined;
      const html = site().get(url);
      if (html === undefined) this.error(`docs: no page for ${url}`);
      return html;
    },

    configureServer(server) {
      server.watcher.add(sources);
      const onChange = (file: string) => {
        const changed = resolve(file);
        if (!sources.includes(changed)) return;
        cache = null;
        // Reload only the open pages that show this file. "*" would reload every
        // open page of the site each time someone saves a document.
        for (const url of pagesOf(changed)) server.ws.send({ type: 'full-reload', path: `${url}index.html` });
      };
      server.watcher.on('change', onChange);
      server.watcher.on('add', onChange);
      server.middlewares.use(middleware(server));
    },

    configurePreviewServer(server) {
      // Static files: "/docs/api/" (and "/docs/api") is dist/docs/api/index.html.
      server.middlewares.use((req, res, next) => {
        if (!req.url) return next();
        const queryAt = req.url.indexOf('?');
        const path = queryAt === -1 ? req.url : req.url.slice(0, queryAt);
        const url = path.startsWith(DOCS_BASE.slice(0, -1)) ? pageFor(path) : undefined;
        if (!url) return next();
        if (!path.endsWith('/') && !path.endsWith('.html')) {
          res.statusCode = 301;
          res.setHeader('Location', url);
          res.end();
          return;
        }
        req.url = `${url}index.html${queryAt === -1 ? '' : req.url.slice(queryAt)}`;
        next();
      });
    },
  };
}

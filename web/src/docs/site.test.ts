/**
 * The docs site, built from small fixed documents. The repository's real
 * documents change while other people edit them, so they are checked by the
 * build and by scripts/check-links.mjs over the built pages, not here.
 */
import { describe, expect, it } from 'vitest';
import { DOC_PAGES, LABELS, pageUrl, sourcePaths, SITE_STATUS } from './pages';
import { buildDocsSite } from './site';

const FIXTURES: Record<string, string> = {
  'README.md': [
    '# Niscoa',
    '',
    'Intro.',
    '',
    '## Status',
    '',
    'Early devnet draft.',
    '',
    '## Documents',
    '',
    '- [docs/PROTOCOL.md](docs/PROTOCOL.md): cryptography.',
    '',
    'An out of date line.',
    '',
    '## Licence',
    '',
    'Apache License 2.0. See [LICENSE](LICENSE).',
  ].join('\n'),
  'docs/PROTOCOL.md': [
    '# Niscoa Protocol v1 (devnet)',
    '',
    '## 3. Composite signature',
    '',
    'Both must be valid. Groups of digits: 262 144 bytes.',
    '',
    '### 3.1 Message representative',
    '',
    'See [the API](API.md#2-shared-types) and RFC 8032 section 5.1.6.',
  ].join('\n'),
  'docs/ARCHITECTURE.md': [
    '# Niscoa architecture',
    '',
    '## 1. Shape of the system',
    '',
    '```',
    " user's device                     operator's machine",
    '+-------------+                   +---------------+',
    '| browser tab |<----------------->| niscoa-node   |',
    '+-------------+                   +---------------+',
    '```',
    '',
    'Signatures follow PROTOCOL 3.1. The JSON is that of `docs/API.md` (sections 2) under the rules of section 3.',
    '',
    '## 3. Crate contracts',
    '',
    '```',
    'a --x--> b',
    '```',
    '',
    '| Field | Meaning |',
    '|---|---|',
    '| `id` | The order id. |',
    '',
    '| A | B | C |',
    '|---|---|---|',
    '| one | a sentence that is long enough to need a readable width on a phone | three |',
    '',
    '| A | B | C | D | E |',
    '|---|---|---|---|---|',
    '| one | a sentence that is long enough to need a readable width on a phone | three | four | five |',
    '',
    '## 6. Build, test and run',
    '',
    '```sh',
    'cargo test --workspace',
    '```',
  ].join('\n'),
  'docs/API.md': ['# Niscoa API', '', '## 2. Shared types', '', 'Types. See section 2.'].join('\n'),
  'docs/LIVE-TRADING.md': ['# Live trading', '', '## 1. Venues', '', 'Text.'].join('\n'),
  'docs/SAFE.md': ['# Safe', '', '## 1. What it is', '', 'Text.'].join('\n'),
};

function read(path: string): string {
  const text = FIXTURES[path];
  if (text === undefined) throw new Error(`missing ${path}`);
  return text;
}

const REPO = 'https://github.com/yusufbadar/niscoa';
const warnings: string[] = [];
const site = buildDocsSite(read, REPO, (message) => warnings.push(message));
const page = (slug: string | null) => site.get(pageUrl(slug)) ?? '';

const idsOf = (html: string) => new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((match) => match[1]));

/** [href, text] of each link in the first `<nav class="...">` with this class. */
function navLinks(html: string, navClass: string): string[][] {
  const nav = new RegExp(`<nav class="${navClass}"[^>]*>([\\s\\S]*?)</nav>`).exec(html)?.[1] ?? '';
  return [...nav.matchAll(/<a\b[^>]*\shref="([^"]+)"[^>]*>([\s\S]*?)<\/a>/g)].map(([, href = '', text = '']) => [
    href,
    text.replace(/<[^>]+>/g, '').trim(),
  ]);
}

describe('docs site', () => {
  it('reads every source it needs', () => {
    expect(sourcePaths().sort()).toEqual(Object.keys(FIXTURES).sort());
  });

  it('builds the index and one page per document', () => {
    expect([...site.keys()]).toEqual([pageUrl(null), ...DOC_PAGES.map((entry) => pageUrl(entry.slug))]);
  });

  it('labels every page with how far it is built', () => {
    const expected: Record<string, string> = {
      protocol: LABELS.partlyBuilt,
      architecture: LABELS.partlyBuilt,
      api: LABELS.notBuilt,
      'live-trading': LABELS.design,
      safe: LABELS.design,
      build: LABELS.build,
    };
    for (const entry of DOC_PAGES) {
      const label = /<p class="docs-label">([^<]*)<\/p>/.exec(page(entry.slug))?.[1];
      expect([entry.slug, label]).toEqual([entry.slug, expected[entry.slug]]);
      // Link previews show the description without the page, so it carries the label.
      expect(page(entry.slug)).toContain(`<meta name="description" content="${entry.summary} ${expected[entry.slug]}">`);
    }
  });

  it('says the status once on the index, in the footer, and reserves no empty visual', () => {
    expect(page(null).split(SITE_STATUS).length - 1).toBe(1);
    expect(page(null)).toContain(`<p class="site-footer__status">${SITE_STATUS}</p>`);
    expect(page(null)).not.toMatch(/docs-index__lede|run in your browser|docs-status|data-docs-visual/);
  });

  it('has exactly one visual, the FluxLines tile in the index header, and none on any other page', () => {
    const tiles = (html: string) => [...html.matchAll(/<div class="island docs-index__visual"[^>]*><\/div>/g)].map((match) => match[0]);
    const index = page(null);
    const [tile, ...more] = tiles(index);
    expect(more).toEqual([]);
    expect(tile).toBeDefined();
    // Decorative, only from 64rem, filled by the island loader (nothing in it to read).
    expect(tile).toContain('data-island-name="flux-lines"');
    expect(tile).toContain('data-island-media="(min-width: 64rem)"');
    expect(tile).toContain('aria-hidden="true"');
    const props = JSON.parse(/data-island-props='([^']*)'/.exec(tile ?? '')?.[1] ?? '{}') as Record<string, unknown>;
    expect(props).toMatchObject({ scale: 3, opacity: 0.5, mouseInteraction: false, clickSwirl: false, reducedMotion: 'still' });
    // It sits in the header, after the title.
    expect(index).toMatch(/<header class="docs-index__head">\s*<h1 class="docs-title">Docs<\/h1>\s*<div class="island docs-index__visual"/);
    expect(index.match(/data-island-name=/g)?.length).toBe(1);
    expect(index.match(/__visual\b/g)?.length).toBe(1);
    for (const [url, html] of site) {
      if (url === pageUrl(null)) continue;
      expect([url, /data-island|docs-index__visual|data-docs-visual|__visual\b/.test(html)]).toEqual([url, false]);
    }
  });

  it('has one h1 and unique ids on every page', () => {
    for (const [url, html] of site) {
      expect([url, html.match(/<h1\b/g)?.length]).toEqual([url, 1]);
      const ids = [...html.matchAll(/\sid="([^"]+)"/g)].map((match) => match[1]);
      expect([url, ids.length]).toEqual([url, new Set(ids).size]);
    }
  });

  it('has no image, no frame and no script but the small optional one on each page', () => {
    for (const [url, html] of site) {
      expect([url, /<img\b|<iframe\b/.test(html)]).toEqual([url, false]);
      const scripts = [...html.matchAll(/<script\b[^>]*>/g)].map((match) => match[0]);
      // The index marks scripting before first paint (for its tile's box) and loads the tile's script.
      const expected =
        url === pageUrl(null) ? ['<script>', '<script type="module" src="/src/docs/index-visual.ts">'] : ['<script type="module" src="/src/docs/enhance.ts">'];
      expect([url, scripts]).toEqual([url, expected]);
    }
  });

  it('every link inside the docs goes to a page and an id that exist', () => {
    const broken: string[] = [];
    for (const [url, html] of site) {
      for (const [, href = ''] of html.matchAll(/\shref="([^"]+)"/g)) {
        if (/^(https?:|mailto:)/.test(href) || !(href.startsWith('#') || href.startsWith('/docs/'))) continue;
        const [path = '', hash] = href.split('#');
        const target = path === '' ? url : path;
        const html2 = site.get(target);
        if (html2 === undefined) broken.push(`${url} -> ${href}`);
        else if (hash && !idsOf(html2).has(decodeURIComponent(hash))) broken.push(`${url} -> ${href}`);
      }
    }
    expect(broken).toEqual([]);
  });

  it('links "PROTOCOL 3.1" to its heading, and leaves a bare section after another document alone', () => {
    const architecture = page('architecture');
    expect(architecture).toContain('<a class="docs-xref" href="/docs/protocol/#31-message-representative">PROTOCOL 3.1</a>');
    expect(architecture).toContain('under the rules of section 3.');
    expect(architecture).toContain('(sections 2)');
  });

  it('draws a known text diagram, links an unknown one to GitHub, and warns', () => {
    const architecture = page('architecture');
    expect(architecture).toContain('<figure class="docs-figure"><div class="fig-system">');
    expect(architecture).toContain(`<a href="${REPO}/blob/main/docs/ARCHITECTURE.md#1-shape-of-the-system">View as text</a>`);
    expect(architecture).toContain('<p class="docs-figure-missing">');
    expect(architecture).not.toMatch(/\+-{5,}|--x-->/);
    expect(warnings.some((message) => message.includes('changed after its figure was drawn'))).toBe(true);
    expect(warnings.some((message) => message.includes('has no drawn figure'))).toBe(true);
  });

  it('stacks tables of two to four columns and makes only boxes that can scroll a region', () => {
    const architecture = page('architecture');
    expect(architecture).toContain('<div class="docs-table docs-table--stack"><table style="--table-min:');
    expect(architecture).toContain('<td data-label="B">a sentence that is long enough');
    expect(architecture).toContain('<div class="docs-table" role="region" aria-label="Table: 3. Crate contracts" tabindex="0">');
  });

  it('keeps grouped digits together in running text', () => {
    expect(page('protocol')).toContain('262 144 bytes');
  });

  it('builds "Build and run" from README without its Documents list, then ARCHITECTURE 6', () => {
    const build = page('build');
    expect(build).toContain('<h1 class="docs-title">Build and run</h1>');
    expect(build).not.toMatch(/out of date line|id="documents"/);
    expect(build).toContain('id="licence"');
    expect(build).toContain('>ARCHITECTURE section 6</a>.');
    expect(build).toContain('cargo test --workspace');
  });

  it('has the landing page header and footer links', () => {
    const landing = Object.values(
      import.meta.glob('../../index.html', { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
    )[0];
    expect(landing).toBeDefined();
    const fill = (html: string) => html.replace(/%DOCS_URL%/g, '/docs/').replace(/%REPO_URL%/g, REPO);
    // The landing page links its own sections as "#how", the docs as "/#how".
    const absolute = (links: string[][]) => links.map(([href = '', text]) => [href.startsWith('#') ? `/${href}` : href, text]);
    const docs = page('protocol');
    expect(navLinks(docs, 'site-nav')).toEqual(absolute(navLinks(fill(landing ?? ''), 'site-nav')));
    expect(navLinks(docs, 'site-footer__nav')).toEqual(absolute(navLinks(fill(landing ?? ''), 'site-footer__nav')));
  });
});

/**
 * The HTML around the docs content: the same header, footer and classes as
 * the landing page (index.html), a list of the documents on the left and the
 * page's headings on the right. Pages read fully with JavaScript off. Document
 * pages load one small optional script (enhance.ts), and the index one for
 * its FluxLines tile (index-visual.ts).
 */
import { escapeHtml, type Heading } from './markdown.js';
import { DOC_PAGES, pageUrl, SITE_STATUS, type DocPage } from './pages.js';

const SPRITE = `<svg class="sprite" width="0" height="0" aria-hidden="true" focusable="false">
      <symbol id="mark-niscoa" viewBox="0 0 80 80">
        <path d="M0 80V20A60 60 0 0 1 60 80Z"/>
        <path d="M80 0V40A40 40 0 0 1 40 0Z"/>
      </symbol>
      <symbol id="mark-github" viewBox="0 0 16 16">
        <path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"/>
      </symbol>
    </svg>`;

/** The one optional script of a page: the document pages' extras, or the index's tile. */
type PageScript = 'enhance' | 'index-visual' | null;

function head(title: string, description: string, script: PageScript): string {
  // The index marks scripting before first paint, as the landing page does,
  // so its tile's box is there from the start and absent with scripting off.
  const jsClass = script === 'index-visual' ? "\n    <script>document.documentElement.classList.add('js')</script>" : '';
  return `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>${escapeHtml(title)}</title>
    <meta name="description" content="${escapeHtml(description)}">
    <meta name="color-scheme" content="dark">
    <link rel="icon" href="/favicon.ico" sizes="48x48">
    <link rel="icon" href="/favicon.svg" type="image/svg+xml">
    <link rel="apple-touch-icon" href="/apple-touch-icon.png">
    <link rel="manifest" href="/site.webmanifest">
    <meta name="theme-color" content="#050508">${jsClass}
    <link rel="stylesheet" href="/src/docs/docs.css">${
      script ? `\n    <script type="module" src="/src/docs/${script}.ts"></script>` : ''
    }
  </head>`;
}

/**
 * FluxLines in the index header (brief 0.I point 6): a 16rem by 14rem tile
 * from 64rem, mounted by the landing page's island loader (index-visual.ts).
 * Below 64rem it is not shown and no island code loads. FluxLines sizes its
 * shapes by the height of its box, and the tile is always 14rem tall: scale 3
 * is the size the motion judges chose for it.
 */
const FLUX_TILE_PROPS = {
  colors: ['#4b4b4f', '#b9b9bb', '#f5f5f7', '#d0d0d2', '#4b4b4f'],
  speed: 0.12,
  scale: 3,
  turbulence: 0.8,
  shimmer: 0.5,
  glow: 1.6,
  sharpness: 3.5,
  rimWidth: 0.2,
  lineWidth: 1,
  flowDirection: 'down',
  opacity: 0.5,
  mouseInteraction: false,
  clickSwirl: false,
  reducedMotion: 'still',
};

const FLUX_TILE = `<div class="island docs-index__visual" data-island-name="flux-lines" data-island-media="(min-width: 64rem)" data-island-props='${JSON.stringify(FLUX_TILE_PROPS)}' aria-hidden="true"></div>`;

/** A list: three short rules with a dot before each. */
const CONTENTS_ICON =
  '<svg class="docs-header__contents-icon" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" focusable="false">' +
  '<path d="M6 4h8M6 8h8M6 12h8"/><path d="M2.5 4h.01M2.5 8h.01M2.5 12h.01"/></svg>';

/** `contents`: a link to the page's contents, shown below 80rem where the contents sit above the text. */
function header(repoUrl: string, contents: boolean): string {
  return `<header class="site-header docs-header${contents ? ' docs-header--contents' : ''}" data-scrolled>
      <div class="site-header__inner container">
        <a class="brand" href="/" aria-label="Niscoa home">
          <svg class="brand__symbol" width="20" height="20" aria-hidden="true" focusable="false"><use href="#mark-niscoa"/></svg>
          <span class="wordmark brand__wordmark">Niscoa</span>
        </a>

        <nav class="site-nav" aria-label="Primary">
          <a class="site-nav__link" href="/#how">How it works</a>
          <a class="site-nav__link" href="/#security">Security</a>
          <a class="site-nav__link" href="/#wallets">Wallets</a>
          <a class="site-nav__link" href="/#trading">Trading</a>
          <a class="site-nav__link" href="${pageUrl(null)}" aria-current="page">Docs</a>
        </nav>

        <div class="site-header__actions">${
          contents
            ? `\n          <a class="docs-header__contents" href="#contents" aria-label="Contents">${CONTENTS_ICON}<span class="docs-header__contents-text">Contents</span></a>`
            : ''
        }
          <a class="button button--outline button--small button--github" href="${escapeHtml(repoUrl)}" target="_blank" rel="noopener" aria-label="GitHub (opens in a new tab)">
            <svg class="button__icon" width="16" height="16" aria-hidden="true" focusable="false"><use href="#mark-github"/></svg>
            <span class="button__text">GitHub</span>
          </a>
          <a class="button button--filled button--small" href="/app/wallet/create">Create account</a>
        </div>
      </div>
    </header>`;
}

function footer(repoUrl: string): string {
  return `<footer class="site-footer docs-footer">
      <div class="container">
        <nav class="site-footer__nav" aria-label="Footer">
          <a href="/#how">How it works</a>
          <a href="/#security">Security</a>
          <a href="/#wallets">Wallets</a>
          <a href="/#trading">Trading</a>
          <a href="${escapeHtml(repoUrl)}" target="_blank" rel="noopener">GitHub<span class="visually-hidden"> (opens in a new tab)</span></a>
          <a href="${pageUrl('protocol')}">Protocol</a>
          <a href="${pageUrl(null)}">Docs</a>
        </nav>
        <p class="site-footer__status">${SITE_STATUS}</p>
      </div>
    </footer>`;
}

/** The list of documents. `current` is a slug, or null for the index. */
function docList(current: string | null): string {
  const item = (href: string, name: string, isCurrent: boolean) =>
    `<li><a class="docs-nav__link" href="${href}"${isCurrent ? ' aria-current="page"' : ''}>${escapeHtml(name)}</a></li>`;
  return [
    '<ul class="docs-nav__list">',
    item(pageUrl(null), 'Overview', current === null),
    ...DOC_PAGES.map((page) => item(pageUrl(page.slug), page.name, page.slug === current)),
    '</ul>',
  ].join('\n');
}

/** Documents on the left at 64rem and wider, a disclosure above the page below that. */
function navigation(current: string | null): string {
  const list = docList(current);
  const currentName = current === null ? 'Overview' : (DOC_PAGES.find((page) => page.slug === current)?.name ?? '');
  return `<details class="docs-menu">
          <summary class="docs-menu__summary"><span>Documents</span><span class="docs-menu__current">${escapeHtml(currentName)}</span></summary>
          <nav class="docs-menu__nav" aria-label="Documents">
${list}
          </nav>
        </details>
        <nav class="docs-nav" aria-label="Documents">
${list}
        </nav>`;
}

/** The page's headings down to `depth` (2 or 3). */
function tocList(headings: readonly Heading[], depth: 2 | 3): string {
  const items = headings
    .filter((heading) => heading.depth >= 2 && heading.depth <= depth)
    .map(
      (heading) =>
        `<li class="docs-toc__item docs-toc__item--${heading.depth}"><a href="#${heading.id}">${escapeHtml(heading.text)}</a></li>`,
    );
  return items.length === 0 ? '' : `<ol class="docs-toc__list">\n${items.join('\n')}\n</ol>`;
}

function layout(options: {
  title: string;
  description: string;
  repoUrl: string;
  current: string | null;
  main: string;
  aside: string;
  wide: boolean;
  contents: boolean;
  /** The index's FluxLines tile and its script. */
  visual?: boolean;
}): string {
  const script: PageScript = options.contents ? 'enhance' : options.visual ? 'index-visual' : null;
  return `${head(options.title, options.description, script)}
  <body class="docs-body">
    <a class="skip-link" href="#main">Skip to content</a>

    ${SPRITE}

    ${header(options.repoUrl, options.contents)}

    <div class="docs-layout container${options.wide ? ' docs-layout--wide' : ''}">
        ${navigation(options.current)}
        <main id="main" class="docs-main">
${options.main}
        </main>
${options.aside}
    </div>

    ${footer(options.repoUrl)}
  </body>
</html>
`;
}

export function docPageHtml(options: { page: DocPage; title: string; body: string; headings: readonly Heading[]; repoUrl: string }): string {
  const { page, title, body, headings, repoUrl } = options;
  // The rail lists h2 and h3. The inline contents, above the text below
  // 80rem, list h2 only, so the page does not carry the long list twice.
  const toc = tocList(headings, 3);
  const inlineToc = tocList(headings, 2);
  const label = `\n            <p class="docs-label">${escapeHtml(page.label)}</p>`;
  const main = `          <article class="docs-article">
            <header class="docs-page-head">${label}
              <h1 class="docs-title">${escapeHtml(title)}</h1>
            </header>
${
  inlineToc
    ? `            <details class="docs-toc-inline" id="contents">
              <summary>On this page</summary>
              <nav aria-label="On this page">
${inlineToc}
              </nav>
            </details>\n`
    : ''
}            <div class="docs-prose">
${body}
            </div>
          </article>`;
  const aside = toc
    ? `        <aside class="docs-toc">
          <nav class="docs-toc__nav" aria-labelledby="toc-title">
            <p class="docs-toc__title" id="toc-title">On this page</p>
${toc}
          </nav>
        </aside>`
    : '';
  return layout({
    title: `${page.name}: Niscoa docs`,
    // Link previews show no label, so the description carries it.
    description: `${page.summary} ${page.label}`,
    repoUrl,
    current: page.slug,
    main,
    aside,
    wide: false,
    contents: inlineToc !== '',
  });
}

export function indexPageHtml(options: { repoUrl: string }): string {
  const cards = DOC_PAGES.map(
    (page) => `              <li>
                <a class="docs-card" href="${pageUrl(page.slug)}">
                  <span class="docs-card__name">${escapeHtml(page.name)}</span>
                  <span class="docs-card__summary">${escapeHtml(page.summary)}</span>${
                    page.tag ? `\n                  <span class="docs-card__label">${escapeHtml(page.tag)}</span>` : ''
                  }
                </a>
              </li>`,
  ).join('\n');
  const main = `          <div class="docs-index">
            <header class="docs-index__head">
              <h1 class="docs-title">Docs</h1>
              ${FLUX_TILE}
            </header>
            <h2 class="visually-hidden">Documents</h2>
            <ul class="docs-cards">
${cards}
            </ul>
          </div>`;
  return layout({
    title: 'Docs: Niscoa',
    description: 'Niscoa documentation: protocol, architecture, API, designs, and how to build and run it.',
    repoUrl: options.repoUrl,
    current: null,
    main,
    aside: '',
    wide: true,
    contents: false,
    visual: true,
  });
}

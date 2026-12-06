/**
 * The docs pages: which repository document each one shows, and the few
 * words the site adds (navigation names, one-line descriptions, labels).
 * Those words use only facts stated in the documents themselves.
 */

export interface DocSource {
  /** Repository-relative markdown file. */
  path: string;
  /** Only this level 2 section of the file (its leading number), if set. */
  section?: string;
  /** Level 2 sections of the file to leave out, by heading text. */
  drop?: string[];
}

export interface DocPage {
  /** URL segment under /docs/. */
  slug: string;
  /** Name in the navigation. */
  name: string;
  /** One line on the docs index. */
  summary: string;
  /** Small light label at the top of the page: how far the document is built. */
  label: string;
  /** The same, shorter, on the index tile. The index already says "Not audited". */
  tag?: string;
  /** Page heading when the source has none to give. */
  title?: string;
  sources: DocSource[];
}

export const DOCS_BASE = '/docs/';

/** One status wording for the whole site, the same as the landing footer. */
export const SITE_STATUS = 'Devnet preview. Test assets only. Not audited.';

/**
 * Page labels. They describe the document, so they say "Draft", and they
 * follow the repository: niscoa-types, -book, -feed and -paper exist, while
 * crypto, wallet, ledger, node and wasm are still stubs.
 */
export const LABELS = {
  partlyBuilt: 'Draft. Partly built. Not audited.',
  notBuilt: 'Draft. Not built yet.',
  design: 'Design. Not built.',
  build: 'Draft. Not audited.',
} as const;

export const DOC_PAGES: readonly DocPage[] = [
  {
    slug: 'protocol',
    name: 'Protocol',
    summary: 'Cryptography, signed formats, wallet links, threat model.',
    label: LABELS.partlyBuilt,
    tag: 'Partly built.',
    sources: [{ path: 'docs/PROTOCOL.md' }],
  },
  {
    slug: 'architecture',
    name: 'Architecture',
    summary: 'Crates, interfaces, node API, web app, and what is real versus simulated.',
    label: LABELS.partlyBuilt,
    tag: 'Partly built.',
    sources: [{ path: 'docs/ARCHITECTURE.md' }],
  },
  {
    slug: 'api',
    name: 'API',
    summary: 'The JSON of the node’s REST interface and WebSocket, and of the wasm package.',
    label: LABELS.notBuilt,
    tag: 'Not built yet.',
    sources: [{ path: 'docs/API.md' }],
  },
  {
    slug: 'live-trading',
    name: 'Live trading',
    summary: 'Design for venues, outside wallets and a waitlist.',
    label: LABELS.design,
    tag: LABELS.design,
    sources: [{ path: 'docs/LIVE-TRADING.md' }],
  },
  {
    slug: 'safe',
    name: 'Safe',
    summary: 'Design for a small Ethereum contract that holds one person’s coins.',
    label: LABELS.design,
    tag: LABELS.design,
    sources: [{ path: 'docs/SAFE.md' }],
  },
  {
    slug: 'build',
    name: 'Build and run',
    title: 'Build and run',
    summary: 'Requirements and commands for the Rust workspace and the web app.',
    label: LABELS.build,
    // README's "Documents" list repeats the navigation, and its last line is out of date.
    sources: [{ path: 'README.md', drop: ['Documents'] }, { path: 'docs/ARCHITECTURE.md', section: '6' }],
  },
];

export function pageUrl(slug: string | null): string {
  return slug === null ? DOCS_BASE : `${DOCS_BASE}${slug}/`;
}

/** Every repository file a docs page reads. */
export function sourcePaths(): string[] {
  return [...new Set(DOC_PAGES.flatMap((page) => page.sources.map((source) => source.path)))];
}

/**
 * The docs page that shows a whole repository file. A file that appears only
 * in part (ARCHITECTURE section 6 on "Build and run") maps to its own page.
 */
export function pageOfPath(path: string): string | undefined {
  const page = DOC_PAGES.find((candidate) =>
    candidate.sources.some((source) => source.path === path && source.section === undefined),
  );
  return page ? pageUrl(page.slug) : undefined;
}

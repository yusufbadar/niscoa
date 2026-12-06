/**
 * Markdown to HTML for the docs pages. Pure: no file access, no DOM, so the
 * Vite plugin (vite/docs-pages.ts) and the unit tests share it.
 *
 * - Headings get GitHub-style ids, so an anchor written for GitHub (for
 *   example `PROTOCOL.md#31-message-representative`) lands on the same heading.
 * - Links to other repository documents go to their docs page. Links to any
 *   other repository file go to GitHub.
 * - Plain text references such as "PROTOCOL 3.1", "section 10.6 of
 *   `docs/PROTOCOL.md`" or "section 4" become links to that heading.
 * - Raw HTML in a document is shown as text, so it can never break the page.
 * - Links keep only http, https and mailto schemes.
 * - Tables of two to four columns stack on phones. Wider tables and grids of
 *   numbers scroll sideways on phones, in a box that shows it can scroll.
 * - Text diagrams become drawn figures (figures.ts).
 */
import { Lexer, Marked, type Token, type Tokens } from 'marked';
import { figureFor, looksLikeDiagram } from './figures.js';

export interface Heading {
  depth: number;
  id: string;
  /** Plain text of the heading. */
  text: string;
  /** Leading section number ("3", "3.1"), or null when the heading has none. */
  number: string | null;
}

/** A parsed document, before rendering. Ids are already assigned. */
export interface PreparedDoc {
  /** Repository-relative path of the source, for example "docs/PROTOCOL.md". */
  sourcePath: string;
  /** Text of the leading level 1 heading, removed from the body. */
  title: string | null;
  headings: Heading[];
  tokens: Token[];
  ids: WeakMap<Token, string>;
}

export interface RenderContext {
  /** URL of the page the HTML goes into, for example "/docs/protocol/". */
  pageUrl: string;
  /** Docs page URL for a repository-relative markdown path, if it has one. */
  pageOf(path: string): string | undefined;
  /** URL (page and hash) of section `number` of the document at `path`. */
  sectionUrl(path: string, number: string): string | undefined;
  /** Base URL for links to repository files that have no docs page. */
  repoUrl: string;
  /** Told about a text diagram with no figure, or a figure drawn from older text. */
  warn?(message: string): void;
}

const ESCAPES: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (char) => ESCAPES[char] ?? char);
}

/**
 * GitHub-style heading ids: lower case, punctuation removed except "-" and
 * "_", each space becomes "-". A repeated id gets "-1", "-2" and so on.
 * One slugger per page, so ids are unique on the page.
 */
export class Slugger {
  private readonly seen = new Map<string, number>();

  slug(text: string): string {
    const base =
      text
        .toLowerCase()
        .trim()
        .replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, '')
        .replace(/ /g, '-') || 'section';
    let id = base;
    let count = this.seen.get(base) ?? 0;
    while (this.seen.has(id)) {
      count += 1;
      id = `${base}-${count}`;
    }
    this.seen.set(base, count);
    this.seen.set(id, 0);
    return id;
  }
}

/** Plain text of inline tokens, as GitHub uses it for the id. Tags are dropped. */
export function plainText(tokens: readonly Token[]): string {
  let out = '';
  for (const token of tokens) {
    if (token.type === 'html') continue;
    const children = (token as { tokens?: Token[] }).tokens;
    if (children && children.length > 0) out += plainText(children);
    else out += (token as { text?: string }).text ?? '';
  }
  return out;
}

const SECTION_NUMBER = /^(\d+(?:\.\d+)*)\.?\s/;

/**
 * Escapes a "<" that starts a line outside fenced code, so the lexer never
 * opens an HTML block. An unclosed one (<pre>, <script>, <style>, <textarea>)
 * would run to the end of the document and swallow its structure.
 */
export function escapeHtmlBlocks(source: string): string {
  let fence: string | null = null;
  return source
    .split('\n')
    .map((line) => {
      const marker = /^\s*(`{3,}|~{3,})/.exec(line)?.[1];
      if (marker) {
        if (fence === null) fence = marker;
        else if (marker[0] === fence[0] && marker.length >= fence.length) fence = null;
        return line;
      }
      if (fence !== null) return line;
      return line.replace(/^( {0,3}(?:>[ \t]?|(?:[-*+]|\d{1,9}[.)])[ \t]+)*)</, '$1&lt;');
    })
    .join('\n');
}

/** Lexes a document, takes its title off and gives every heading an id. */
export function prepare(source: string, sourcePath: string, slugger: Slugger): PreparedDoc {
  const tokens = new Lexer({ gfm: true }).lex(escapeHtmlBlocks(source)) as Token[];
  let title: string | null = null;
  const first = tokens.findIndex((token) => token.type !== 'space');
  const head = tokens[first];
  if (head && head.type === 'heading' && (head as Tokens.Heading).depth === 1) {
    title = plainText((head as Tokens.Heading).tokens).trim();
    tokens.splice(first, 1);
  }

  const headings: Heading[] = [];
  const ids = new WeakMap<Token, string>();
  const visit = (list: readonly Token[]) => {
    for (const token of list) {
      if (token.type === 'heading') {
        const heading = token as Tokens.Heading;
        const text = plainText(heading.tokens).trim();
        const id = slugger.slug(text);
        ids.set(token, id);
        headings.push({ depth: heading.depth, id, text, number: SECTION_NUMBER.exec(text)?.[1] ?? null });
      }
      // Headings can sit inside list items and blockquotes.
      const children = (token as { tokens?: Token[] }).tokens;
      if (children && token.type !== 'heading') visit(children);
      const items = (token as { items?: Token[] }).items;
      if (items) visit(items);
    }
  };
  visit(tokens);
  return { sourcePath, title, headings, tokens, ids };
}

/** Joins a relative link onto the folder of a repository-relative file. */
export function resolveRepoPath(fromFile: string, target: string): string {
  const parts = fromFile.split('/').slice(0, -1);
  for (const part of target.split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') parts.pop();
    else parts.push(part);
  }
  return parts.join('/');
}

/**
 * Where a link in a document goes on the site, or null for a scheme other
 * than http, https and mailto (javascript:, data: and the like).
 */
export function resolveHref(href: string, sourcePath: string, ctx: RenderContext): string | null {
  const scheme = /^\s*([a-z][a-z0-9+.-]*):/i.exec(href)?.[1]?.toLowerCase();
  if (scheme !== undefined) return scheme === 'http' || scheme === 'https' || scheme === 'mailto' ? href.trim() : null;
  if (href.startsWith('//')) return href;
  if (href.startsWith('#')) return href;
  const hashAt = href.indexOf('#');
  const pathPart = hashAt === -1 ? href : href.slice(0, hashAt);
  const hash = hashAt === -1 ? '' : href.slice(hashAt);
  const path = href.startsWith('/') ? pathPart.slice(1) : resolveRepoPath(sourcePath, pathPart);
  const page = ctx.pageOf(path);
  if (page !== undefined) return page === ctx.pageUrl ? hash || page : `${page}${hash}`;
  return `${ctx.repoUrl}/blob/main/${path}${hash}`;
}

/** Renders a prepared document to HTML. */
export function render(doc: PreparedDoc, ctx: RenderContext): string {
  const marked = new Marked({ gfm: true });
  let lastHeadingId = '';
  let lastHeadingText = '';
  const githubUrl = () => `${ctx.repoUrl}/blob/main/${doc.sourcePath}${lastHeadingId ? `#${lastHeadingId}` : ''}`;
  /** A box that may scroll is a labelled region and a tab stop. Others are neither. */
  const region = (kind: string, scrolls: boolean) =>
    scrolls ? ` role="region" aria-label="${escapeHtml(lastHeadingText ? `${kind}: ${lastHeadingText}` : kind)}" tabindex="0"` : '';

  marked.use({
    renderer: {
      heading(token) {
        const id = doc.ids.get(token) ?? '';
        lastHeadingId = id;
        lastHeadingText = plainText(token.tokens).trim();
        const inner = this.parser.parseInline(token.tokens);
        const tag = `h${token.depth}`;
        if (inner.includes('<a ')) {
          return `<${tag} id="${id}">${inner} <a class="docs-anchor" href="#${id}" aria-label="Link to this section">#</a></${tag}>\n`;
        }
        return `<${tag} id="${id}"><a class="docs-heading-link" href="#${id}">${inner}</a></${tag}>\n`;
      },
      code(token) {
        const text = token.text.replace(/\n$/, '');
        const langName = token.lang?.split(/\s/)[0] ?? '';
        if (looksLikeDiagram(text, langName)) {
          const where = `${doc.sourcePath} under "${lastHeadingText || 'the top'}"`;
          const figure = figureFor(text);
          const source = `<a href="${escapeHtml(githubUrl())}">View as text</a>`;
          if (!figure) {
            ctx.warn?.(`docs: a text diagram in ${where} has no drawn figure, so the page links to it on GitHub`);
            return `<p class="docs-figure-missing">This part has a diagram that is not drawn yet. ${source}.</p>\n`;
          }
          if (figure.stale) ctx.warn?.(`docs: the text diagram in ${where} changed after its figure was drawn (src/docs/figures.ts)`);
          return `<figure class="docs-figure">${figure.html}<figcaption class="docs-figure__source">${source}</figcaption></figure>\n`;
        }
        const lang = langName ? ` data-lang="${escapeHtml(langName)}"` : '';
        // About 40 characters fit across a phone.
        const scrolls = Math.max(...text.split('\n').map((line) => line.length)) > 40;
        return `<pre class="docs-code"${lang}${region('Code', scrolls)}><code>${token.escaped ? text : escapeHtml(text)}</code></pre>\n`;
      },
      // Short code stays on one line. Long code may wrap, so it never forces a box wider.
      codespan(token) {
        const short = token.text.length <= 24 ? ' class="nowrap"' : '';
        return `<code${short}>${escapeHtml(token.text)}</code>`;
      },
      // Raw HTML from a document is shown as text.
      html(token) {
        const shown = escapeHtml(token.text);
        return token.type === 'html' && (token as Tokens.HTML).block ? `<p>${shown}</p>\n` : shown;
      },
      link(token) {
        const href = resolveHref(token.href, doc.sourcePath, ctx);
        const inner = this.parser.parseInline(token.tokens);
        if (href === null) return inner;
        const title = token.title ? ` title="${escapeHtml(token.title)}"` : '';
        return `<a href="${escapeHtml(href)}"${title}>${inner}</a>`;
      },
      // No images on the site: an image becomes a link to the file.
      image(token) {
        const href = resolveHref(token.href, doc.sourcePath, ctx);
        const text = escapeHtml(token.text || token.href);
        return href === null ? text : `<a href="${escapeHtml(href)}">${text}</a>`;
      },
      table(token) {
        const head = token.header.map((cell) => this.tablecell(cell)).join('');
        // Tables of two to four columns stack on phones and never scroll. In
        // a stacked row of three or four, each cell after the first carries
        // its column name (data-label), which docs.css shows above it.
        const stacks = stacksOnPhones(token);
        const labels = token.header.map((cell, column) => {
          const name = plainText(cell.tokens).trim();
          return stacks && token.header.length > 2 && column > 0 && name ? ` data-label="${escapeHtml(name)}"` : '';
        });
        const rows = token.rows
          .map(
            (row) =>
              `<tr>${row.map((cell, column) => this.tablecell(cell).replace(/^<td\b/, `<td${labels[column] ?? ''}`)).join('')}</tr>`,
          )
          .join('\n');
        // A table that does not stack keeps a readable minimum width on
        // phones only (docs.css) and scrolls there.
        const min = tableMinWidth(token);
        const scrolls = !stacks && min.rem > PHONE_TEXT_REM;
        return (
          `<div class="docs-table${stacks ? ' docs-table--stack' : ''}"${region('Table', scrolls)}>` +
          `<table style="--table-min: ${min.css}">\n<thead><tr>${head}</tr></thead>\n<tbody>\n${rows}\n</tbody>\n</table></div>\n`
        );
      },
    },
  });

  const html = marked.parser(doc.tokens as Token[]);
  return keepNumbersWhole(linkSectionReferences(html, doc.sourcePath, ctx));
}

/** Width of the text column on a 390 px phone, in rem. */
const PHONE_TEXT_REM = 21.75;

/** A cell that is only a number, perhaps with a short unit: "64", "4 627 B", "~2.5 s". */
const NUMERIC_CELL = /^[~≈<>≤≥]?\s*[-+−]?\d[\d\s.,_]*(?:\s*(?:%|[A-Za-z]{1,5}))?$/;

/**
 * Two to four columns stack on phones. Five or more, or a grid of numbers
 * (most cells after the first column are numbers), keep their columns and
 * scroll, because their values are read across a row and down a column.
 */
export function stacksOnPhones(token: Tokens.Table): boolean {
  const columns = token.header.length;
  if (columns < 2 || columns > 4) return false;
  if (columns === 2) return true;
  let cells = 0;
  let numbers = 0;
  for (const row of token.rows) {
    for (const cell of row.slice(1)) {
      const text = plainText(cell.tokens).trim();
      if (text === '' || text === '-') continue;
      cells++;
      if (NUMERIC_CELL.test(text)) numbers++;
    }
  }
  return cells === 0 || numbers / cells < 0.6;
}

/**
 * The documents group digits with spaces ("262 144"). In running text the
 * space becomes a narrow no-break space, so a number never splits across
 * lines. Code keeps its bytes.
 */
export function keepNumbersWhole(html: string): string {
  const parts = html.split(/(<[^>]*>)/);
  let inCode = 0;
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i] ?? '';
    if (i % 2 === 1) {
      const tag = /^<(\/?)(code|pre)\b/i.exec(part);
      if (tag) inCode += tag[1] ? -1 : 1;
      continue;
    }
    if (inCode === 0 && part !== '') parts[i] = part.replace(/(\d) (?=\d{3}(?!\d))/g, '$1\u202f');
  }
  return parts.join('');
}

/**
 * The narrowest a table may get before its box scrolls sideways: each column
 * as wide as its longest cell, from 4 to 30 characters, plus cell padding.
 * Short columns stay narrow and a column of sentences keeps a readable width
 * on a phone instead of shrinking to one word per line.
 */
export function tableMinWidth(token: Tokens.Table): { css: string; rem: number } {
  const columns = token.header.length;
  let chars = 0;
  for (let column = 0; column < columns; column++) {
    let longest = 0;
    for (const row of [token.header, ...token.rows]) {
      longest = Math.max(longest, plainText(row[column]?.tokens ?? []).length);
    }
    // The first column holds names: about 16 characters is enough.
    chars += Math.min(column === 0 ? 16 : 30, Math.max(4, longest));
  }
  // 1ch of 14 px Albert Sans is about 0.5rem.
  return { css: `calc(${chars}ch + ${columns * 2}rem)`, rem: chars * 0.5 + columns * 2 };
}

/* ---------------------------------------------------------------------------
   Section references in running text
   --------------------------------------------------------------------------- */

/** Document names as the documents write them, and their files. */
const DOC_FILES: Record<string, string> = {
  PROTOCOL: 'docs/PROTOCOL.md',
  ARCHITECTURE: 'docs/ARCHITECTURE.md',
  API: 'docs/API.md',
  'LIVE-TRADING': 'docs/LIVE-TRADING.md',
  SAFE: 'docs/SAFE.md',
};

const NAME = '(?:docs/)?(PROTOCOL|ARCHITECTURE|API|LIVE-TRADING|SAFE)(?:\\.md)?';
const NUMBER = '(\\d+(?:\\.\\d+)*)';
/** A whole code span that names a document: `docs/PROTOCOL.md`. */
const CODE_DOC = new RegExp(`^${NAME}$`);
/**
 * In running text, leftmost match wins, then the first alternative:
 * 1. "PROTOCOL 10.6", "API.md section 2.3"
 * 2. "section 3 of PROTOCOL.md"
 * 3. "section 4", in the document being read
 */
const IN_TEXT = new RegExp(
  `\\b${NAME},? (?:sections? )?${NUMBER}(?![\\w-])` +
    `|\\b((?:[Ss]ections?) ${NUMBER}) of (?:the )?${NAME}\\b` +
    `|\\b((?:[Ss]ections?) ${NUMBER})(?![\\w-]|\\.\\d)`,
  'g',
);
/** Text that ends with a named standard: "RFC 8032 ", "FIPS 205, ", "BIP-322 ". */
const OTHER_STANDARD = /\b[A-Z]{2,}[- ]?\d[\w.-]*,? $/;
/** Text right after `docs/X.md`: " 6.8" or " section 6.8". */
const AFTER_CODE = new RegExp(`^(,? )((?:[Ss]ections? )?${NUMBER})(?![\\w-]|\\.\\d)`);
/** Text right before `docs/X.md`: "section 10.6 of ". */
const BEFORE_CODE = new RegExp(`\\b((?:[Ss]ections?) ${NUMBER})( of (?:the )?)$`);

const SKIP_TAGS = new Set(['a', 'pre', 'code', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6']);
/** A tag that starts or ends a block: a sentence never runs across it. */
const BLOCK_TAG = /^<\/?(?:p|li|td|th|tr|blockquote|h[1-6]|pre|ul|ol|table|div|figure)\b/i;
/** A document named in running text. */
const NAME_IN_TEXT = new RegExp(`\\b${NAME}\\b`, 'g');
/** The end of a sentence. */
const SENTENCE_END = /[.!?](?=\s|$)/g;

/** Files named in `text`, and whether a sentence ends in it (then only names after the last end count). */
function namedIn(text: string): { files: string[]; ends: boolean } {
  let start = 0;
  let ends = false;
  for (const match of text.matchAll(SENTENCE_END)) {
    // A dot followed by a space: "2.4" is not an end.
    start = (match.index ?? 0) + 1;
    ends = true;
  }
  const files = [...text.slice(start).matchAll(NAME_IN_TEXT)].map((match) => DOC_FILES[match[1] ?? ''] ?? '').filter(Boolean);
  return { files, ends };
}

function anchor(url: string, text: string): string {
  return `<a class="docs-xref" href="${escapeHtml(url)}">${text}</a>`;
}

/**
 * Turns section references in running text into links. Works on the rendered
 * HTML, outside links, code, preformatted blocks and headings. A reference to
 * a section that does not exist stays plain text.
 */
export function linkSectionReferences(html: string, sourcePath: string, ctx: RenderContext): string {
  const parts = html.split(/(<[^>]*>)/);
  const skip = new Map<string, number>();
  const skipping = () => [...skip.values()].some((count) => count > 0);
  const docInCode = (start: number): string | undefined => {
    // parts[start] is "<code>", parts[start + 1] its text, parts[start + 2] "</code>"
    if (!/^<code\b[^>]*>$/.test(parts[start] ?? '') || parts[start + 2] !== '</code>') return undefined;
    const name = CODE_DOC.exec(parts[start + 1] ?? '')?.[1];
    return name ? DOC_FILES[name] : undefined;
  };
  const url = (path: string, number: string) => {
    const found = ctx.sectionUrl(path, number);
    if (found === undefined) return undefined;
    const page = found.slice(0, found.indexOf('#') === -1 ? found.length : found.indexOf('#'));
    return page === ctx.pageUrl ? found.slice(page.length) : found;
  };

  /**
   * Documents named so far in the sentence being read. A bare "section N"
   * after another document's name may mean that document, so it stays text.
   */
  let named = new Set<string>();

  for (let i = 0; i < parts.length; i++) {
    const part = parts[i] ?? '';
    if (i % 2 === 1) {
      if (BLOCK_TAG.test(part)) named = new Set();
      const inCode = docInCode(i);
      if (inCode) named.add(inCode);
      const tag = /^<(\/?)([a-z0-9]+)/i.exec(part);
      if (tag?.[2] && SKIP_TAGS.has(tag[2].toLowerCase())) {
        const name = tag[2].toLowerCase();
        skip.set(name, (skip.get(name) ?? 0) + (tag[1] ? -1 : 1));
      }
      continue;
    }
    if (part === '') continue;
    if (skipping()) {
      // Link text such as "PROTOCOL 3.1" still names a document.
      if (!/^<\/?(?:pre|code)\b/.test(parts[i - 1] ?? '')) {
        const { files, ends } = namedIn(part);
        if (ends) named = new Set();
        for (const file of files) named.add(file);
      }
      continue;
    }

    let head = '';
    let body = part;
    let tail = '';

    const before = docInCode(i - 3);
    if (before) {
      const match = AFTER_CODE.exec(body);
      const target = match?.[3] ? url(before, match[3]) : undefined;
      if (match && target) {
        head = match[1] + anchor(target, match[2] ?? '');
        body = body.slice(match[0].length);
      }
    }
    const after = docInCode(i + 1);
    if (after) {
      const match = BEFORE_CODE.exec(body);
      const target = match?.[2] ? url(after, match[2]) : undefined;
      if (match && target) {
        tail = anchor(target, match[1] ?? '') + (match[3] ?? '');
        body = body.slice(0, match.index);
      }
    }

    body = body.replace(IN_TEXT, (whole, name1, number1, phrase2, number2, name2, phrase3, number3, offset: number, text: string) => {
      if (name1 && number1) {
        const target = url(DOC_FILES[name1] ?? '', number1);
        return target ? anchor(target, whole) : whole;
      }
      if (phrase2 && number2 && name2) {
        const target = url(DOC_FILES[name2] ?? '', number2);
        return target ? anchor(target, phrase2) + whole.slice(phrase2.length) : whole;
      }
      if (phrase3 && number3) {
        // "RFC 8032 section 5.1.6" is a section of another standard.
        if (OTHER_STANDARD.test(text.slice(0, offset))) return whole;
        // Another document named earlier in the sentence: the reference may be to it.
        const before = namedIn(text.slice(0, offset));
        const names = before.ends ? before.files : [...named, ...before.files];
        if (names.some((file) => file !== sourcePath)) return whole;
        const target = url(sourcePath, number3);
        return target ? anchor(target, phrase3) : whole;
      }
      return whole;
    });
    parts[i] = head + body + tail;
    const seen = namedIn(part);
    if (seen.ends) named = new Set();
    for (const file of seen.files) named.add(file);
  }
  return parts.join('');
}

/**
 * The part of a markdown source under one level 2 heading whose text starts
 * with `number` (for example "6" for "## 6. Build, test and run"), heading
 * included. Fenced code is skipped when looking for headings.
 */
export function sliceSection(source: string, number: string): string {
  const lines = source.split('\n');
  let fence: string | null = null;
  let start = -1;
  let end = lines.length;
  const heading = new RegExp(`^## ${number.replace(/\./g, '\\.')}\\.?\\s`);
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] ?? '';
    const marker = /^\s{0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (marker) {
      if (fence === null) fence = marker;
      else if (marker[0] === fence[0] && marker.length >= fence.length) fence = null;
      continue;
    }
    if (fence !== null) continue;
    if (start === -1 && heading.test(line)) start = i;
    else if (start !== -1 && /^#{1,2}\s/.test(line)) {
      end = i;
      break;
    }
  }
  return start === -1 ? '' : lines.slice(start, end).join('\n');
}

/**
 * The markdown source without the level 2 section titled `title` (its
 * heading and everything up to the next level 1 or 2 heading). Fenced code is
 * skipped when looking for headings.
 */
export function dropSection(source: string, title: string): string {
  const lines = source.split('\n');
  let fence: string | null = null;
  let start = -1;
  let end = lines.length;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i] ?? '';
    const marker = /^\s{0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (marker) {
      if (fence === null) fence = marker;
      else if (marker[0] === fence[0] && marker.length >= fence.length) fence = null;
      continue;
    }
    if (fence !== null) continue;
    if (start === -1 && line.trim() === `## ${title}`) start = i;
    else if (start !== -1 && /^#{1,2}\s/.test(line)) {
      end = i;
      break;
    }
  }
  return start === -1 ? source : [...lines.slice(0, start), ...lines.slice(end)].join('\n');
}

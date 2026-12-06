/**
 * Builds every docs page from the repository's markdown. Pure: the caller
 * passes a function that reads a repository-relative file, so the Vite plugin
 * reads the disk and the tests can pass fixed text.
 */
import { dropSection, prepare, render, Slugger, sliceSection, type Heading, type PreparedDoc, type RenderContext } from './markdown.js';
import { DOC_PAGES, pageOfPath, pageUrl, sourcePaths, type DocPage, type DocSource } from './pages.js';
import { docPageHtml, indexPageHtml } from './template.js';

export type ReadSource = (path: string) => string;

interface PreparedPage {
  page: DocPage;
  url: string;
  title: string;
  docs: PreparedDoc[];
  headings: Heading[];
}

/**
 * Markdown for one source of a page. A single section is taken out of its
 * file, its number is dropped from the heading (the page has no other
 * numbered sections) and a line says where it comes from.
 */
function sourceText(read: ReadSource, { path, section, drop = [] }: DocSource): string {
  const text = drop.reduce(dropSection, read(path));
  if (section === undefined) return text;
  const part = sliceSection(text, section);
  if (part === '') throw new Error(`docs: ${path} has no section ${section}`);
  const name = path.replace(/^docs\//, '').replace(/\.md$/, '');
  const [first = '', ...rest] = part.split('\n');
  return [first.replace(/^## \d+(?:\.\d+)*\.?\s+/, '## '), '', `From ${name} section ${section}.`, ...rest].join('\n');
}

/** All docs pages, keyed by URL path ("/docs/", "/docs/protocol/", ...). */
/** `warn` hears about text diagrams with no drawn figure, or a figure drawn from older text. */
export function buildDocsSite(read: ReadSource, repoUrl: string, warn?: (message: string) => void): Map<string, string> {
  const prepared: PreparedPage[] = DOC_PAGES.map((page) => {
    const slugger = new Slugger();
    const docs = page.sources.map((source) => prepare(sourceText(read, source), source.path, slugger));
    const title = page.title ?? docs[0]?.title ?? page.name;
    return { page, url: pageUrl(page.slug), title, docs, headings: docs.flatMap((doc) => doc.headings) };
  });

  // Section number to URL, for every file that has a page of its own.
  const sections = new Map<string, Map<string, string>>();
  for (const { page, url, docs } of prepared) {
    page.sources.forEach((source, index) => {
      const doc = docs[index];
      if (!doc || source.section !== undefined) return;
      const byNumber = new Map<string, string>();
      for (const heading of doc.headings) {
        if (heading.number !== null && !byNumber.has(heading.number)) byNumber.set(heading.number, `${url}#${heading.id}`);
      }
      sections.set(source.path, byNumber);
    });
  }

  const out = new Map<string, string>();
  out.set(pageUrl(null), indexPageHtml({ repoUrl }));
  for (const { page, url, title, docs, headings } of prepared) {
    const ctx: RenderContext = {
      pageUrl: url,
      pageOf: pageOfPath,
      sectionUrl: (path, number) => sections.get(path)?.get(number),
      repoUrl,
      ...(warn ? { warn } : {}),
    };
    const body = docs.map((doc) => render(doc, ctx)).join('\n');
    out.set(url, docPageHtml({ page, title, body, headings, repoUrl }));
  }
  return out;
}

export { sourcePaths };

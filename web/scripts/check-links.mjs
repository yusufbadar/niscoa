#!/usr/bin/env node
/**
 * Checks every internal link in the built site (web/dist by default).
 *
 *   node scripts/check-links.mjs [dist-folder]
 *
 * For each HTML file it reads every href and src. A link to another origin is
 * counted and skipped. Every other link must name a file in the folder: a
 * path ending in "/" is its index.html, and a path under /app/ that names no
 * file is the app shell (app/index.html), as niscoa-node and `vite preview`
 * serve it. A "#id" must exist as an id on the target page. Exits with 1 and
 * lists the broken links if any.
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const dist = resolve(process.argv[2] ?? join(webRoot, 'dist'));

if (!existsSync(dist)) {
  console.error(`no build at ${dist}. Run pnpm build first.`);
  process.exit(1);
}

function htmlFiles(dir) {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return htmlFiles(path);
    return name.endsWith('.html') ? [path] : [];
  });
}

/** The URL path a file is served at: dist/docs/api/index.html is /docs/api/. */
function urlOf(file) {
  const path = `/${relative(dist, file).split('\\').join('/')}`;
  return path.endsWith('/index.html') ? path.slice(0, -'index.html'.length) : path;
}

/** The file that answers a URL path, or null. */
function fileFor(path) {
  const decoded = decodeURIComponent(path);
  const direct = join(dist, decoded);
  if (decoded.endsWith('/')) {
    const index = join(direct, 'index.html');
    if (existsSync(index)) return index;
  } else if (existsSync(direct) && statSync(direct).isFile()) {
    return direct;
  }
  const last = decoded.slice(decoded.lastIndexOf('/') + 1);
  if ((decoded === '/app' || decoded.startsWith('/app/')) && !last.includes('.')) return join(dist, 'app', 'index.html');
  return null;
}

const idCache = new Map();
function idsOf(file) {
  let ids = idCache.get(file);
  if (!ids) {
    const html = readFileSync(file, 'utf8');
    ids = new Set([...html.matchAll(/\s(?:id|name)="([^"]+)"/g)].map((match) => match[1]));
    idCache.set(file, ids);
  }
  return ids;
}

const files = htmlFiles(dist).sort();
const broken = [];
let checked = 0;
let external = 0;
let anchors = 0;

for (const file of files) {
  const pageUrl = urlOf(file);
  const html = readFileSync(file, 'utf8');
  for (const [, attribute, raw] of html.matchAll(/\s(href|src)="([^"]*)"/g)) {
    const value = raw.replaceAll('&amp;', '&');
    if (value === '' || /^(?:[a-z][a-z0-9+.-]*:|\/\/)/i.test(value)) {
      if (value !== '') external += 1;
      continue;
    }
    checked += 1;
    const url = new URL(value, `http://site${pageUrl}`);
    const target = fileFor(url.pathname);
    if (!target) {
      broken.push(`${pageUrl}: ${attribute}="${raw}" (no file for ${url.pathname})`);
      continue;
    }
    if (url.hash.length > 1 && target.endsWith('.html')) {
      anchors += 1;
      const id = decodeURIComponent(url.hash.slice(1));
      if (!idsOf(target).has(id)) broken.push(`${pageUrl}: ${attribute}="${raw}" (no id "${id}" on ${urlOf(target)})`);
    }
  }
}

console.log(
  `checked ${checked} internal links (${anchors} with an anchor) in ${files.length} HTML files under ${relative(webRoot, dist) || dist}. ` +
    `${external} links to other origins skipped.`,
);
if (broken.length > 0) {
  console.error(`${broken.length} broken:\n${broken.map((line) => `  ${line}`).join('\n')}`);
  process.exit(1);
}
console.log('no broken links');

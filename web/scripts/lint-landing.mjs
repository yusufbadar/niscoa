#!/usr/bin/env node
/**
 * Runs Hallmark's sloplint over the landing page (index.html and src/landing).
 *
 *   pnpm lint:landing                                    static checks
 *   pnpm lint:landing --render --url http://localhost:5173/   plus the rendered checks
 *   pnpm lint:landing --stage hero --render --url http://localhost:5173/
 *
 * sloplint is not vendored. It is looked up, in order, at:
 *   1. $HALLMARK_SLOPLINT                     path to sloplint.mjs
 *   2. $HALLMARK_SKILL/scripts/sloplint.mjs   path to the Hallmark skill folder
 *   3. the path written in web/.sloplint-path (one line, not committed)
 *   4. ../.hallmark-skill/scripts/sloplint.mjs and ~/.claude/skills/hallmark/scripts/sloplint.mjs
 * Hallmark: https://github.com/nutlope/hallmark (MIT). The render tier needs Chrome
 * and puppeteer-core (a devDependency of this package).
 */
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const webRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');

/** The machine-local path file: first non-empty line that is not a comment. */
function localPath() {
  const file = join(webRoot, '.sloplint-path');
  if (!existsSync(file)) return undefined;
  const line = readFileSync(file, 'utf8')
    .split('\n')
    .map((text) => text.trim())
    .find((text) => text !== '' && !text.startsWith('#'));
  return line ? resolve(webRoot, line) : undefined;
}

const candidates = [
  process.env.HALLMARK_SLOPLINT,
  process.env.HALLMARK_SKILL && join(process.env.HALLMARK_SKILL, 'scripts', 'sloplint.mjs'),
  localPath(),
  join(webRoot, '..', '.hallmark-skill', 'scripts', 'sloplint.mjs'),
  join(homedir(), '.claude', 'skills', 'hallmark', 'scripts', 'sloplint.mjs'),
].filter(Boolean);

const sloplint = candidates.find((path) => existsSync(path));
if (!sloplint) {
  console.error('lint:landing: sloplint.mjs was not found. Looked in:');
  for (const path of candidates) console.error(`  ${path}`);
  console.error('Set HALLMARK_SLOPLINT to its path, or write the path in web/.sloplint-path.');
  console.error('Hallmark: https://github.com/nutlope/hallmark');
  process.exit(2);
}

const extra = process.argv.slice(2);
const args = [sloplint, 'index.html', 'src/landing', ...(extra.includes('--genre') ? [] : ['--genre', 'modern-minimal']), ...extra];
const result = spawnSync(process.execPath, args, { cwd: webRoot, stdio: 'inherit' });
process.exit(result.status ?? 1);

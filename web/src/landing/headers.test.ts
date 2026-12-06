import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const web = (path: string): string => readFileSync(fileURLToPath(new URL(`../../${path}`, import.meta.url)), 'utf8');

function inlineScripts(html: string): string[] {
  return [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((match) => match[1] ?? '');
}

function hash(source: string): string {
  return `'sha256-${createHash('sha256').update(source).digest('base64')}'`;
}

describe('public/_headers', () => {
  const headers = web('public/_headers');
  const csp = /Content-Security-Policy: (.+)/.exec(headers)?.[1] ?? '';

  it('allows every inline script by hash and nothing by unsafe-inline', () => {
    const scripts = [...inlineScripts(web('index.html')), ...inlineScripts(web('src/docs/template.ts'))];
    expect(scripts.length).toBeGreaterThan(0);
    for (const script of scripts) expect(csp).toContain(hash(script));
    expect(/script-src[^;]*unsafe-inline/.test(csp)).toBe(false);
  });

  it('connects only to this origin and the Bitfinex public feed', () => {
    expect(/connect-src ([^;]+)/.exec(csp)?.[1]).toBe("'self' wss://api-pub.bitfinex.com");
  });

  it('refuses framing', () => {
    expect(csp).toContain("frame-ancestors 'none'");
    expect(headers).toContain('X-Frame-Options: DENY');
  });
});

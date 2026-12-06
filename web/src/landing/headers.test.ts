import { describe, expect, it } from 'vitest';
import headers from '../../public/_headers?raw';
import indexHtml from '../../index.html?raw';
import docsTemplate from '../docs/template.ts?raw';

function inlineScripts(html: string): string[] {
  return [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((match) => match[1] ?? '');
}

async function hash(source: string): Promise<string> {
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(source)));
  return `'sha256-${btoa(String.fromCharCode(...digest))}'`;
}

describe('public/_headers', () => {
  const csp = /Content-Security-Policy: (.+)/.exec(headers)?.[1] ?? '';

  it('allows every inline script by hash and nothing by unsafe-inline', async () => {
    const scripts = [...inlineScripts(indexHtml), ...inlineScripts(docsTemplate)];
    expect(scripts.length).toBeGreaterThan(0);
    for (const script of scripts) expect(csp).toContain(await hash(script));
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

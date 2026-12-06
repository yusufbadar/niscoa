import { describe, expect, it } from 'vitest';
import { dropSection, keepNumbersWhole, prepare, render, resolveHref, Slugger, sliceSection, type RenderContext } from './markdown';

const REPO = 'https://github.com/example/repo';

/** A context with two documents: PROTOCOL (sections 3 and 3.1) and API (section 2). */
function context(pageUrl = '/docs/api/'): RenderContext {
  const pages: Record<string, string> = {
    'docs/PROTOCOL.md': '/docs/protocol/',
    'docs/API.md': '/docs/api/',
    'README.md': '/docs/build/',
  };
  const sections: Record<string, Record<string, string>> = {
    'docs/PROTOCOL.md': {
      '3': '/docs/protocol/#3-composite-signature',
      '3.1': '/docs/protocol/#31-message-representative',
    },
    'docs/API.md': { '2': '/docs/api/#2-shared-types' },
  };
  return {
    pageUrl,
    pageOf: (path) => pages[path],
    sectionUrl: (path, number) => sections[path]?.[number],
    repoUrl: REPO,
  };
}

function html(markdown: string, sourcePath = 'docs/API.md', pageUrl = '/docs/api/'): string {
  return render(prepare(markdown, sourcePath, new Slugger()), context(pageUrl));
}

describe('headings', () => {
  it('takes the leading level 1 heading off as the title', () => {
    const doc = prepare('# Niscoa Protocol v1 (devnet)\n\nStatus: draft.\n', 'docs/PROTOCOL.md', new Slugger());
    expect(doc.title).toBe('Niscoa Protocol v1 (devnet)');
    expect(render(doc, context())).not.toContain('<h1');
  });

  it('gives GitHub-style ids and keeps the section number', () => {
    const doc = prepare(
      '## 3. Composite signature\n\n### 3.1 Message representative\n\n#### GET /v1/chain/blocks/{height}\n\n### 5.1 `niscoa-crypto` additions\n',
      'docs/PROTOCOL.md',
      new Slugger(),
    );
    expect(doc.headings).toEqual([
      { depth: 2, id: '3-composite-signature', text: '3. Composite signature', number: '3' },
      { depth: 3, id: '31-message-representative', text: '3.1 Message representative', number: '3.1' },
      { depth: 4, id: 'get-v1chainblocksheight', text: 'GET /v1/chain/blocks/{height}', number: null },
      { depth: 3, id: '51-niscoa-crypto-additions', text: '5.1 niscoa-crypto additions', number: '5.1' },
    ]);
  });

  it('makes repeated ids unique on the page', () => {
    const slugger = new Slugger();
    expect([slugger.slug('Routes'), slugger.slug('Routes'), slugger.slug('Routes')]).toEqual(['routes', 'routes-1', 'routes-2']);
  });

  it('renders each heading as a link to its own id', () => {
    expect(html('## 2. Shared types\n')).toBe(
      '<h2 id="2-shared-types"><a class="docs-heading-link" href="#2-shared-types">2. Shared types</a></h2>\n',
    );
  });

  it('ignores lines that look like headings inside fenced code', () => {
    const doc = prepare('```\n#[cfg(feature = "native")]\n# not a heading\n```\n\n## Real\n', 'docs/API.md', new Slugger());
    expect(doc.headings.map((heading) => heading.id)).toEqual(['real']);
  });
});

describe('tables', () => {
  it('marks a two-column table to stack on phones, with no region or tab stop', () => {
    const out = html('## Limits\n\n| Name | Value |\n|---|---|\n| `max_len` | 64 |\n').replace(/\n/g, '');
    expect(out).toContain('<div class="docs-table docs-table--stack"><table style="--table-min: calc(12ch + 4rem)">');
    expect(out).toContain('<thead><tr><th>Name</th><th>Value</th></tr></thead>');
    expect(out).toContain('<tr><td><code class="nowrap">max_len</code></td><td>64</td></tr>');
  });

  it('keeps short columns narrow and gives a column of sentences a readable width', () => {
    const sentence = 'A long sentence in a table cell that would shrink to one word per line on a phone.';
    expect(html(`| # | Rule |\n|---|---|\n| 1 | ${sentence} |\n`)).toContain('<table style="--table-min: calc(34ch + 4rem)">');
  });

  it('stacks three or four columns on phones, each later cell named by its column', () => {
    const sentence = 'A long sentence in a table cell that would shrink to one word per line on a phone.';
    const out = html(`## 4. Limits\n\n| Name | Rule | \`Value\` |\n|---|---|---|\n| a | ${sentence} | 1 |\n`).replace(/\n/g, '');
    expect(out).toContain('<div class="docs-table docs-table--stack"><table');
    expect(out).toContain(`<tr><td>a</td><td data-label="Rule">${sentence}</td><td data-label="Value">1</td></tr>`);
    // Two columns need no names: the first cell names the row.
    expect(html('| a | b |\n|---|---|\n| 1 | 2 |\n')).not.toContain('data-label');
  });

  it('keeps five or more columns, and grids of numbers, as tables that scroll on phones', () => {
    const sentence = 'A long sentence in a table cell that would shrink to one word per line on a phone.';
    const wide = html(`## 4. Limits\n\n| Name | Rule | A | B | C |\n|---|---|---|---|---|\n| a | ${sentence} | 1 | 2 | 3 |\n`);
    expect(wide).toContain('<div class="docs-table" role="region" aria-label="Table: 4. Limits" tabindex="0">');
    expect(wide).not.toContain('data-label');
    const grid = html('| Suite | Bytes | Time |\n|---|---|---|\n| S1 | 4 627 B | 2.5 ms |\n| S2 | 64 | ~3 s |\n');
    expect(grid).toContain('<div class="docs-table"><table');
    expect(grid).not.toContain('data-label');
  });

  it('keeps an escaped pipe inside a cell', () => {
    expect(html('| a |\n|---|\n| `x\\|y` |\n').replace(/\n/g, '')).toContain('<td><code class="nowrap">x|y</code></td>');
  });
});

describe('code', () => {
  it('puts fenced code in a block and escapes it', () => {
    const out = html('```rust\npub fn f<T>(x: &T) -> Vec<u8>;\n```\n');
    expect(out).toBe(
      '<pre class="docs-code" data-lang="rust"><code>pub fn f&lt;T&gt;(x: &amp;T) -&gt; Vec&lt;u8&gt;;</code></pre>\n',
    );
  });

  it('makes a code block with lines too long for a phone a named region and a tab stop', () => {
    const line = 'cargo run -p niscoa-node -- --listen 127.0.0.1:8080 --web-dir web/dist';
    expect(html(`## Run\n\n\`\`\`sh\n${line}\n\`\`\`\n`)).toContain(
      '<pre class="docs-code" data-lang="sh" role="region" aria-label="Code: Run" tabindex="0">',
    );
  });

  it('escapes inline code, and keeps short code on one line', () => {
    expect(html('Call `a<b>()` now.\n')).toBe('<p>Call <code class="nowrap">a&lt;b&gt;()</code> now.</p>\n');
    expect(html('`a_function_name_longer_than_24_chars()`\n')).toBe('<p><code>a_function_name_longer_than_24_chars()</code></p>\n');
  });

  it('never opens an HTML block, so an unclosed one cannot swallow the rest', () => {
    const out = html('<pre>\nunclosed\n\n## Heading\n\nText.\n\n```\ncode\n```\n');
    expect(out).toContain('<h2 id="heading">');
    expect(out).toContain('<p>Text.</p>');
    expect(out).toContain('<pre class="docs-code"><code>code</code></pre>');
    expect(out).not.toMatch(/<pre>/);
    // A "<" at the start of a line inside fenced code is kept as written.
    expect(html('```\n<T>\n```\n')).toContain('<code>&lt;T&gt;</code>');
  });

  it('drops links with schemes other than http, https and mailto, keeping their text', () => {
    expect(html('[x](javascript:alert(1)) [y](JavaScript:alert(1)) [z](data:text/html,hi)\n')).toBe('<p>x y z</p>\n');
    expect(html('[m](mailto:a@example.com)\n')).toBe('<p><a href="mailto:a@example.com">m</a></p>\n');
    expect(resolveHref('javascript:alert(1)', 'docs/API.md', context())).toBeNull();
  });

  it('shows raw HTML as text, so it cannot break the page', () => {
    const out = html('Text <div class="x">inside</div> here.\n\n<script>alert(1)</script>\n\n</main>\n');
    expect(out).not.toMatch(/<(div|script|\/main)\b/);
    expect(out).toContain('&lt;div class=&quot;x&quot;&gt;inside&lt;/div&gt;');
    expect(out).toContain('&lt;script&gt;alert(1)&lt;/script&gt;');
  });
});

describe('links between documents', () => {
  it('sends a link to another document to its page and anchor', () => {
    expect(html('[composite](PROTOCOL.md#3-composite-signature)\n')).toBe(
      '<p><a href="/docs/protocol/#3-composite-signature">composite</a></p>\n',
    );
  });

  it('resolves paths from the folder of the source file', () => {
    const ctx = context();
    expect(resolveHref('docs/PROTOCOL.md', 'README.md', ctx)).toBe('/docs/protocol/');
    expect(resolveHref('../README.md#status', 'docs/API.md', ctx)).toBe('/docs/build/#status');
    expect(resolveHref('API.md#2-shared-types', 'docs/PROTOCOL.md', ctx)).toBe('#2-shared-types');
    expect(resolveHref('LICENSE', 'README.md', ctx)).toBe(`${REPO}/blob/main/LICENSE`);
    expect(resolveHref('../crates/niscoa-book/src/lib.rs', 'docs/API.md', ctx)).toBe(
      `${REPO}/blob/main/crates/niscoa-book/src/lib.rs`,
    );
    expect(resolveHref('https://csrc.nist.gov/', 'docs/API.md', ctx)).toBe('https://csrc.nist.gov/');
  });

  it('links "PROTOCOL 3.1" and "PROTOCOL.md section 3"', () => {
    const out = html('See PROTOCOL 3.1 and PROTOCOL.md section 3.\n');
    expect(out).toBe(
      '<p>See <a class="docs-xref" href="/docs/protocol/#31-message-representative">PROTOCOL 3.1</a> and ' +
        '<a class="docs-xref" href="/docs/protocol/#3-composite-signature">PROTOCOL.md section 3</a>.</p>\n',
    );
  });

  it('links "section 3 of `docs/PROTOCOL.md`" and "`docs/PROTOCOL.md` section 3"', () => {
    expect(html('As section 3 of `docs/PROTOCOL.md` says.\n')).toBe(
      '<p>As <a class="docs-xref" href="/docs/protocol/#3-composite-signature">section 3</a> of <code class="nowrap">docs/PROTOCOL.md</code> says.</p>\n',
    );
    expect(html('As `docs/PROTOCOL.md` section 3.1 says.\n')).toBe(
      '<p>As <code class="nowrap">docs/PROTOCOL.md</code> <a class="docs-xref" href="/docs/protocol/#31-message-representative">section 3.1</a> says.</p>\n',
    );
  });

  it('leaves a bare "section N" alone when the sentence named another document first', () => {
    // ARCHITECTURE 3.1: the rules are in API.md, not in ARCHITECTURE section 3.
    const sentence = 'The JSON is that of `docs/API.md` (sections 2.4 and 5.2) under the rules of section 3: camelCase keys.';
    const out = render(prepare(`${sentence}\n`, 'docs/PROTOCOL.md', new Slugger()), context('/docs/protocol/'));
    expect(out).not.toContain('docs-xref');
    // The next sentence starts afresh.
    const next = render(prepare(`${sentence} See section 3.\n`, 'docs/PROTOCOL.md', new Slugger()), context('/docs/protocol/'));
    expect(next).toContain('See <a class="docs-xref" href="#3-composite-signature">section 3</a>.');
  });

  it('links "section 2" to the same document, as a bare anchor on its own page', () => {
    expect(html('Types are in section 2.\n')).toBe(
      '<p>Types are in <a class="docs-xref" href="#2-shared-types">section 2</a>.</p>\n',
    );
    // The same words in a fragment shown on another page keep the full URL.
    expect(html('Types are in section 2.\n', 'docs/API.md', '/docs/build/')).toContain('href="/docs/api/#2-shared-types"');
  });

  it('does not take a section of another standard for one of ours', () => {
    const out = html('Signed as RFC 8032 section 3.1 says, and FIPS 205, section 3. Ours is section 3.\n', 'docs/PROTOCOL.md', '/docs/protocol/');
    expect(out.match(/docs-xref/g)).toHaveLength(1);
    expect(out).toContain('Ours is <a class="docs-xref" href="#3-composite-signature">section 3</a>.');
  });

  it('leaves unknown sections, code, headings and existing links alone', () => {
    const out = html('## PROTOCOL 3\n\nSection 9.9 and `PROTOCOL 3` and [PROTOCOL 3](https://example.com/).\n\n```\nPROTOCOL 3\n```\n');
    expect(out).not.toContain('docs-xref');
  });
});

describe('numbers', () => {
  it('joins digit groups with a narrow no-break space outside code', () => {
    expect(keepNumbersWhole('<p>At most 262 144 bytes, SCALE = 100 000 000. <code>1 000</code></p>')).toBe(
      '<p>At most 262\u202f144 bytes, SCALE = 100\u202f000\u202f000. <code>1 000</code></p>',
    );
    expect(keepNumbersWhole('<p>Sections 2 and 3, 12 345678.</p>')).toBe('<p>Sections 2 and 3, 12 345678.</p>');
  });
});

describe('dropSection', () => {
  it('removes one level 2 section and keeps the rest', () => {
    const source = ['# T', '## Status', 's', '## Documents', '- a', '```', '## not a heading', '```', 'line', '## Licence', 'l'].join('\n');
    expect(dropSection(source, 'Documents')).toBe(['# T', '## Status', 's', '## Licence', 'l'].join('\n'));
    expect(dropSection(source, 'Missing')).toBe(source);
  });
});

describe('sliceSection', () => {
  const source = [
    '# Title',
    '## 5. Web',
    'web',
    '## 6. Build, test and run',
    '```',
    '## not a heading',
    '```',
    '### 6.1 Sub',
    'text',
    '## 7. Next',
    'after',
  ].join('\n');

  it('takes one level 2 section with its subsections and code', () => {
    expect(sliceSection(source, '6')).toBe(
      ['## 6. Build, test and run', '```', '## not a heading', '```', '### 6.1 Sub', 'text'].join('\n'),
    );
  });

  it('gives an empty string when the section is missing', () => {
    expect(sliceSection(source, '9')).toBe('');
  });
});

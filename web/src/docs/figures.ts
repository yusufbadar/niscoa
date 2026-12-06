/**
 * Drawn figures for the diagrams that the documents write in text characters.
 * The site shows no figure made of text characters (brief part D), so each
 * such code block is replaced at build time by a figure in HTML and SVG with
 * the same words. The source files stay as they are, and each figure links to
 * its text version on GitHub.
 *
 * A figure is found by a phrase of its block. If the block's text has changed
 * since the figure was drawn, the figure is still used and the build warns, so
 * someone can redraw it. A text diagram with no figure is not shown: the page
 * links to it on GitHub and the build warns.
 */
import { escapeHtml } from './markdown.js';

type Lane = 'page' | 'worker' | 'Bitfinex';

/** One box of a chain. Text in backticks is set as code. */
type Node = string | { lane: Lane; text: string };

interface Edge {
  label?: string;
  /** Which way the arrow points along the chain, as read left to right. */
  dir: 'right' | 'left' | 'both';
}

interface Chain {
  nodes: Node[];
  /** One fewer than the nodes. */
  edges: Edge[];
}

interface Card {
  title: string;
  items: string[];
}

interface Group {
  title?: string;
  cards?: Card[];
  chains: Chain[];
  /** A line under the chains. */
  note?: string;
}

interface Figure {
  /** A phrase of the code block that names this figure. */
  phrase: string;
  /** The block's text, whitespace collapsed, when the figure was drawn. */
  drawnFrom: string;
  html: () => string;
}

/** Inline text: escaped, `code` set as code. */
function inline(text: string): string {
  return escapeHtml(text).replace(/`([^`]+)`/g, '<code>$1</code>');
}

const ARROW = (dir: Edge['dir']) =>
  `<svg class="fig-arrow fig-arrow--${dir}" viewBox="0 0 40 12" width="40" height="12" aria-hidden="true" focusable="false">` +
  '<path d="M2 6H38"/>' +
  (dir === 'left' || dir === 'both' ? '<path d="M7 1.5 2 6l5 4.5"/>' : '') +
  (dir === 'right' || dir === 'both' ? '<path d="M33 1.5 38 6l-5 4.5"/>' : '') +
  '</svg>';

/** Words a screen reader hears in place of the arrow. */
const SPOKEN: Record<Edge['dir'], string> = { right: 'to', left: 'from', both: 'to and from' };

function node(value: Node): string {
  if (typeof value === 'string') return `<span class="fig-node">${inline(value)}</span>`;
  return `<span class="fig-node"><span class="fig-node__lane">${escapeHtml(value.lane)}</span>${inline(value.text)}</span>`;
}

function edge(value: Edge): string {
  const label = value.label ? `<span class="fig-edge__label">${inline(value.label)}</span>` : '';
  return `<span class="fig-edge">${label}${ARROW(value.dir)}<span class="visually-hidden"> ${SPOKEN[value.dir]} </span></span>`;
}

/** Each arrow travels with the box after it, so a wrapped line never ends on an arrow. */
function chain(value: Chain): string {
  const parts = value.nodes.map((item, index) =>
    index === 0 ? node(item) : `<span class="fig-step">${edge(value.edges[index - 1] ?? { dir: 'right' })}${node(item)}</span>`,
  );
  return `<li class="fig-chain">${parts.join('')}</li>`;
}

function card(value: Card): string {
  return (
    `<div class="fig-box"><p class="fig-box__title">${inline(value.title)}</p>` +
    `<ul class="fig-box__list">${value.items.map((item) => `<li>${inline(item)}</li>`).join('')}</ul></div>`
  );
}

function flow(groups: Group[]): string {
  return groups
    .map((group) => {
      const title = group.title ? `<p class="fig-group__title">${inline(group.title)}</p>` : '';
      const cards = group.cards ? `<div class="fig-cards">${group.cards.map(card).join('')}</div>` : '';
      const note = group.note ? `<p class="fig-note">${inline(group.note)}</p>` : '';
      return `<div class="fig-group">${title}${cards}<ol class="fig-chains">${group.chains.map(chain).join('')}</ol>${note}</div>`;
    })
    .join('');
}

/** A vertical link between two blocks of the system figure. */
function link(dir: 'down' | 'both', label: string): string {
  const heads = dir === 'both' ? '<path d="M1.5 7 6 2l4.5 5"/><path d="M1.5 41 6 46l4.5-5"/>' : '<path d="M1.5 41 6 46l4.5-5"/>';
  return (
    `<div class="fig-link"><svg class="fig-link__line" viewBox="0 0 12 48" width="12" height="48" aria-hidden="true" focusable="false"><path d="M6 2V46"/>${heads}</svg>` +
    `<span class="fig-link__label">${inline(label)}</span></div>`
  );
}

/** ARCHITECTURE section 1: the browser, the node and Bitfinex. */
function systemFigure(): string {
  return `<div class="fig-system">
<div class="fig-zone"><p class="fig-zone__name">Bitfinex</p>${card({ title: '`wss://api-pub.bitfinex.com/ws/2`', items: ['raw order book, trades, ticker, candles'] })}</div>
${link('down', 'WebSocket opened by the page itself')}
<div class="fig-zone"><p class="fig-zone__name">User’s device</p>
<div class="fig-zone fig-zone--inner"><p class="fig-zone__name">Browser tab</p>
<div class="fig-pair">${card({ title: 'Page thread', items: ['React app (`web/`)', 'niscoa-wasm, terminal group: feed core, L3 book, paper engine, view model'] })}<span class="fig-pair__link">${ARROW('both')}<span class="visually-hidden"> talks to </span></span>${card({ title: 'Wallet worker', items: ['niscoa-wasm, wallet group: phrase, keys, keystore, signing, session keys'] })}</div>
</div></div>
${link('both', 'REST and WebSocket under `/v1`')}
<div class="fig-zone"><p class="fig-zone__name">Operator’s machine</p>${card({
    title: 'niscoa-node (Rust, axum)',
    items: [
      'sequencer loop (single writer)',
      'devnet ledger: pending block, block log',
      'sessions, budgets, reservations',
      'one order book per devnet market',
      'labelled bot, faucet',
    ],
  })}</div>
<p class="fig-note">niscoa (CLI): the same Rust wallet code, native. It talks to a node under <code>/v1</code>. It MAY read Bitfinex over its own connection, for its own user.</p>
</div>`;
}

const right = (label?: string): Edge => (label ? { dir: 'right', label } : { dir: 'right' });
const left = (label?: string): Edge => (label ? { dir: 'left', label } : { dir: 'left' });

export const FIGURES: readonly Figure[] = [
  {
    phrase: "user's device",
    drawnFrom:
      "user's device operator's machine +--------------------------------------------------------------+ +-----------------------------------+ | browser tab | | niscoa-node (Rust, axum) | | | | | | page thread wallet worker | | sequencer loop (single writer) | | +-----------------------------+ +------------------------+ | | devnet ledger: pending block, | | | React app (web/) | | niscoa-wasm, wallet | | | block log | | | niscoa-wasm, terminal group:| | group: phrase, keys, | | | sessions, budgets, reservations | | | feed core, L3 book, |<>| keystore, signing, | | | one order book per devnet market | | | paper engine, view model | | session keys | | | labelled bot, faucet | | +------^---------------^------+ +------------------------+ | +-----------------^-----------------+ +--------|---------------|-------------------------------------+ | | +------------- REST and WebSocket under /v1 ---------------+ | WebSocket opened by the page itself wss://api-pub.bitfinex.com/ws/2 (raw order book, trades, ticker, candles) niscoa (CLI): the same Rust wallet code, native. It talks to a node under /v1. It MAY read Bitfinex over its own connection, for its own user.",
    html: systemFigure,
  },
  {
    phrase: 'sequencer loop (one task, single writer)',
    drawnFrom:
      "async shell (tokio, axum) sequencer loop (one task, single writer) HTTP handlers, WebSocket connections --cmd--> Ledger (head, pending block) static files <-reply-- session store, budgets, reservations timers one MatchingBook per market faucet limits, bot, market data builders <--snapshots-- published read view and event streams",
    html: () =>
      flow([
        {
          cards: [
            { title: 'Async shell (tokio, axum)', items: ['HTTP handlers, WebSocket connections', 'static files', 'timers'] },
            {
              title: 'Sequencer loop (one task, single writer)',
              items: [
                'Ledger (head, pending block)',
                'session store, budgets, reservations',
                'one `MatchingBook` per market',
                'faucet limits, bot, market data builders',
                'published read view and event streams',
              ],
            },
          ],
          chains: [
            { nodes: ['async shell', 'sequencer loop'], edges: [right('cmd')] },
            { nodes: ['async shell', 'sequencer loop'], edges: [left('reply')] },
            { nodes: ['async shell', 'published read view and event streams'], edges: [left('snapshots')] },
          ],
        },
      ]),
  },
  {
    phrase: 'terminal.onFrame(text, now)',
    drawnFrom:
      "Paper venue WebSocket to Bitfinex (page) --text frame--> terminal.onFrame(text, now) feed core -> MarketEvent -> Book -> BookChange -> paper engine <--send[]------- TerminalOutput events[] -> store: orders, fills, notices Devnet venue WebSocket /v1/ws (page) -----JSON frame----> terminal.ingest(event, now) REST /v1 (page) <--> WalletClient signs; orders, cancels and reads go over REST Both timer, every 250 ms ---------> terminal.tick(now) requestAnimationFrame -------> terminal.view(options) -> TerminalView -> canvas (book, depth, tape), chart, DOM",
    html: () =>
      flow([
        {
          title: 'Paper venue',
          chains: [
            { nodes: ['WebSocket to Bitfinex (page)', '`terminal.onFrame(text, now)`'], edges: [right('text frame')] },
            {
              nodes: ['feed core', '`MarketEvent`', '`Book`', '`BookChange`', 'paper engine'],
              edges: [right(), right(), right(), right()],
            },
            { nodes: ['WebSocket to Bitfinex (page)', '`TerminalOutput`'], edges: [left('`send[]`')] },
            { nodes: ['`TerminalOutput`', 'store: orders, fills, notices'], edges: [right('`events[]`')] },
          ],
        },
        {
          title: 'Devnet venue',
          chains: [
            { nodes: ['WebSocket `/v1/ws` (page)', '`terminal.ingest(event, now)`'], edges: [right('JSON frame')] },
            { nodes: ['REST `/v1` (page)', '`WalletClient` signs'], edges: [{ dir: 'both' }] },
          ],
          note: 'Orders, cancels and reads go over REST.',
        },
        {
          title: 'Both',
          chains: [
            { nodes: ['timer, every 250 ms', '`terminal.tick(now)`'], edges: [right()] },
            {
              nodes: ['`requestAnimationFrame`', '`terminal.view(options)`', '`TerminalView`', 'canvas (book, depth, tape), chart, DOM'],
              edges: [right(), right(), right()],
            },
          ],
        },
      ]),
  },
  {
    phrase: 'worker: venue group of niscoa-wasm',
    drawnFrom:
      "page worker: venue group of niscoa-wasm Bitfinex setup form --- key, secret ------> Credential (wasm memory) ticket ------- bfx.preview ------> limits, rounding -------> OrderPreview review step -- bfx.place --------> [0,\"on\",null,{...}] ---------------------------> wss://api.bitfinex.com/ws/2 store <------- event \"bfx\" <------ decode channel 0: os on ou oc te tu ws wu n <--- feed Terminal <------------------------------------------------------------------- wss://api-pub.bitfinex.com/ws/2",
    html: () =>
      flow([
        {
          chains: [
            {
              nodes: [
                { lane: 'page', text: 'setup form' },
                { lane: 'worker', text: 'Credential (wasm memory)' },
              ],
              edges: [right('key, secret')],
            },
            {
              nodes: [{ lane: 'page', text: 'ticket' }, { lane: 'worker', text: 'limits, rounding' }, '`OrderPreview`'],
              edges: [right('`bfx.preview`'), right()],
            },
            {
              nodes: [
                { lane: 'page', text: 'review step' },
                { lane: 'worker', text: '`[0,"on",null,{...}]`' },
                { lane: 'Bitfinex', text: '`wss://api.bitfinex.com/ws/2`' },
              ],
              edges: [right('`bfx.place`'), right()],
            },
            {
              nodes: [
                { lane: 'page', text: 'store' },
                { lane: 'worker', text: 'decode channel 0: `os on ou oc te tu ws wu n`' },
                { lane: 'Bitfinex', text: '`wss://api.bitfinex.com/ws/2`' },
              ],
              edges: [left('event "bfx"'), left()],
            },
            {
              nodes: [
                { lane: 'page', text: 'feed `Terminal`' },
                { lane: 'Bitfinex', text: '`wss://api-pub.bitfinex.com/ws/2`' },
              ],
              edges: [left()],
            },
          ],
          note: 'The worker is the venue group of niscoa-wasm.',
        },
      ]),
  },
  {
    phrase: 'signs Withdraw (kind 1)',
    drawnFrom:
      "wallet worker page owner's wallet Safe | signs Withdraw (kind 1) | | | |---------------------------->| eth_sendTransaction ---------->| withdraw(...) ------->| checks, verify, instantNonce + 1 | | | | pays OWNER",
    html: () =>
      flow([
        {
          chains: [
            {
              nodes: [
                'wallet worker signs `Withdraw` (kind 1)',
                'page',
                'owner’s wallet',
                'Safe: checks, verify, `instantNonce + 1`, pays `OWNER`',
              ],
              edges: [right(), right('`eth_sendTransaction`'), right('`withdraw(...)`')],
            },
          ],
        },
      ]),
  },
  {
    phrase: 'sign RequestWithdraw (kind 3)',
    drawnFrom:
      "sign RequestWithdraw (kind 3) -> any account submits requestWithdraw -> Requested event, readyAt = now + DELAY ... DELAY passes, anyone can watch, the Safe key can cancel ... any account calls execute() -> the Safe pays the signed recipient -> Executed event",
    html: () =>
      flow([
        {
          chains: [
            {
              nodes: ['sign `RequestWithdraw` (kind 3)', 'any account submits `requestWithdraw`', '`Requested` event, `readyAt = now + DELAY`'],
              edges: [right(), right()],
            },
          ],
          note: '`DELAY` passes, anyone can watch, the Safe key can cancel.',
        },
        {
          chains: [
            {
              nodes: ['any account calls `execute()`', 'the Safe pays the signed recipient', '`Executed` event'],
              edges: [right(), right()],
            },
          ],
        },
      ]),
  },
];

const collapse = (text: string) => text.replace(/\s+/g, ' ').trim();

/** True for a code block with no language that draws boxes or arrows out of characters. */
export function looksLikeDiagram(text: string, lang: string | undefined): boolean {
  if (lang && lang !== 'text' && lang !== 'txt') return false;
  return /-{2,}>|<-{2,}|\+-{3,}|-{3,}\+|\s->\s.*\s->\s|^\s*\|.*\|\s*$/m.test(text);
}

export interface FigureResult {
  html: string;
  /** Set when the block changed after its figure was drawn. */
  stale: boolean;
}

/** The drawn figure for a text diagram, if there is one. */
export function figureFor(text: string): FigureResult | undefined {
  const found = FIGURES.find((figure) => text.includes(figure.phrase));
  if (!found) return undefined;
  return { html: found.html(), stale: collapse(text) !== found.drawnFrom };
}

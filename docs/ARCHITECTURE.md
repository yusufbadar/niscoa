# Niscoa architecture

This document is the engineering contract for the repository. `docs/PROTOCOL.md` is the authority for cryptography and signed formats; this file covers code layout, public interfaces and data flow.

## 1. Shape of the system

```
                     browser (one tab)                                        your machine or a server
┌───────────────────────────────────────────────────────────┐        ┌──────────────────────────────────┐
│ web/  (TypeScript, React for the app, plain HTML landing) │        │ niscoa-node  (Rust, axum)         │
│   │                                                       │  REST  │  devnet ledger + sequencer        │
│   ▼                                                       │◄──────►│  accounts, sessions, grants       │
│ niscoa-wasm  (Rust compiled to WebAssembly)               │   WS   │  matching engine: devnet markets  │
│   keys, signing, keystore, wallet links                   │        │  faucet, wallet links             │
│   feed parser → L3 book → paper engine                    │        └──────────────────────────────────┘
└───────────────▲───────────────────────────────────────────┘
                │ WebSocket, direct from the user's browser
        Bitfinex public API (raw order book, trades, candles)
```

Rules that shape everything

1. **Secrets stay on the device.** Keys are generated, stored and used inside `niscoa-wasm` (or the CLI). The node never receives a secret.
2. **Market data is not relayed.** Bitfinex's market data terms forbid redistribution, so each user's own client connects to Bitfinex. The node only offers a market proxy when started with `--market-proxy`, for a single user running it for themselves.
3. **Two venues, one terminal.**
   - *Paper*: live Bitfinex L3 in the browser; fills are simulated locally by the Rust paper engine. Works without an account.
   - *Devnet*: Niscoa's own markets on the node; orders are signed with a post-quantum session key, matched by the Rust matching engine and settled on the devnet ledger.
4. **No floats in the core.** Prices, quantities and balances are fixed-point integers at 10^-8. JSON carries them as decimal strings.
5. **Deterministic cores.** Book, matching, paper and ledger take inputs and time as arguments and do no I/O.

## 2. Repository layout

```
Cargo.toml                workspace (resolver 3, edition 2024), shared dependency versions, lints
crates/
  niscoa-types/           fixed-point numbers, ids, shared enums; no crypto, no I/O
  niscoa-crypto/          suite S1: composite and recovery signatures, KEM, addresses, derivation, keystore, canonical encoding
  niscoa-wallet/          legacy wallets (BTC, ETH, SOL): derivation, message signing, NLINK attestations
  niscoa-ledger/          transactions, accounts, state transition, blocks, Merkle, sessions and grants
  niscoa-book/            L3 order book and matching engine
  niscoa-paper/           paper account: queue-aware fills, positions, P&L, journal, statistics
  niscoa-feed/            Bitfinex protocol state machine (sans-I/O) and a native transport behind a feature
  niscoa-node/            binary `niscoa-node`: REST + WebSocket server, devnet sequencer
  niscoa-wasm/            wasm-bindgen facade used by the web app
  niscoa-cli/             binary `niscoa`
web/                      Vite project: landing page (static) and the app (React)
docs/                     PROTOCOL.md, ARCHITECTURE.md, API.md, SECURITY.md
niscoa-logo-kit/          brand source files
```

Dependency direction (an arrow means "depends on"):

```
types ◄── crypto ◄── wallet ◄── ledger ◄── node
  ▲          ▲                      ▲        ▲
  ├── book ◄─┼── paper ─────────────┼────────┤
  └── feed ──┴──────────────────────┴── wasm, cli
```

`niscoa-types`, `niscoa-crypto`, `niscoa-wallet`, `niscoa-ledger`, `niscoa-book`, `niscoa-paper` and the default (sans-I/O) build of `niscoa-feed` must compile for `wasm32-unknown-unknown`.

Workspace lints: `unsafe_code = "forbid"`; in `types`, `book`, `paper`, `ledger`: `clippy::float_arithmetic = "deny"`.

## 3. Crate contracts

Signatures below are the required public surface. Implementers may add items but must not rename these.

### 3.1 niscoa-types

```rust
pub const SCALE: u64 = 100_000_000;                 // 10^8
pub struct Price(i64);  pub struct Qty(u64);        // raw fixed-point values
pub struct Notional(i128); pub struct Amount(u128); // quote value; ledger balance in base units
pub enum Rounding { Down, Up, HalfEven }
pub fn parse_fixed(token: &str, scale: u32) -> Option<i64>;   // exact; handles sign, fraction, exponent; None instead of rounding
impl Price / Qty / Amount { from_raw, raw, parse(&str) -> Result<_, FixedError>, Display (plain decimal, no exponent, trailing zeros trimmed), checked_add, checked_sub }
pub fn notional(p: Price, q: Qty, r: Rounding) -> Notional;
pub enum Side { Bid, Ask }            // serde "buy" | "sell"; Side::opposite()
pub struct OrderId(pub u64); pub struct TsNanos(pub u64);
pub struct AssetId(String);           // 1..=16 chars of A-Z, 0-9
pub struct MarketId(String);          // "BASE-QUOTE", e.g. "BTC-USD"; base()/quote()
pub enum Timeframe { M1, M5, M15, M30, H1, H4, D1, W1 }       // serde "1m" .. "1w"
pub enum Tif { Gtc, Ioc, Fok }   pub enum OrderKind { Limit(Price), Market }
```

All numeric types serialize to and from decimal strings with serde. `OrderId` serializes as a string.

### 3.2 niscoa-crypto

```rust
pub mod nce;        // Encoder / Decoder for the canonical encoding (PROTOCOL.md section 7); trait Canonical { fn encode(&self, e: &mut Encoder); fn decode(d: &mut Decoder) -> Result<Self, NceError> }
pub mod hash;       // sha3_256, sha512, tagged(tag, parts) -> [u8; 32]
pub mod ctx;        // TX, BLOCK, GRANT, REQ, ORDER, LINK, AUTH, RECOVER  (&'static [u8])

pub enum Network { Mainnet, Testnet }                       // hrp "nis" | "tnis"
pub struct Address { /* version + 32-byte commitment */ }   // FromStr / Display = bech32m; serde string; Canonical
pub struct AccountPublicKey([u8; 2624]); pub struct AccountSignature([u8; 4691]);
pub struct SessionPublicKey([u8; 1984]); pub struct SessionSignature([u8; 3373]);
pub struct RecoveryPublicKey([u8; 64]);  pub struct RecoverySignature(Box<[u8; 29792]>);
pub struct KemPublicKey([u8; 1216]);

pub struct Mnemonic;            // generate() -> 24 words; parse(&str); phrase(); to_seed(passphrase) -> Seed (zeroized)
pub struct AccountKeys;         // derive(seed: &Seed, account_index: u32) -> Self
impl AccountKeys {
    pub fn public(&self) -> AccountPublicKey;
    pub fn recovery_public(&self) -> RecoveryPublicKey;
    pub fn kem_public(&self) -> KemPublicKey;
    pub fn address(&self, net: Network) -> Address;
    pub fn sign(&self, ctx: &[u8], msg: &[u8]) -> AccountSignature;            // hedged
    pub fn sign_recovery(&self, msg: &[u8]) -> RecoverySignature;              // slow (~0.2 s native, ~1 s wasm)
    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>, CryptoError>;
}
pub struct SessionKeys;         // generate() ; public() ; sign(ctx, msg) -> SessionSignature ; to_bytes()/from_bytes() (64-byte seed)
pub fn verify_account(pk: &AccountPublicKey, ctx: &[u8], msg: &[u8], sig: &AccountSignature) -> Result<(), CryptoError>;
pub fn verify_session(pk: &SessionPublicKey, ctx: &[u8], msg: &[u8], sig: &SessionSignature) -> Result<(), CryptoError>;
pub fn verify_recovery(pk: &RecoveryPublicKey, msg: &[u8], sig: &RecoverySignature) -> Result<(), CryptoError>;
pub fn address_of(net: Network, pk: &AccountPublicKey, rec: &RecoveryPublicKey) -> Address;
pub fn seal(to: &KemPublicKey, plaintext: &[u8], aad: &[u8]) -> Vec<u8>;       // X-Wing + XChaCha20-Poly1305
pub mod keystore { pub fn encrypt(secret: &[u8], password: &str, params: Params) -> Vec<u8>; pub fn decrypt(file: &[u8], password: &str) -> Result<Zeroizing<Vec<u8>>, CryptoError>; }
```

Byte-array newtypes implement `AsRef<[u8]>`, `TryFrom<&[u8]>`, hex serde and `Canonical`. Secret types implement `ZeroizeOnDrop` and no `Debug` that prints secrets.
Required tests: RFC 10073 Appendix E vectors through the generic combiner; X-Wing draft vector; differential tests against `fips204`/`fips205` (dev-dependencies); tamper tests for every half, length, label and ctx; address and keystore round trips; derivation known-answer vectors pinned in the repo.

### 3.3 niscoa-wallet

```rust
pub enum LegacyChain { Bitcoin, Ethereum, Solana }
pub struct LegacyAccount { pub chain: LegacyChain, pub caip10: String, pub address: String, pub path: String }
pub fn derive_legacy(seed: &Seed, chain: LegacyChain, index: u32) -> LegacyKey;   // BTC BIP-84 m/84'/0'/0'/0/i, ETH m/44'/60'/0'/0/i, SOL m/44'/501'/i'/0'
impl LegacyKey { pub fn account(&self) -> LegacyAccount; pub fn sign_message(&self, msg: &[u8]) -> LegacySignature; }   // EIP-191, BIP-322 simple, raw Ed25519
pub enum LegacyScheme { Eip191 = 1, Bip322Simple = 2, Bip137 = 3, SolanaRaw = 4, SolanaOffchain = 5 }
pub fn verify_legacy(caip10: &str, msg: &[u8], scheme: LegacyScheme, sig: &[u8]) -> Result<(), WalletError>;
pub struct LinkStatement { /* fields of PROTOCOL.md section 9 */ }   // render() -> String (exact text), parse(&str)
pub struct LinkAttestation { pub statement: String, pub scheme: LegacyScheme, pub legacy_sig: Vec<u8>, pub niscoa_sig: AccountSignature }   // Canonical
pub fn verify_link(att: &LinkAttestation, account_pk: &AccountPublicKey, expect: &LinkExpectation) -> Result<VerifiedLink, WalletError>;
```

Required tests: published vectors for BIP-39, BIP-32, BIP-84, SLIP-0010, EIP-55, EIP-191 and BIP-322 (the BIP's P2WPKH vectors); round trips; rejection of high-s, wrong address, expired or wrong-network statements.

### 3.4 niscoa-ledger

```rust
pub struct ChainParams { pub name: String, pub network: Network, pub rotation_delay_blocks: u64, pub block_interval_ms: u64, pub faucet: Vec<(AssetId, Amount)>, pub markets: Vec<MarketSpec> }
pub struct TxBody; pub enum Payload; pub enum TxAuth; pub struct SignedTx;     // PROTOCOL.md section 8; serde (JSON, hex bytes) + Canonical
impl SignedTx { pub fn txid(&self) -> TxId; }
pub fn sign_tx(body: TxBody, keys: &AccountKeys) -> SignedTx;  pub fn sign_tx_recovery(body: TxBody, keys: &AccountKeys) -> SignedTx;
pub struct Account { pub address: Address, pub account_pk: Option<AccountPublicKey>, pub recovery_pk: Option<RecoveryPublicKey>, pub kem_pk: Option<KemPublicKey>, pub nonce: u64, pub balances: BTreeMap<AssetId, Balance>, pub pending_rotation: Option<PendingRotation>, pub links: Vec<LinkRecord> }
pub struct Balance { pub available: Amount, pub reserved: Amount }
pub struct Ledger;   // genesis(params, sequencer_keys) ; head() ; account(&Address) ; validate(&SignedTx) -> Result<(), TxError> ; submit(tx) -> Result<TxId, TxError> (mempool) ;
                     // produce_block(now_ms, sequencer_keys) -> Block ; apply_block(&Block) -> Result<(), BlockError> ; block(height) ; tx(&TxId) ; reserve/release/settle helpers used by the node
pub struct SessionGrant; pub struct SignedGrant; pub struct OrderIntent; pub struct RequestEnvelope;   // PROTOCOL.md section 10; serde + Canonical
pub fn evaluate_grant(grant: &SessionGrant, op: &Operation, now_ms: u64, spent: u128) -> Decision;      // Decision { action, reason, matched_rule, unmet }
```

State root = Merkle root over accounts in address order. Storage: in-memory state plus an append-only block log (postcard-framed) replayed at start.
Required tests: every payload's accept and reject paths, nonce and replay rules, rotation timelock and cancel, recovery rotation, grant evaluation table, block replay determinism (same blocks give the same state root).

### 3.5 niscoa-book

API as proposed in the engine research brief: `L3Book` (slab + intrusive FIFO per price level, `BTreeMap<Price, Level>`), `L3Order`, `L3Delta`, `BookChange`, `LevelView`, `MatchingEngine` (`submit`, `cancel`, `amend`, events `Accepted | Rejected | Trade | Rested | Canceled`), `Stp`. Semantics: maker price, FIFO within a level, GTC / IOC / FOK, post-only, self-trade prevention default `CancelTaker`.
Required: property tests against a naive reference model, determinism test (same tape twice gives identical events and `state_hash`), criterion benches.

### 3.6 niscoa-paper

```rust
pub struct PaperConfig { pub maker_fee_bps: u32, pub taker_fee_bps: u32, pub order_latency_ms: u32, pub cancel_latency_ms: u32, pub trade_through: TradeThrough /* FullLeaves | CappedByTradeQty */ }
pub struct PaperAccount;   // new(base: AssetId, starting: Amount, cfg) ; reset(now) (increments epoch, keeps archive)
impl PaperAccount {
    pub fn place(&mut self, o: PaperOrderRequest, book: &L3Book, now: TsNanos, out: &mut Vec<PaperEvent>);
    pub fn cancel(&mut self, id: OrderId, now: TsNanos, out: &mut Vec<PaperEvent>);
    pub fn on_book_changes(&mut self, market: &MarketId, changes: &[BookChange], book: &L3Book, now: TsNanos, out: &mut Vec<PaperEvent>);
    pub fn on_trade(&mut self, market: &MarketId, price: Price, qty: Qty, taker: Side, now: TsNanos, out: &mut Vec<PaperEvent>);
    pub fn on_snapshot(&mut self, market: &MarketId, book: &L3Book);
    pub fn mark(&mut self, market: &MarketId, mid: Price, now: TsNanos);          // updates unrealised P&L and the equity curve
    pub fn summary(&self) -> AccountSummary;  pub fn positions(&self) -> Vec<Position>;  pub fn orders(&self) -> Vec<PaperOrder>;
    pub fn fills(&self) -> &[PaperFill];  pub fn journal(&self) -> Vec<JournalTrade>;  pub fn equity_curve(&self) -> &[EquityPoint];  pub fn stats(&self) -> Stats;
    pub fn export(&self) -> Vec<u8>;  pub fn import(bytes: &[u8]) -> Result<Self, PaperError>;   // event-sourced journal, postcard
}
```

Fill rules: join the queue behind visible size at the price; trades at the price consume the queue ahead first; a trade strictly through the limit fills at the limit; removals of tracked orders ahead advance the queue; outside the visible window the queue is marked estimated and only trade-through fills. Market orders walk real L3 depth and pay the taker fee. Data model fields follow the paper-trading research brief (`PaperOrder`, `PaperFill` with `trigger` and `liquidity`, `Position` with average entry, realised and unrealised P&L, `EquityPoint`, `JournalTrade`, `Stats`).
Required: the invariants listed in the engine brief (no fill without a trade or removal, cumulative fill never exceeds quantity, fills at a price never exceed trade volume outside trade-through, determinism).

### 3.7 niscoa-feed

```rust
pub enum MarketEvent { BookSnapshot{..}, BookBatch{..}, Trade{..}, Ticker{..}, Candle{..}, Status{..} }   // serde tag "type"; shape from the Bitfinex research brief
pub struct BitfinexSession;      // sans-I/O
impl BitfinexSession {
    pub fn new(now: TsNanos) -> Self;
    pub fn subscribe_book(&mut self, market: &MarketId, len: u16);  pub fn subscribe_trades(..);  pub fn subscribe_ticker(..);  pub fn subscribe_candles(.., tf: Timeframe);  pub fn unsubscribe(..);
    pub fn on_open(&mut self, now: TsNanos);  pub fn on_text(&mut self, frame: &str, now: TsNanos);  pub fn on_close(&mut self, now: TsNanos);  pub fn tick(&mut self, now: TsNanos);
    pub fn poll_outbound(&mut self) -> Option<String>;   // frames to send
    pub fn poll_event(&mut self) -> Option<MarketEvent>;
    pub fn wants_reconnect(&self) -> Option<Backoff>;
}
pub fn venue_symbol(market: &MarketId) -> String;        // "BTC-USD" -> "tBTCUSD", "DOGE-USD" -> "tDOGE:USD"
```

Handles: info/conf handshake (flags 537100288), chanId routing, snapshot and bulk frames applied atomically, checksum verification using raw JSON tokens, sequence gaps, heartbeats, info codes 20051/20060/20061, exact number parsing with `parse_fixed`. Feature `native` adds a tokio-tungstenite runner with reconnect and backoff for the CLI and the optional node proxy.
Required: replay tests from recorded real frames (the research experiment folder has a capture), checksum tests, gap and resubscribe tests.

### 3.8 niscoa-wasm

One wasm-bindgen crate, two concerns, both thin wrappers over the crates above. Values cross the boundary as plain JS objects via `serde-wasm-bindgen`; bytes as hex strings; secrets never leave WebAssembly memory except the mnemonic when the user asks to see it.

```ts
// wallet
class Wallet {
  static create(): Wallet;  static fromMnemonic(phrase: string, passphrase?: string): Wallet;
  static unlock(keystoreHex: string, password: string): Wallet;
  lock(password: string): string;               // keystore file as hex
  mnemonic(): string;  address(): string;  publicKeys(): { accountPk: string; recoveryPk: string; kemPk: string };
  signTx(bodyJson: TxBody): SignedTx;  signTxRecovery(bodyJson: TxBody): SignedTx;
  newSession(grant: GrantRequest): { session: Session; signedGrant: SignedGrant };
  legacyAccounts(): LegacyAccount[];            // BTC, ETH, SOL derived from the same phrase
  linkStatement(caip10: string, network: NetworkInfo): string;
  linkWithDerivedKey(chain: 'bitcoin' | 'ethereum' | 'solana', network: NetworkInfo): LinkAttestation;
  completeLink(statement: string, scheme: number, legacySigHex: string): LinkAttestation;   // for signatures made by MetaMask, Phantom, etc.
}
class Session { signOrder(intent: OrderIntent): SignedOrder;  signRequest(env: RequestEnvelope): string;  export(): string;  static import(s: string): Session; }
function verifyAccountSignature(...): boolean;  function txid(tx: SignedTx): string;

// terminal engine
class Terminal {
  constructor(config: PaperConfig);
  subscribe(market: string, bookLen: number, timeframe: string): void;  unsubscribe(market: string): void;
  onOpen(nowMs: number): void;  onFrame(text: string, nowMs: number): void;  onClose(nowMs: number): void;  tick(nowMs: number): void;
  takeOutbound(): string[];                     // frames the page must send to Bitfinex
  ingest(event: MarketEvent): void;             // devnet venue: normalized events from the node
  view(market: string, opts: ViewOptions): TerminalView;   // book levels / orders, own-order queue positions, trades, ticker, candles, feed status; called once per animation frame
  placePaper(req: PaperOrderRequest): PaperEvent[];  cancelPaper(orderId: string): PaperEvent[];
  paper(): PaperSnapshot;                       // summary, positions, orders, fills, journal, equity curve, stats
  exportPaper(): Uint8Array;  importPaper(bytes: Uint8Array): void;  resetPaper(): void;
}
```

Build: `wasm-pack build --release --target bundler` into `web/src/wasm/pkg` (git-ignored). SLH-DSA signing must be callable from a Web Worker.

### 3.9 niscoa-node

Binary `niscoa-node` with flags `--listen 127.0.0.1:8787`, `--data-dir ./data`, `--web-dir web/dist`, `--market-proxy`, `--bot/--no-bot`.
Owns: the devnet `Ledger` (block every `block_interval_ms`), account registry, session store with revocation, one `MatchingEngine` per devnet market, balance reservation and `Settle` transactions, the faucet, a clearly labelled devnet liquidity bot (seeded random walk; its orders are ordinary signed orders from a bot account), and static file serving with SPA fallback for `/app/*`.

### 3.10 niscoa-cli

Binary `niscoa`. Groups: `wallet new|show|address|sign|verify`, `link statement|sign|verify`, `chain status|block|tx|account`, `tx transfer|register|rotate`, `faucet`, `market symbols|book-l3|trades` (direct to Bitfinex), `stream l3|trades`, `order place|cancel|list`, `schema`, `version`.
Conventions: one JSON document on stdout (JSON Lines for streams), logs on stderr, `-o json|table`, stable exit codes, error envelope `{ "error", "message", "retryable" }`, secrets only via `--secret-stdin`, `--secret-file` or environment, never argv.

## 4. Node API (v1)

Conventions: base path `/v1`; JSON; amounts, prices and quantities are decimal strings; byte strings are lowercase hex; ids are prefixed strings where they are not hashes; pagination `pageSize` / `pageToken` / `nextPageToken`; optional `X-Idempotency-Key` on every mutating call; errors are

```json
{ "errorType": "invalid_signature", "errorMessage": "account signature did not verify", "correlationId": "req_…" }
```

with HTTP 400 (malformed), 401 (missing or bad session), 403 (grant refuses), 404, 409 (nonce, duplicate), 422 (idempotency mismatch), 429 (with `Retry-After`), 5xx.

| Method and path | Auth | Body → result |
|---|---|---|
| `GET /v1/health` | none | `{ status, version, network, chainId, height, features: { marketProxy, bot } }` |
| `GET /v1/chain/head` | none | `{ height, hash, timeMs, stateRoot }` |
| `GET /v1/chain/blocks?pageSize&pageToken` | none | `{ blocks: BlockSummary[], nextPageToken }` newest first |
| `GET /v1/chain/blocks/{height}` | none | `Block` with transactions |
| `GET /v1/chain/txs/{txid}` | none | `{ tx: SignedTx, height, index, status }` |
| `GET /v1/accounts/{address}` | none | `{ address, registered, nonce, accountPk?, recoveryPk?, kemPk?, balances[], links[], pendingRotation? }` |
| `POST /v1/txs` | signature inside | `{ tx: SignedTx }` → `{ txid, status: "accepted" }` |
| `POST /v1/faucet` | none (rate-limited) | `{ address }` → `{ txids[] }` |
| `POST /v1/sessions` | signature inside | `{ grant: SignedGrant }` → `{ sessionId, grantId, token, expiresAtMs }` |
| `DELETE /v1/sessions/{sessionId}` | session request signature | → `{ revoked: true }` |
| `POST /v1/session-grants/simulate` | none | `{ grant, operation }` → `Decision` |
| `GET /v1/markets` | none | `MarketInfo[]` (devnet markets) |
| `GET /v1/markets/{id}/book?depth` | none | `BookSnapshot` (L3) |
| `GET /v1/markets/{id}/trades?pageSize` | none | `Trade[]` |
| `GET /v1/markets/{id}/candles?tf&limit` | none | `Candle[]` |
| `POST /v1/orders` | session signature inside | `{ intent: OrderIntent, sig }` → `{ order: OrderState }` |
| `DELETE /v1/orders/{orderId}` | `X-Niscoa-Session`, `X-Niscoa-Signature` over `RequestEnvelope` | → `{ order }` |
| `GET /v1/orders?status`, `GET /v1/fills` | `Authorization: Bearer <token>` | lists for the session's account |
| `GET /v1/links/{caip10}` | none | `LinkRecord?` |
| `GET /v1/proxy/bitfinex/{pairs,tickers,candles}` | none | only with `--market-proxy` |

WebSocket `GET /v1/ws`. Client frames: `{ "op": "subscribe", "channel": "book" | "trades" | "ticker" | "candles" | "blocks", "market"?, "tf"? }`, `{ "op": "unsubscribe", … }`, `{ "op": "auth", "token" }`, `{ "op": "ping" }`.
Server frames: `MarketEvent` objects exactly as `niscoa-feed` serializes them (so the terminal treats both venues alike), `{ "type": "block", … }`, and after auth `{ "type": "order" | "fill" | "balance", … }`. Book updates are batched per 50 ms.

`docs/API.md` holds the full field-level reference and is generated from these types' serde shapes by the node agent.

## 5. Web

```
web/
  index.html                 landing page: static HTML, links ./src/landing/landing.css, loads ./src/landing/main.ts
  app/index.html             React app shell (routes under /app/)
  public/                    favicon set from the logo kit, fonts are bundled by Vite
  src/styles/tokens.css      brand tokens (the only place colours and type are defined)
  src/landing/               landing.css, main.ts, lattice.ts (hero field), diagrams.ts (packet scenes)
  src/app/                   main.tsx, routes.tsx, shell/ (nav, status bar), theme/ (Astryx theme)
  src/app/terminal/          Terminal page: chart, book, tape, ticket, bottom tabs, market selector, appearance
  src/app/wallet/            create, unlock, backup, balances, send, keys
  src/app/port/              link an existing wallet
  src/app/explorer/          devnet blocks and transactions
  src/lib/                   api.ts (node client), venues/ (paper, devnet), engine.ts (wasm loader), format.ts, store.ts
  src/wasm/pkg/              wasm-pack output (git-ignored)
  site.config.ts             REPO_URL, NODE_URL, network name
```

- Landing: no React, no framework. Built with the Hallmark skill on the custom route. One typeface.
- App: React 19 + react-router 8 + zustand. Astryx for shell, forms, dialogs, menus and toasts; hand-written components for the order book, trades tape and chart wrapper (lightweight-charts 5, with its attribution kept).
- Venues behind one interface: `MarketDataSource` (`BitfinexDirect` → WebSocket → `Terminal.onFrame`; `Devnet` → node WebSocket → `Terminal.ingest`) and `ExecutionVenue` (`Paper`, `Devnet`). UI reads `Terminal.view()` once per animation frame.
- Appearance: one fixed dark brand theme for the site, no light/dark switch. Inside the terminal the user can recolour their own workspace (presets and custom colours, saved in `localStorage`, applied as `--t-*` custom properties and chart options).
- Paper mode shows a permanent `PAPER` badge and a provenance caption on every simulated number.

Brand tokens

```
--c-ground:#050508; --c-surface:#14151b; --c-line:#2c3038; --c-line-strong:#4b4b4f;
--c-muted:#707684; --c-dim:#b9b9bb; --c-soft:#d0d0d2; --c-text:#f5f5f7;
--font-sans:"Albert Sans Variable", ui-sans-serif, system-ui, sans-serif;     (text, headings, numerals with tabular-nums)
--font-mono:"JetBrains Mono Variable", ui-monospace, Menlo, monospace;        (addresses, hashes, code only)
wordmark: Space Grotesk Medium, tracking -2%
```

`#707684` is 4.47:1 on the ground: use it for text of 24 px and larger or for non-text marks; body secondary text uses `#b9b9bb`.

## 6. Running it

```
cargo run -p niscoa-node -- --listen 127.0.0.1:8787 --data-dir ./data      # devnet node
pnpm --dir web build:wasm && pnpm --dir web dev                              # web on http://localhost:5173, proxying /v1 to the node
cargo test --workspace                                                       # all Rust tests
```

## 7. What is real and what is simulated

| Thing | Status |
|---|---|
| Signatures, key derivation, addresses, keystore | Real implementations of the standards; unaudited |
| Devnet ledger and matching | Real code, one sequencer, test assets with no value |
| Devnet market liquidity | A labelled bot |
| Bitfinex L3 book, trades, candles | Live public data, read by the user's own client |
| Paper fills, positions, P&L | Simulated locally against the live book |
| Wallet links | Real signatures and verification; they bind accounts and move nothing |

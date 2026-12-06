# Niscoa live trading (design)

Status: design for review. Nothing in this document is built. Nothing in it has been independently audited.

This document defines how a person trades with their own money from the Niscoa web app. It covers two real venues, the connection to outside wallets, and the waitlist for the real Niscoa network.

How it relates to the other documents

- `docs/PROTOCOL.md` is authoritative for cryptography and for every signed or hashed byte of the Niscoa protocol.
- `docs/ARCHITECTURE.md` is authoritative for crate interfaces and for behaviour.
- `docs/API.md` is authoritative for JSON: routes, frames, error types and TypeScript types.
- This document changes none of them. Section 16 lists the exact additions each of them needs once this design is accepted.
- "PROTOCOL 6.4" means section 6.4 of `docs/PROTOCOL.md`. The same form is used for ARCHITECTURE and API.
- MUST, MUST NOT and MAY are normative. Tables and numbered rules are normative as written.
- "The page" is the main thread of the web app. "The worker" is the wallet's dedicated Web Worker (ARCHITECTURE 5.5).
- "Open" marks a fact that is not confirmed. Each open item is listed in section 14 with the step that settles it. Code MUST NOT rely on an open item before that step is done.
- "Proposal" marks a default value this design suggests. The owner decides it (section 15).
- Text in a "Words" table is user-facing copy. It follows the copy rules: no dash used as punctuation, no semicolon, simple words, nothing that can be left out.

## 1. Scope and fixed rules

### 1.1 What this adds

| Part | Real money | Summary | Section |
|---|---|---|---|
| Venue `Bitfinex` | yes | Spot orders on the person's own Bitfinex account, sent from their browser with an API key that stays in their browser. | 4 |
| Venue `Wallet` | yes | Swaps from the person's own Ethereum or Solana wallet. The wallet signs. Niscoa checks what the wallet is about to sign. | 5, 6, 7 |
| Wallet connection | no | Detection of and connection to outside wallets through open standards. Also used by the link page (PROTOCOL 9). | 5 |
| Waitlist | no | An email list for the opening of the real Niscoa network, kept by the node. | 8 |

Out of this document: the Safe (custody of existing crypto under a post-quantum signature). It has its own design. Nothing here promises it, and no user-facing text of this design mentions it.

### 1.2 Fixed rules

| # | Rule |
|---|---|
| R1 | Niscoa never holds anyone's money and never holds anyone's keys. No custody. No server of Niscoa's sees a secret, an order or a balance. The website only delivers the application. |
| R2 | Nothing requires the owner to run paid infrastructure or hold a server-side API key if a way without one exists. Section 1.3 lists every third-party account or key this design touches. |
| R3 | Signing, encoding, validation and the checking of simulation results are written in Rust and compiled to WebAssembly. TypeScript does input, output and display. |
| R4 | The software is unaudited. Every real venue has safety rails that limit the damage of a bug (section 9.3). What remains at risk is stated in plain words (sections 9.5 and 10). |
| R5 | Everything is testable end to end without real funds. The team's agents never use real funds, real API keys or real seed phrases. |
| R6 | Every screen, order, fill, balance and exported record names its venue and says whether it is real money (section 2). |
| R7 | Real funds on other chains are moved by outside wallets only. The Niscoa phrase is never used to derive a key that holds real funds on another chain (PROTOCOL 3.5). The web app never asks for the phrase or private key of an outside wallet (PROTOCOL 9.6). |
| R8 | A real-money code path is absent from a production build until its gate has passed (section 13). |

### 1.3 Third-party accounts and keys

| Need | Who holds the account or key | Cost to the owner | Notes |
|---|---|---|---|
| Bitfinex account and API key | each user | none | The key is created by the user at bitfinex.com and typed into their own browser. |
| Outside wallet | each user | none | Any wallet that follows the standards of section 5. |
| CoW Protocol API, Raydium Trade API | nobody | none | Keyless. Each user's browser calls them. Both state their limits per IP address (sections 6.2 and 7.2). Whether their API terms allow keyless use by a public site is open (open items 38 and 39). |
| Jupiter `/build` | nobody | none | Keyless. Each user's browser calls it. How Jupiter counts keyless callers is open (open item 20). Jupiter's plans page (https://developers.jup.ag/docs/portal/plans.md) calls keyless access "great for AI agent or test use cases" and says production apps that serve users should use a key. A key cannot be used here: it would sit in every visitor's browser, and Jupiter's licence forbids disclosing keys. Owner decision 7. |
| Ethereum and Base chain reads | nobody | none | The wallet's own provider and public endpoints. No endpoint promises uptime (section 6.3). |
| Solana mainnet chain reads | each user | none | The public Solana mainnet endpoint refuses browser requests. Full checks need an RPC address that the user supplies. Without one the app runs in basic mode (section 7.1). The alternative, one browser key registered by the owner and locked to the site's domain, is owner decision 8 (section 15). |
| Waitlist | the owner | the node that already serves the devnet | The waitlist needs a node that the public can reach. Without one the page shows the GitHub link of section 8.7 and collects nothing. |
| Launch email | the owner | own mailbox: none. A sending service is owner decision 16. | Own mailbox: sent from the mailbox's normal web or mail program, with no script and no extra credential. A sending service needs an owner account. Section 8.6. |
| Bitfinex account with a Paper sub-account, for the owner's check (section 11.4) | the owner, or a trusted tester who is eligible under Bitfinex Terms of Service 1.48 | none | The paper sub-account needs its own email address and user name. Owner decision 23 covers the case where the owner is not eligible. |
| WalletConnect or Reown | not used | | Needs an owner account, a project id and a licence that is not open source (section 5.8). |

## 2. Venues and labels

### 2.1 Venue registry

The terminal has four venues. Two are simulated or test venues, defined in ARCHITECTURE 1 and 5.4. Two are new.

```ts
type Venue = "paper" | "devnet" | "bitfinex" | "wallet";
type MoneyClass = "simulated" | "test" | "real";
type BitfinexMode = "live" | "paper_account" | "simulator";
type WalletFamily = "evm" | "solana";
type NetworkClass = "mainnet" | "testnet" | "local";

interface VenueLabel {
  venue: Venue;
  money: MoneyClass;
  badge: string;
  detail: string | null;
}
```

| Venue | Mode | Money class | Badge | Detail beside the badge | Where an order goes |
|---|---|---|---|---|---|
| `paper` | | `simulated` | `PAPER` | Simulated | nowhere: filled in the browser against the public Bitfinex book |
| `devnet` | | `test` | `DEVNET` | Test assets | the devnet node |
| `bitfinex` | `live` | `real` | `BITFINEX REAL MONEY` | Account, then the Bitfinex user id | the user's Bitfinex account |
| `bitfinex` | `paper_account` | `test` | `BITFINEX TEST` | Paper account, then the user id | the user's Bitfinex paper sub-account |
| `bitfinex` | `simulator` | `test` | `SIMULATOR` | Test build | the local simulator. Test builds only. |
| `wallet` | `mainnet` | `real` | `WALLET REAL MONEY` | Chain name, then the short address | the chain, through the user's wallet |
| `wallet` | `testnet` | `test` | `WALLET TEST` | Network name, then the short address | a public test network |
| `wallet` | `local` | `test` | `LOCAL CHAIN` | Test build | a local chain. Test builds only. |

How the money class is decided. Every decision fails toward `real`.

| Venue | Rule |
|---|---|
| `bitfinex` | `real` unless the session infers a paper account by rule 1 of section 4.12, or a test build is connected to the simulator. An empty or unreadable wallet snapshot is `real`. |
| `wallet` | The class of the connected chain in the chain registry (sections 6.1 and 7.1). A chain that is not in the registry cannot trade and shows no ticket. |

`web/src/lib/venue/registry.ts` is the only source of badge text and money class. No component writes a badge string of its own.

### 2.2 Label rules

1. The badge is permanent. It sits beside the market name and on the ticket (ARCHITECTURE 5.4). It is text. It is never an icon alone.
2. When the money class is `real`, a strip spans the full width under the top bar. It reads `REAL MONEY`, then the venue name and the detail of section 2.1. The ticket has a frame in the colour token `--c-real`. `--c-real` is a brand token in `src/styles/tokens.css` with the value `#ff6a00` (proposal). `applyAppearance` MUST NOT set it. The words are the cue. The colour supports them (ARCHITECTURE 5.8).
3. The submit button names the venue (section 2.3). On a real venue the button opens a review step. No single action sends a real order or opens a wallet prompt for a real swap.
4. Every row of every orders, fills, balances and activity table shows the venue badge. A table never mixes venues.
5. Paper keeps its wording: every paper order, fill, position and figure carries the word "simulated".
6. When a real venue is shown, `document.title` starts with `REAL MONEY`.
7. A page load never ends on a real venue that is ready to trade. After a load the Bitfinex venue is disconnected and the Wallet venue has no wallet connected. The ticket is disabled until the user connects.
8. The venue switch lists the venues in two groups. The first group has no heading and holds Paper and Devnet. The second has the heading `Real money` and holds Bitfinex and Wallet. Choosing a real venue for the first time opens the notice of section 10.
9. A notification about a real order, fill or swap always starts with the badge.
10. Paper and Bitfinex read the same public Bitfinex book. They never share an order, a fill, a balance or a position. The paper pane is not rendered on the Bitfinex venue. Bitfinex orders are not rendered on Paper.
11. The review step of a real Bitfinex order is drawn from the `OrderPreview` that the worker returns (section 4.15). The mode and the user id in it come from the session, not from the page's own state.

### 2.3 Exact label text

Words

| Element | Paper | Devnet | Bitfinex, real | Bitfinex, test | Wallet, real | Wallet, test |
|---|---|---|---|---|---|---|
| Badge | PAPER | DEVNET | BITFINEX REAL MONEY | BITFINEX TEST | WALLET REAL MONEY | WALLET TEST |
| Ticket button, buy | Buy on paper | Buy on devnet | Buy on Bitfinex | Buy on Bitfinex test | Review swap | Review swap |
| Ticket button, sell | Sell on paper | Sell on devnet | Sell on Bitfinex | Sell on Bitfinex test | Review swap | Review swap |
| Review title | none | none | Real order | Test order | Real swap | Test swap |
| Review confirm button | none | none | Send real order | Send test order | Open wallet | Open wallet |
| Review back button | none | none | Back | Back | Back | Back |
| Strip | none | none | REAL MONEY | none | REAL MONEY | none |

The terminal is not built yet. ARCHITECTURE 5.4 requires only that the submit button names the venue. The Paper and Devnet texts of this table are a proposal that keeps one pattern for every venue.

### 2.4 Records and exports

- Every stored or exported record of an order, fill or swap has the fields `venue`, `mode` and `money` with the values of section 2.1.
- An export file name starts with the venue and the money class, for example `bitfinex-real-fills-2026-12-05.json`.
- Paper export (ARCHITECTURE 5.9) is unchanged. A paper file cannot be imported into a real venue. Real venues have no import.

## 3. Components

### 3.1 Crates

New crates

| Crate | Kind | Depends on (workspace) | Purpose |
|---|---|---|---|
| `niscoa-venue-bitfinex` | library, sans-I/O, builds for wasm | `niscoa-types`. Dev-dependency: `niscoa-bfx-sim`, for the tests of sections 11.2 and 11.4. | The authenticated Bitfinex session: auth frame, permission gate, order encoders, channel 0 decoder, order and balance state, reconciliation, limits. Section 4. |
| `niscoa-bfx-sim` | library and binary, native only | `niscoa-types`, `niscoa-book` | A local simulator of the authenticated Bitfinex socket with fault injection. Section 4.19. It MUST NOT depend on `niscoa-venue-bitfinex`: client and simulator are written from the documents separately, so that one misreading does not pass its own test. |
| `niscoa-evm-guard` | library, sans-I/O, builds for wasm | none | Builds and checks everything an Ethereum wallet is asked to sign. Section 6. |
| `niscoa-solana` | library, sans-I/O, builds for wasm | none | Solana message decoder and compiler, token rules, and the checks before a Solana wallet signs. Section 7. |
| `niscoa-guard-wasm` | `cdylib` and `rlib` | `niscoa-evm-guard`, `niscoa-solana` | The WebAssembly package of the two guards. It is a package of its own, so that `niscoa-wasm` keeps its size budget (ARCHITECTURE 3.9). |

Changed crates

| Crate | Change |
|---|---|
| `niscoa-crypto` | A `vault` module that seals and opens the venue vault record (section 4.2). One new derivation label. |
| `niscoa-wasm` | A third export group, the venue group, that runs in the worker (section 4.16). It and the dependency on `niscoa-venue-bitfinex` exist only with the cargo feature `bitfinex` (section 3.4). |
| `niscoa-node` | The waitlist routes, the waitlist store and the `waitlist` subcommands (section 8). Four new flags. |

Rules for all new crates: the workspace rules of ARCHITECTURE 2 apply. `unsafe_code = "forbid"`. No floats. Time enters as `now_ms: u64` or `now_s: u64`. Randomness enters as `&mut dyn Entropy`. No crate except `niscoa-bfx-sim` and `niscoa-node` opens a socket or a file.

### 3.2 Web modules

These paths are part of the contract. All are under `web/`.

| Path | Content |
|---|---|
| `src/lib/venue/registry.ts` | `Venue`, `MoneyClass`, badge text and the label rules of section 2 |
| `src/lib/venue/bitfinex.ts` | `BitfinexClient`: the page-side interface to the Bitfinex session in the worker, leader election and the mirror channel (section 4.17) |
| `src/lib/venue/live.ts` | reads `/live.json` and the build flags (section 3.4) |
| `src/lib/wallet/wallet.worker.ts` | extended: owns the authenticated Bitfinex socket and calls the venue group |
| `src/lib/connect/evm.ts` | EIP-6963 discovery, `window.ethereum` fallback, EIP-1193 calls |
| `src/lib/connect/solana.ts` | Wallet Standard discovery and calls |
| `src/lib/connect/bitcoin.ts` | Bitcoin provider lookup, for links only |
| `src/lib/connect/hub.ts` | `WalletHub`: one list of detected wallets, one connected account (section 5.4) |
| `src/lib/connect/mobile.ts` | in-app browser links (section 5.6) |
| `src/lib/swap/guard.ts` | loads the `niscoa-guard-wasm` package on demand |
| `src/lib/swap/gate.ts` | the only module that calls a signing or sending method of an outside wallet, link signatures included (section 6.8) |
| `src/lib/swap/evm/` | `cow.ts`, `uniswap.ts`, `rpc.ts`, `flow.ts`: thin clients and the swap flow for Ethereum wallets |
| `src/lib/swap/solana/` | `jupiter.ts`, `raydium.ts`, `rpc.ts`, `flow.ts`: thin clients and the swap flow for Solana wallets |
| `src/lib/registry/chains.evm.json` | chains, pinned contracts, endpoints and pinned tokens for Ethereum wallets (section 6.1) |
| `src/lib/registry/solana.json` | networks, pinned programs, endpoints and pinned tokens for Solana wallets (section 7.1) |
| `src/lib/markets.bitfinex.json` | extended with `maxQty` (section 4.8) |
| `src/lib/markets.bitfinex-test.json` | the Bitfinex paper pairs, same shape |
| `src/app/venues/` | the setup pages `/app/venues/bitfinex` and `/app/venues/wallet` |
| `src/landing/waitlist.ts` | the waitlist form script |
| `privacy/index.html` | the privacy page, a third HTML entry of the Vite project |
| `public/live.json` | the pause file (section 3.4) |
| `scripts/update-markets.mjs` | extended: writes `maxQty` and the test pair file |
| `scripts/build-csp.mjs` | writes `dist/csp.json` from the build flags and the registries (section 9.2) |
| `test/mocks/` | mock wallets and the frame recorder. Test and development only. |

### 3.3 Where code runs

| Place | WebAssembly instance | Holds | Network connections |
|---|---|---|---|
| the page | terminal group of `niscoa-wasm` | books, paper account, view model. Never a key. | Bitfinex public socket, the node, router and RPC hosts of sections 6 and 7 |
| the page, on demand | `niscoa-guard-wasm` | nothing secret: intents, quotes, candidate requests | none. The page fetches and hands bytes in. |
| the worker | wallet group and venue group of `niscoa-wasm` | phrase entropy, Niscoa keys, the Bitfinex API key and secret | exactly one: the authenticated Bitfinex socket, to a URL compiled into the package |
| the outside wallet | not Niscoa code | the user's chain keys | its own |

- The page MUST NOT call a venue group export. The page reaches the Bitfinex session only through worker messages.
- The worker MUST NOT open any connection other than the authenticated Bitfinex socket. It MUST take the URL from the wasm package and MUST NOT accept a URL in a message.
- The worker imports `markets.bitfinex.json` and `markets.bitfinex-test.json` into its own bundle at build time. It MUST NOT accept a market list in a message, so that a page script cannot add a live symbol to the list of a paper account.
- The guard holds no secret, so it runs on the page. The landing page and the paper terminal MUST NOT load `niscoa-guard-wasm`. It is fetched when the Wallet venue is first opened.
- An outside wallet is called from the page, because wallets inject their providers into the page. No Niscoa key is involved in a swap.

### 3.4 Build flags and the pause file

| Setting | Values | Effect |
|---|---|---|
| `VITE_NISCOA_REAL_VENUES` | a comma list of `bitfinex`, `evm`, `solana`. Default: empty. | Which real venues the build contains: live Bitfinex accounts, mainnet chains. With the default the build has no real venue, no mainnet chain and no code path that trades on a live Bitfinex account. |
| `VITE_NISCOA_PUBLIC_TEST` | a comma list of `bitfinex`, `evm`, `solana`. Default: empty. | Which venues the build contains in their public test form: Bitfinex paper accounts, Sepolia, Solana devnet. Their money class is `test`. |
| `VITE_NISCOA_TEST_VENUES` | `1` or unset | Adds the simulator mode, the local chain mode and the mock wallets. |
| `VITE_NISCOA_RECORD` | `1` or unset | Adds the frame recorder of section 11.4. Development server only. |
| cargo feature `bitfinex` of `niscoa-wasm` | on or off. Default: off. | Compiles the venue group and the authenticated socket URL into the package. On only when `bitfinex` is in either list, or `VITE_NISCOA_TEST_VENUES` is set. |
| cargo feature `bitfinex-live` of `niscoa-wasm` | on or off. Default: off. Implies `bitfinex`. | Off: a session on a live account is closed (section 4.12). On only when `bitfinex` is in `VITE_NISCOA_REAL_VENUES`. |
| cargo feature `test-venues` of `niscoa-wasm` | on or off. Default: off. Implies `bitfinex`. | Replaces the socket URL by the simulator's, `ws://127.0.0.1:8790/ws/2`. Such a package cannot reach Bitfinex. It cannot be combined with `bitfinex-live`. |

- A venue named in neither list is absent from the build. It has no setup page, no entry in the venue switch and no host in the Content-Security-Policy (section 9.2).
- The build writes the registries of sections 6.1 and 7.1 into the bundle with only the chains whose class is enabled. A build without `evm` or `solana` in `VITE_NISCOA_REAL_VENUES` holds no mainnet contract address, no mainnet program id and no mainnet endpoint for that family.
- The wasm package exports `venueBuild()`, which returns `{ bitfinex: boolean, live: boolean, simulator: boolean }` from its cargo features. `pnpm build` MUST fail when a value disagrees with the flags: `bitfinex` against the two lists and `VITE_NISCOA_TEST_VENUES`, `live` against `VITE_NISCOA_REAL_VENUES`, `simulator` against `VITE_NISCOA_TEST_VENUES`.
- `pnpm build:wasm` (ARCHITECTURE 6) reads the same variables and passes the matching cargo features to `wasm-pack`. A new script, `pnpm build:guard`, builds `niscoa-guard-wasm` into `web/src/wasm/guard`. It runs only when `evm` or `solana` is in either list or `VITE_NISCOA_TEST_VENUES` is set.
- A production build (`pnpm build`) MUST fail when `VITE_NISCOA_TEST_VENUES` or `VITE_NISCOA_RECORD` is set, or when `venueBuild().simulator` is true.
- `pnpm build:test` writes `web/dist-test`. It is the only build that accepts `VITE_NISCOA_TEST_VENUES`. Its output is for tests on the developer's machine and in CI and is never published (section 11.3).
- A check in CI reads the built files, the wasm files included, and fails when they contain the simulator URL, a mock wallet, or the recorder. With the default flags it also fails when they contain `api.bitfinex.com`, a mainnet contract address of section 6.1 or a mainnet router host. `api-pub.bitfinex.com` does not match this text and stays allowed.

The pause file

`/live.json` is a static file on the app's own origin, served with `Cache-Control: no-store`.

```json
{ "v": 1, "bitfinex": true, "walletEvm": true, "walletSolana": true }
```

- The app reads it when it starts and every 300 000 ms while a real venue is shown.
- A venue whose flag is `false` accepts no new order and no new swap. Reading balances and orders, and every cancel control, keep working.
- When the file is missing, cannot be parsed, or has another `v`, every real venue is paused.
- The file can only pause. It cannot add a venue that the build does not contain.
- The owner pauses a venue by publishing a new file. This is the stop switch for a fault found after release.

### 3.5 Dependencies

| Area | Dependencies | Notes |
|---|---|---|
| Bitfinex session | `hmac`, `sha2`, `serde_json`, `zeroize`, all already in the workspace | no new crate |
| Vault | `hkdf`, `chacha20poly1305`, already in the workspace | no new crate |
| EVM guard | `sha3` and `k256`, already in the workspace. `alloy-primitives` and `alloy-sol-types` for ABI and EIP-712. | Open: the two alloy crates are not yet built for `wasm32-unknown-unknown` in this workspace and their size is not measured. Fallback: a hand-written decoder for the fixed set of calls of section 6. |
| Solana | `sha2`, `curve25519-dalek`, `ed25519-dalek`, `bs58`, `base64`, already in the workspace | The message decoder is written by hand and is strict. `solana-message` 6.0.0 is a dev-dependency only, for differential tests. `litesvm` is a dev-dependency. |
| Wallet connection, npm | `@wallet-standard/app` 1.1.1, `@wallet-standard/base` 1.1.1, `@solana/wallet-standard-features` 1.5.0 | Apache-2.0, published with npm provenance. EIP-6963 needs no package. |
| Waitlist sealing (later) | `age` | Open: section 8.3. |

The web app MUST NOT depend on `viem`, `ethers`, `@solana/web3.js`, wagmi, a wallet vendor SDK, WalletConnect or Reown packages, or a router's widget or SDK. Supply-chain rules: section 9.4.

## 4. Bitfinex venue

### 4.1 Shape

- Spot only. Only Bitfinex `EXCHANGE` order types are ever sent. No margin, no derivatives, no funding.
- Orders are placed in markets quoted in `USD` on a live account and in `TESTUSD` on a paper account. Other pairs are view-only, as on Paper (ARCHITECTURE 5.7).
- Everything goes over the authenticated WebSocket from the worker to `wss://api.bitfinex.com/ws/2`, one connection at a time (section 4.4). Bitfinex accepts this socket from a browser page of any origin. Its authenticated REST interface sends no CORS headers and is not used.
- Market data is unchanged. The page reads it from `wss://api-pub.bitfinex.com/ws/2` through the feed `Terminal` that also serves Paper (ARCHITECTURE 5.6). The Bitfinex venue has no `Terminal` of its own.
- The socket gives no history from before the session. The venue shows what it sees while connected and keeps a local journal (section 4.11).

```
page                                worker: venue group of niscoa-wasm                 Bitfinex
 setup form --- key, secret ------> Credential (wasm memory)
 ticket ------- bfx.preview ------> limits, rounding -------> OrderPreview
 review step -- bfx.place --------> [0,"on",null,{...}] ---------------------------> wss://api.bitfinex.com/ws/2
 store <------- event "bfx" <------ decode channel 0: os on ou oc te tu ws wu n <---
 feed Terminal <------------------------------------------------------------------- wss://api-pub.bitfinex.com/ws/2
```

### 4.2 The credential and where it is kept

A credential is a Bitfinex API key and its secret. There are two ways to hold it.

| Mode | Where the secret lives | Needs an unlocked Niscoa wallet | Limits of section 4.15 |
|---|---|---|---|
| `session` | worker memory only. The user types key and secret after every page load. | no | the built-in defaults. They can be lowered for the session. They cannot be raised. |
| `vault` | a venue vault record in `localStorage`, encrypted under a key derived from the wallet phrase. Unlocking the wallet opens it. | yes | stored in the record. Raising a limit needs the wallet password. |

`session` is the default (proposal). The setup page offers `vault` as a choice with the words of section 10.3.

Entry form rules

- The secret field is a password field. Both fields have autocomplete and spell checking switched off.
- The page sends key and secret to the worker in one message and keeps no reference to them. They are JavaScript strings for that moment and cannot be erased from page memory (the same limit as the password, ARCHITECTURE 5.5).
- The app MUST NOT write the key or the secret to the clipboard, to a log, to a URL, or to any storage outside the vault record.
- The app MUST NOT show the secret again after entry. It shows the key hint: the first 8 characters of the key.

Vault file, as stored under the `localStorage` key `niscoa.venue.bitfinex.v1`

```ts
interface VenueVaultFile {
  v: 1;
  venue: "bitfinex";
  keyHint: string;
  createdAtMs: number;
  vaultHex: Hex;
}
```

Vault record: the bytes of `vaultHex`. This layout is a proposal to the protocol team (section 16.1). All integers are big-endian.

| Offset | Length | Field | Value |
|---|---|---|---|
| 0 | 9 | magic | ASCII `NISCOA-VV` |
| 9 | 1 | version | `0x01` |
| 10 | 1 | venue | `0x01` = Bitfinex |
| 11 | 1 | aead | `0x01` = XChaCha20-Poly1305 |
| 12 | 24 | nonce | random, fresh on every write |
| 36 | 4 | `ct_len` | `u32`, length of the ciphertext without the tag, 1 to 2048 |
| 40 | `ct_len` | ciphertext | encryption of `NCE(VenueVaultPayload)` |
| 40 + `ct_len` | 16 | tag | Poly1305 tag |

```
PRK  = as in PROTOCOL 6.1
key  = HKDF-Expand( PRK, "niscoa/v1/" || account_index_be32 || "/" || 00 00 00 00 || "/" || "venue-vault/key", 32 )
AAD  = record bytes 0 to 39
ciphertext || tag = XChaCha20-Poly1305-Encrypt( key, nonce, AAD, NCE(VenueVaultPayload) )
```

`VenueVaultPayload` (NCE, PROTOCOL 7)

| # | Field | Type | Rule |
|---|---|---|---|
| 1 | `version` | `u8` | 1 |
| 2 | `api_key` | `string(128)` | at least 1 byte, printable ASCII |
| 3 | `api_secret` | `string(128)` | at least 1 byte, printable ASCII |
| 4 | `last_nonce` | `u64` | at most 2^53 - 1 |
| 5 | `user_id` | `u64` | the Bitfinex user id of the last accepted session |
| 6 | `dms` | `bool` | section 4.14 |
| 7 | `policy` | `RiskPolicy` | a struct with the fields of section 4.15 in table order. Amounts are `u64` raw values in units of 10^-8. Counts, basis points and milliseconds are `u64`. `market_orders` is `bool`. |
| 8 | `tally` | `list<TallyEntry>(64)` | the sent-order tally of section 4.15. `TallyEntry` is a struct of `at_ms` `u64`, `notional` `u64` (raw value in units of 10^-8) and `count` `u64`. |

The largest payload is 1 879 bytes, so `ct_len` fits in 2 048.

Vault rules

- A record is written only after a session with this credential has passed the permission gate (section 4.5). A refused key is never stored.
- A reader MUST reject a wrong magic, an unknown version, venue or aead byte, a `ct_len` outside 1 to 2048, and a length other than 40 + `ct_len` + 16. Every failure is one error, `invalid_vault`.
- The record is sealed again, with a fresh nonce, when `last_nonce`, `dms`, `policy` or `tally` changes. The worker cannot reach `localStorage`. It hands the new file to the page in a `vault` event and the page stores it.
- Opening the vault runs no second Argon2id pass. The wallet is already unlocked.
- "Forget key" deletes the `localStorage` entry and zeroizes the worker's copy of the credential.
- The 128-byte bounds are limits of this format. Open: the real lengths of Bitfinex keys and secrets are not stated in the sources.

Where each secret is

| Item | Page thread | Worker JavaScript | wasm memory in the worker | Storage |
|---|---|---|---|---|
| API key | while it is typed | inside the one message that carries it | yes | `vault` mode: encrypted |
| API secret | while it is typed | inside the one message that carries it | yes, zeroized on lock | `vault` mode: encrypted. Never in the clear. |
| auth signature, auth frame | never | the frame text, until it is written to the socket | built here | never |
| vault key | never | never | yes, while the session lives | never |

The credential is zeroized, and the socket closed, on each of these: `bfx.disconnect`, `bfx.forget`, wallet `lock`, the permission gate refusing the key, 1 800 000 ms without a `bfx.activity` message (the idle lock, proposal), and the end of the worker when the tab closes.

- 60 000 ms (proposal) before the idle lock acts, the worker sends the event `idle` with the time it will act. The page shows the warning of section 4.14 with the button `Stay connected`. Any `bfx.activity` message cancels the warning.
- When the connection carries the dead man switch (section 4.14), every one of these closes makes Bitfinex cancel every open order of the account. The idle lock is one of them.

### 4.3 Rust interface of niscoa-venue-bitfinex

```rust
pub const AUTH_WS_URL: &str = "wss://api.bitfinex.com/ws/2";

pub struct Credential { /* key and secret; zeroized on drop; no Debug output */ }
impl Credential {
    pub fn new(api_key: &str, api_secret: &str) -> Result<Credential, VenueError>;
    pub fn key_hint(&self) -> String;                 // first 8 characters of the key
    pub fn gid(&self) -> u64;                         // section 4.8
}

pub struct BfxMarket { pub market: MarketId, pub symbol: String, pub base: AssetId, pub quote: AssetId,
                       pub min_qty: Qty, pub max_qty: Qty, pub price_sig_digits: u8, pub test: bool }

pub struct TallyEntry { pub at_ms: u64, pub notional: Notional, pub count: u64 }

pub struct SessionConfig { pub dms: bool, pub last_nonce: u64, pub policy: RiskPolicy,
                           pub tally: Vec<TallyEntry>,  // section 4.15
                           pub markets: Vec<BfxMarket>, pub simulator: bool,
                           pub allow_live: bool }     // set by the facade from the cargo feature, never from an argument

pub enum BfxMode { Live, PaperAccount, Simulator }

pub enum BfxSessionState { Idle, Connecting, Authenticating, Checking, Confirming, Arming, Syncing, Ready,
                           ReadOnly, Paused, Disconnected, Refused, Failed, Locked }

pub struct BfxOrderRequest { pub market: MarketId, pub side: Side, pub kind: OrderKind, pub qty: Qty,
                             pub tif: Tif, pub post_only: bool }

pub struct BookTop { pub best_bid: Option<Price>, pub best_ask: Option<Price>, pub state: FeedState }

pub struct OrderPreview { pub ticket: u64, pub mode: BfxMode, pub user_id: u64, pub market: MarketId,
                          pub symbol: String, pub side: Side, pub bfx_type: String, pub qty: Qty,
                          pub price: Option<Price>, pub price_was_rounded: bool, pub notional: Notional,
                          pub post_only: bool, pub retype: bool, pub dms: bool, pub expires_at_ms: u64 }

pub enum CancelTarget { Order { id: u64 }, Client { cid: u64, cid_date: String }, Mine, All }

pub struct Output { pub send: Vec<String>, pub events: Vec<VenueEvent>, pub close: bool }

pub struct BfxSession { /* private */ }
impl BfxSession {
    pub fn new(credential: Credential, config: SessionConfig) -> BfxSession;
    pub fn on_open(&mut self, now_ms: u64) -> Output;                 // returns the auth frame of a probe or an armed connection
    pub fn on_text(&mut self, text: &str, now_ms: u64) -> Output;
    pub fn on_close(&mut self, now_ms: u64) -> Output;
    pub fn on_tick(&mut self, now_ms: u64) -> Output;                 // call every 250 ms
    pub fn reconnect_delay_ms(&self, now_ms: u64) -> Option<u64>;     // section 4.6, the connection budget included
    pub fn state(&self) -> BfxSessionState;
    pub fn mode(&self) -> Option<BfxMode>;
    pub fn dms_active(&self) -> bool;                                 // the open connection is armed
    pub fn last_nonce(&self) -> u64;
    pub fn tally(&self) -> Vec<TallyEntry>;
    pub fn view(&self) -> AccountView;                                // balances, orders, fills of this session
    pub fn confirm_mode(&mut self, mode: BfxMode, now_ms: u64) -> Result<Output, VenueError>;
    pub fn preview(&mut self, request: &BfxOrderRequest, top: &BookTop, paused: bool, now_ms: u64) -> Result<OrderPreview, VenueRefusal>;
    pub fn place(&mut self, ticket: u64, typed_qty: Option<Qty>, paused: bool, now_ms: u64) -> Result<Output, VenueError>;
    pub fn cancel(&mut self, target: &CancelTarget, now_ms: u64) -> Result<Output, VenueError>;
    pub fn set_policy(&mut self, policy: RiskPolicy, password_checked: bool) -> Result<RiskPolicy, VenueError>;
    pub fn activity(&mut self, now_ms: u64);
    pub fn lock(&mut self);                                           // zeroizes; the object is unusable afterwards
}

pub fn parse_caps(caps: &str) -> Result<Caps, VenueError>;
pub fn gate(caps: &Caps) -> GateOutcome;                              // Trade, ReadOnly or Refuse(Vec<String>)
pub fn auth_sig(api_secret: &[u8], auth_payload: &[u8]) -> [u8; 48];  // HMAC-SHA384
```

- The driver follows the pattern of `niscoa-feed` and its page driver (ARCHITECTURE 3.6 and 5.6): after every call that returns an `Output` it writes `send` to the socket, delivers `events`, closes the socket when `close` is true, and reads `reconnect_delay_ms(now_ms)`. When that returns a value, the driver opens a new socket after that many milliseconds. `None` means no new socket.
- `Output.send` is the only way a frame leaves the crate. No function returns the secret or the auth signature apart from the auth frame in `on_open`.
- `VenueEvent`, `AccountView`, `RiskPolicy`, `VenueRefusal` and `VenueError`: sections 4.15, 4.16 and 4.18.

### 4.4 Authentication

Bitfinex documents `dms: 4` in the auth frame as "when socket is closed, cancel all account orders". Closing a socket that carries it therefore changes the account. The session never sends it before it knows that the key is accepted and that the account is one this build may trade on. Authentication has two kinds of connection.

| Connection | Auth frame | Opened when | Used for |
|---|---|---|---|
| probe | no `dms` field | at the start of every connect cycle: the first connect and every reconnect | the permission gate (section 4.5) and the mode (section 4.12). Closing it changes nothing on the account. |
| armed | `dms: 4` | only after the probe has left the state `Checking` toward `Arming` (section 4.6): the gate gave trade, the mode is known, the build allows it (`allow_live`), and any change of badge is confirmed. Only when the switch is on. | trading with the dead man switch on |

- When the switch is off, or the key is read-only, the probe is the connection the session trades on. No connection of that session carries `dms`.
- When the switch is on and the key can trade, the session closes the probe and opens the armed connection. It reaches `Ready` only on the armed connection.
- The first auth frame of every connect cycle MUST NOT carry `dms`.

The worker opens the socket. When it is open, `on_open` returns one frame.

| Field | Value |
|---|---|
| `event` | `"auth"` |
| `apiKey` | the API key |
| `authNonce` | the nonce, written as a string of digits |
| `authPayload` | `AUTH` followed by the nonce digits |
| `authSig` | lower-case hex of HMAC-SHA384 with key = the UTF-8 bytes of the secret and message = the UTF-8 bytes of `authPayload`. 96 characters. |
| `dms` | `4` on an armed connection. Absent on a probe connection. |
| `filter` | `["trading","wallet","balance","notify"]` |

- `nonce = max(now_ms * 1000, last_nonce + 1)`. It is at most 2^53 - 1. A nonce is used once. Bitfinex requires a strictly increasing nonce per key, and microseconds are the unit of its own client.
- The field `calc` is not sent.
- The reply is an object with `event` `"auth"`. `status` equal to `"OK"` is success. Any other `status` is failure. The live server sends `"FAILED"`, with `code` and `msg`.
- On success the reply carries `userId` and `caps`. The session goes to the permission gate at once.
- On an armed connection the session also requires `userId` and the gate result to equal those of the probe of the same cycle. Otherwise the state is `Failed` with `venue_session_changed`, and the socket is closed. This close happens on an armed connection, so Bitfinex cancels the open orders of that account. The account is the one the probe accepted a moment before.
- On failure the session state is `Failed`, the socket is closed and the session does not retry by itself. Code `10114` is reported as `venue_nonce_rejected`. Every other code is `venue_auth_failed` with Bitfinex's `msg`.
- Nothing is sent before the auth reply. Bitfinex answers an input on an unauthenticated socket with `{"event":"error","msg":"auth: invalid","code":10100}`.

Test vectors for `auth_sig`. They MUST be frozen in the crate's tests.

| Secret | Payload | HMAC-SHA384, hex |
|---|---|---|
| RFC 4231 test case 2 | RFC 4231 test case 2 | `af45d2e376484031617f78d2b58a6b1b9c7ef464f5a01b47e42ec3736322445e8e2240ca5e69e2c78b3239ecfab21649` |
| `niscoa-test-secret-not-real` | `AUTH1796500000000000` | `727d6eb147f1789b81e6c52a42a1ba60d54c7c17246a3094053bd9a7e47f3a24ddd724a2d27ffa1ba85a38f869ac0c9f` |
| the empty string | `AUTH1` | `cbec8f25332100a3338523f17709a9f64bbf17b6c675bf658f318c86cbb009d903e57ef819cbc1db8d29f735bde20319` |

Open: whether Bitfinex accepts `authNonce` only as a string, and whether the payload form of its own Node client (`AUTH`, then the nonce twice) is also accepted. This design sends the documented form only.

### 4.5 Permission gate

`caps` in the auth reply is a string. `parse_caps` accepts a JSON object of scopes, each an object with `read` and `write` set to 0 or 1. It also accepts the same text with unquoted keys, because the sample in Bitfinex's own documentation is written that way. Anything else does not parse.

| Scope | `read` | `write` |
|---|---|---|
| `orders` | MUST be 1 | 1 gives trading. 0 gives read-only mode. |
| `wallets` | MUST be 1 | MUST be 0 (it allows transfers between wallets) |
| `withdraw` | MUST be 0 | MUST be 0 |
| `ui_withdraw` | MUST be 0 | MUST be 0 |
| `account` | any | MUST be 0 |
| `settings` | any | MUST be 0 |
| `funding` | any | MUST be 0 |
| `positions` | any | MUST be 0 |
| `bfxpay` | any | MUST be 0 |
| `history` | any | MUST be 0 |
| any other scope | any | MUST be 0 |

- A scope of this table that is missing, a value other than 0 or 1, or a `caps` string that does not parse, refuses the key.
- On refusal `Output.close` is true and no input is ever sent. The credential is zeroized. The state is `Refused`. The event lists every offending permission, for example `withdraw.write`.
- A key the gate refuses never carried `dms`. The gate first runs on the probe connection, whose auth frame has no `dms` field (section 4.4). Closing it leaves every order on the account as it was. A gate result on the armed connection that differs from the probe's is `venue_session_changed` (section 4.4).
- The page then shows the refusal line of section 4.18. It tells the user to delete that key at bitfinex.com, because it has been typed into a browser.
- The gate runs on both connections of every connect cycle, the first connect and every reconnect.

Open: the exact `caps` text of a real key. The only sample is in the documentation.

### 4.6 Session states

| State | Meaning | Connection | New orders | Cancels |
|---|---|---|---|---|
| `Idle` | no socket | | no | no |
| `Connecting` | the socket is opening | | no | no |
| `Authenticating` | the auth frame is sent | probe or armed | no | no |
| `Checking` | auth accepted and gate passed on the probe. Waiting for the first `ws` to learn the mode. | probe | no | no |
| `Confirming` | the mode differs from the mode the user last confirmed. No order is sent until the user confirms. | probe, or the trading connection after a later change of mode | no | on the trading connection only |
| `Arming` | the probe is being closed and the armed connection opened | none | no | no |
| `Syncing` | waiting for the `ws` and `os` snapshots on the connection the session trades on | probe when the switch is off or the key is read-only, otherwise armed | no | no |
| `Ready` | both snapshots have arrived | trading | yes | yes |
| `ReadOnly` | as `Ready`, with a key that cannot write orders | probe | no | no |
| `Paused` | Bitfinex reported maintenance | trading | no | yes |
| `Disconnected` | the socket closed. A retry is pending. | none | no | no |
| `Refused` | the gate refused the key, or the build does not trade on this kind of account (section 4.12) | none | no | no |
| `Failed` | authentication failed, or the armed connection did not match the probe | none | no | no |
| `Locked` | the credential is zeroized | none | no | no |

"The mode the user last confirmed" is the mode of this credential's last `Ready` or `ReadOnly` in this worker. The first mode a credential reaches needs no confirmation: the setup page shows it, with the badge, before any order.

Transitions

| From | Event | To |
|---|---|---|
| `Idle`, `Disconnected` | the driver opens the socket | `Connecting` |
| `Connecting` | socket open. The auth frame of a probe, or of an armed connection when the state before was `Arming`, is sent. | `Authenticating` |
| `Authenticating` | probe: auth reply `OK`, gate gives trade or read-only | `Checking` |
| `Authenticating` | probe: auth reply `OK`, gate refuses | `Refused` |
| `Authenticating` | armed: auth reply `OK`, `userId` and gate result equal the probe's | `Syncing` |
| `Authenticating` | armed: auth reply `OK`, `userId` or gate result differs from the probe's | `Failed` (`venue_session_changed`) |
| `Authenticating` | auth reply not `OK` | `Failed` |
| `Checking` | first `ws`: the mode is `Live` and `allow_live` is false | `Refused` (`venue_live_disabled`) |
| `Checking` | first `ws`: the mode differs from the mode the user last confirmed | `Confirming` |
| `Checking` | first `ws`: the mode is allowed and needs no confirmation. The switch is on and the gate gave trade. | `Arming` |
| `Checking` | first `ws`: the mode is allowed and needs no confirmation. The switch is off, or the key is read-only. | `Syncing` |
| `Confirming`, on the probe | `confirm_mode` with the session's mode | `Arming` or `Syncing`, by the two rows above |
| `Arming` | the probe socket has closed | `Connecting`, after `reconnect_delay_ms` |
| `Syncing` | both `ws` and `os` received, and on an armed connection the mode equals the probe's | `Ready` or `ReadOnly` |
| `Syncing` | on an armed connection, the first `ws` gives another mode than the probe's | `Failed` (`venue_session_changed`) |
| `Checking`, `Syncing` | 30 000 ms without the frames the state waits for | `Disconnected` |
| `Ready`, `ReadOnly`, `Paused` | a later `ws` or `wu` makes the mode `Live` and `allow_live` is false | `Refused` (`venue_live_disabled`) |
| `Ready`, `ReadOnly`, `Paused` | a later `ws` or `wu` changes the mode and `allow_live` allows it | `Confirming` |
| `Confirming` | `confirm_mode` with the session's mode, when the trading connection is already synced | `Ready` or `ReadOnly` |
| `Ready`, `ReadOnly` | info code `20060`, or `platform.status` 0 | `Paused` |
| `Paused` | info code `20061` | `Ready` or `ReadOnly` |
| any connected state | info code `20051` | `Disconnected` |
| any connected state except `Arming` | socket closed, or no frame of any kind for 30 000 ms | `Disconnected` |
| any | `lock` | `Locked` |

- `on_close` in `Arming` does not change the state. The probe's close is expected.
- A close in `Checking`, `Confirming` or a `Syncing` on the probe changes nothing on the account: no `dms` was sent. A close of an armed connection, in any state, makes Bitfinex cancel every open order of the account. The user chose this when the switch was on (section 4.14).
- The order in which Bitfinex sends its snapshots after auth is open. The session therefore waits for what it needs and assumes no order. The probe ignores `os`.
- Bitfinex sends a heartbeat `[0,"hb"]` on an idle channel. The 30 000 ms silence rule counts every frame.

Reconnect schedule and connection budget

- Retry delays after a close: 1 000 ms, then 20 000, 40 000, 80 000, 160 000, then 300 000 ms each time.
- The sequence starts again only after a trading connection has stayed in `Ready` or `ReadOnly` for 15 000 ms (proposal). A socket that authenticates and drops at once keeps climbing the sequence.
- Connection budget. Bitfinex limits new authenticated connections. Its documents give two figures (5 per 15 s, and 15 per 5 minutes, open item 5). The session keeps the opening times of its own sockets. It never opens a socket when that would make more than 4 openings in any 15 000 ms, or more than 14 in any 300 000 ms (proposal: one below each figure). It then waits until the oldest opening leaves the window. A connect cycle with the switch on opens two sockets, and both count.
- In `Arming`, `reconnect_delay_ms` returns 0 when the budget allows, and otherwise the wait the budget needs.
- `Refused`, `Failed` and `Locked` have no retry. The user starts again from the setup page.

### 4.7 Account events

All account messages arrive on channel 0 as `[0, TYPE, PAYLOAD]`.

| Type | Handling |
|---|---|
| `os` | Replaces the list of open orders. |
| `on` | A new open order. Create it, or attach it to the `sent` order with the same `cid` and `gid`. |
| `ou` | Update remaining quantity, price and status text. |
| `oc` | The order left the book. Remaining 0 means filled. Otherwise cancelled, with Bitfinex's status text. |
| `te` | A fill. Shown at once. The fee is not known yet. |
| `tu` | The same fill with fee and fee currency. Matched by trade id. It can be late. |
| `ws` | Replaces the balances. |
| `wu` | Updates one balance. |
| `n` | The answer to a request (`on-req`, `oc-req`, `oc_multi-req`). `STATUS` `SUCCESS` acknowledges it. `ERROR` or `FAILURE` means it failed: show `TEXT`. `CODE` is not used. |
| `ps`, `pn`, `pu`, `pc` | The account has a margin or derivatives position. Raise the alarm `positions_present`. |
| `bu`, `miu`, funding types, any unknown type | Ignored and counted. |
| `hb` | Liveness only. |

Array positions. Fields not listed are ignored.

| Array | Index: field |
|---|---|
| order (`os`, `on`, `ou`, `oc`, and `n[4]` of an order request) | 0 `ID`, 1 `GID`, 2 `CID`, 3 `SYMBOL`, 4 `MTS_CREATE`, 5 `MTS_UPDATE`, 6 `AMOUNT` (remaining, sign is the side), 7 `AMOUNT_ORIG`, 8 `TYPE`, 12 `FLAGS`, 13 `STATUS`, 16 `PRICE`, 17 `PRICE_AVG` |
| trade (`te`, `tu`) | 0 `ID`, 1 `SYMBOL`, 2 `MTS`, 3 `ORDER_ID`, 4 `EXEC_AMOUNT`, 5 `EXEC_PRICE`, 6 `ORDER_TYPE`, 7 `ORDER_PRICE`, 8 `MAKER` (1 or -1), 9 `FEE` (`tu` only), 10 `FEE_CURRENCY` (`tu` only), 11 `CID` |
| wallet (`ws`, `wu`) | 0 `WALLET_TYPE`, 1 `CURRENCY`, 2 `BALANCE`, 4 `BALANCE_AVAILABLE` (can be null) |
| notification (`n`) | 0 `MTS`, 1 `TYPE`, 4 `NOTIFY_INFO`, 6 `STATUS`, 7 `TEXT` |

Decoding rules

- Fields are read by index. Extra fields at the end of an array are ignored. An array that is too short for a field this table needs is dropped and counted.
- Numbers are read from the raw JSON token with the exact decimal reader of `niscoa-types` (`parse_fixed`). Exponent forms such as `7e-8` are accepted. No float is ever created.
- Ids (`ID`, `GID`, `CID`, trade ids) are read as `u64` from the raw token.
- A frame that is not valid JSON, or a channel 0 payload of the wrong shape, is dropped and counted. It never panics and never closes the session by itself.
- The crate keeps counters for dropped and unknown frames. The page shows them on the setup page.

### 4.8 Orders: mapping and encoding

From the terminal's order types to Bitfinex

| `kind` | `tif` | `post_only` | Bitfinex `type` | `price` | `flags` | First release |
|---|---|---|---|---|---|---|
| limit | `gtc` | false | `EXCHANGE LIMIT` | sent | none | yes |
| limit | `gtc` | true | `EXCHANGE LIMIT` | sent | 4096 (Post Only) | yes |
| limit | `ioc` | false | `EXCHANGE IOC` | sent | none | yes |
| limit | `fok` | false | `EXCHANGE FOK` | sent | none | yes |
| limit | `ioc` or `fok` | true | refused: `post_only_needs_gtc` | | | |
| market | any | false | `EXCHANGE MARKET` | not sent | none | off (owner decision 3) |

- Immediate-or-cancel and fill-or-kill are order types at Bitfinex, not flags.
- `fok` is refused on Paper and on the devnet (API 2.2). The Bitfinex venue is the one place that accepts it (section 16.3).
- The same type names without the word `EXCHANGE` are margin orders. The encoder has no code path that writes them.

The new-order frame is `[0,"on",null,DETAILS]`.

| Field of `DETAILS` | Value |
|---|---|
| `gid` | the credential's group id (below) |
| `cid` | the client id (below) |
| `type` | from the mapping table |
| `symbol` | the `symbol` of the market file. It is never computed from the market name. |
| `amount` | the quantity as a decimal string. Positive buys. Negative sells. |
| `price` | the rounded price as a decimal string. Absent for a market order. |
| `flags` | `4096` for post-only. Absent otherwise. |
| `meta` | `{"protect_selfmatch":1}`: Bitfinex cancels the incoming order if it would match the account's own order |

Never sent: `lev`, `price_trailing`, `price_aux_limit`, `price_oco_stop`, `tif`, `aff_code`, and the flags Hidden, Close, Reduce Only, OCO and No Var Rates.

Example

```json
[0,"on",null,{"gid":9163283454517,"cid":1796472063000,"type":"EXCHANGE LIMIT","symbol":"tBTCUSD","amount":"-0.01","price":"43000","flags":4096,"meta":{"protect_selfmatch":1}}]
```

Price and quantity

- A price has at most `priceSigDigits` significant digits (5 at Bitfinex) and at most 8 decimals. Bitfinex cuts off a price with more digits. The session therefore rounds first: a buy price down, a sell price up, as on Paper (ARCHITECTURE 3.7). The preview shows the rounded price and sets `price_was_rounded`.
- A quantity is at least `minQty` and at most `maxQty` of the market file. `Qty` cannot carry more than 8 decimals.
- `minQty` and `maxQty` come from Bitfinex's public pair information, which a browser cannot read. `scripts/update-markets.mjs` writes them into the market file at build time. A rejection by Bitfinex is the final word.

Ids

| Id | Rule |
|---|---|
| `cid` | `max(now_ms, last_cid + 1)`. Bitfinex allows 45 bits (at most 35 184 372 088 831) and expects it to be unique per UTC day. The session stores the UTC date of creation as `cid_date`, in the form `YYYY-MM-DD`. |
| `gid` | The first 44 bits of `SHA-256("niscoa-bfx-gid-v1" \|\| api_key)`, as an unsigned integer. It is the same after a reload, so the orders that Niscoa placed with this key can be told apart from the rest of the account. |

Reading orders that exist at Bitfinex

| Bitfinex field | In Niscoa |
|---|---|
| `GID` equal to the credential's `gid` | the order is marked as placed through Niscoa. Any other order is marked `Placed elsewhere`. |
| `SYMBOL` | the market, through the market file. An unknown symbol is shown as it is. |
| sign of `AMOUNT` | the side. The absolute value is the remaining quantity. |
| `TYPE` | by the mapping table read backwards. Any other type is shown with Bitfinex's own type text. Such an order can be cancelled and nothing else. |
| `FLAGS` with bit 4096 | post-only |
| `STATUS` | shown as text. The state of an order comes from the message type and the amounts, never from this text. |

### 4.9 Order lifecycle

| State | Entered when | Words |
|---|---|---|
| `sent` | the frame was written to the socket | Sent |
| `open` | `n` of type `on-req` with `SUCCESS`, or `on` | Open |
| `part_filled` | `on` or `ou` with remaining below the quantity | Part filled |
| `filled` | `oc` with remaining 0 | Filled |
| `cancelled` | `oc` with remaining above 0 | Cancelled, then Bitfinex's status text |
| `rejected` | `n` of type `on-req` with `ERROR` or `FAILURE` | Rejected, then Bitfinex's text |
| `unconfirmed` | the order was `sent`, `open` or `part_filled` when the socket closed, and it is not in `os` after the reconnect (section 4.13) | From `sent`: Not confirmed. Check this order at bitfinex.com. From `open` or `part_filled`: Gone from the book. Filled or cancelled. Check bitfinex.com. |

- An order that fills at once can produce `oc` and no `on`. `sent` to `filled` is a valid step.
- A `te` can arrive before the acknowledgement.
- An order is never sent twice. No state leads back to `sent`.
- When no answer arrives within 10 000 ms the order stays `sent` and the page shows "Bitfinex has not answered yet." The row offers cancel by `cid`.
- `unconfirmed` is final for Niscoa. The socket has no order history, so Niscoa cannot learn what happened to an order that left the book while it was away. The balances after the reconnect are correct either way.

### 4.10 Cancel

| Control (Words) | Frame | What it cancels |
|---|---|---|
| Cancel, on an order row | `[0,"oc",null,{"id":ID}]`. For an order that has no id yet: `[0,"oc",null,{"cid":C,"cid_date":"YYYY-MM-DD"}]` | one order |
| Cancel Niscoa orders | `[0,"oc_multi",null,{"gid":[G]}]` | every open order placed through Niscoa with this key |
| Cancel every order | `[0,"oc_multi",null,{"all":1}]` | every open order of the account, also orders placed elsewhere and derivatives orders |

- "Cancel every order" asks once before it sends: "This cancels every order on this Bitfinex account. That includes orders you placed elsewhere."
- Cancel controls work in `Ready` and `Paused`. They are not subject to the limits of section 4.15 and not to the pause file.
- A cancel is acknowledged by `n` of type `oc-req` or `oc_multi-req`. The order changes state only when its `oc` arrives.
- A key in read-only mode cannot cancel. The controls are hidden.

### 4.11 Balances, fills and the journal

- Only wallets of type `exchange` are shown and used. When the snapshot holds a balance in a `trading` (margin) or `deposit` (funding) wallet, the page shows one line: "Niscoa uses your Exchange wallet only."
- `BALANCE_AVAILABLE` can be null. The session then sends `[0,"calc",null,[["wallet_exchange_CUR"]]]` for the currencies of the active market, at most one frame every 2 000 ms. Until an answer arrives the available balance is shown as unknown. Bitfinex allows 30 calculations per frame and 8 per second.
- The session checks a new order against the available balance when it is known. Bitfinex's own answer is the final word.
- A fill is shown on `te`. Its fee is added on `tu`.
- Any position message raises the alarm of section 4.7. The page shows: "This account has a margin position. Niscoa does not manage it."
- Journal: fills and the final state of orders seen in this browser are appended to the IndexedDB database `niscoa`, object store `live_journal`, with an auto-increment key. A record is a `VenueOrder` or a `VenueFill` of section 4.16 with the field `money` added (section 2.4), or a gap record `{ venue: "bitfinex", mode, money, gapFromMs, gapToMs }`. The page writes it from the events of the worker. The user can export it and clear it. It is not a complete history. The page says: "History from this browser only. See bitfinex.com for the rest."

### 4.12 Paper account or live

Bitfinex has paper sub-accounts with test currencies whose names start with `TEST`. The socket does not say which kind of account a key belongs to. The session infers it.

1. After the first `ws` of the probe: when the snapshot has at least one wallet and every currency in it starts with `TEST`, the mode is `PaperAccount`. In every other case, an empty snapshot included, the mode is `Live`.
2. In `PaperAccount` mode only markets of `markets.bitfinex-test.json` can be traded. In `Live` mode only markets of `markets.bitfinex.json` can be traded, and that file holds no test pair. Any other symbol is refused with `symbol_not_allowed`.
3. When a later `ws` or `wu` shows a currency that does not start with `TEST`, a `PaperAccount` session becomes `Live` at once. The state is `Confirming` (section 4.6): new orders are blocked until the user confirms the new badge with `bfx.confirmMode`. Cancels keep working.
4. A session never moves from `Live` to `PaperAccount`.
5. `Simulator` mode exists only in a test build, where the URL is the simulator's.
6. A package built without the cargo feature `bitfinex-live` has `allow_live` false. As soon as the mode of such a session is `Live`, the session sends nothing more, closes the socket and zeroizes the credential. The state is `Refused` and the error is `venue_live_disabled`. No order can have been sent before that, because an order needs `Ready` and `Ready` needs the first `ws`. The first `ws` arrives on the probe, which carries no `dms`, so this close leaves every order on the account as it was. A key that rule 1 finds to be live therefore changes nothing on that account in a build for paper accounts only. This rests on an auth without `dms` arming nothing, which rows 2 and 18 of the owner's check confirm (open item 4).
7. Rule 6 can also act later, on an armed connection of a paper account whose snapshot gains a currency without `TEST` (rule 3). That close makes Bitfinex cancel the open orders of that account. It is the account the user armed the switch for. When the switch was armed, that account was inferred to be a paper account by rule 1. If a live account can show only `TEST` currencies in its first snapshot (open item 6), the inference is wrong, and this close cancels every open order of a live account in a build that has no live path.

Open: whether a live account can hold or trade `TEST` pairs, and whether a paper account behaves like a live one on the same socket in every detail. The owner's check of section 11.4 settles the second.

### 4.13 Reconnect and reconcile

1. On close, the state is `Disconnected`. The ticket is disabled at once. The page shows the dead man switch line of section 4.14.
2. The driver waits `reconnect_delay_ms(now_ms)` and opens a new socket.
3. The connect cycle of section 4.6 runs again: the probe with a new nonce, the gate, the mode, a confirmation when the mode changed, then the armed connection when the switch is on.
4. The session waits for `ws` and `os` on the trading connection.
5. Reconcile. Every order in state `sent`, `open` or `part_filled` from before the close is looked up in the new `os` by `cid` and `gid`, then by id. Found: it takes the state the snapshot shows. Not found: the order becomes `unconfirmed`, whether the dead man switch was on or off. It may have filled, or been cancelled, in the gap or just before the close, and the `te` and `oc` frames can be lost with the socket.
6. Nothing is sent again. The user places a new order if they want one.
7. Fills that happened while the socket was closed are not delivered. The balances of the new `ws` are correct. The journal marks the gap with its start and end time.

### 4.14 Dead man switch

Bitfinex offers one switch, sent in the auth frame as `dms: 4`: when the socket closes, Bitfinex cancels all orders of the account. The session sends it only in the auth frame of an armed connection (sections 4.4 and 4.6). That is after the gate has given trade, the mode is known and allowed, and any change of badge is confirmed. A probe never carries it. A read-only session never carries it.

| Setting | What happens when the tab closes, the network drops or the idle lock acts | Words shown beside the setting |
|---|---|---|
| on | Bitfinex cancels every open order of the account, also orders placed elsewhere | If this tab closes, goes offline or sits idle for 30 minutes, Bitfinex cancels every open order on this account. |
| off | open orders stay at Bitfinex and can fill while Niscoa is closed | If this tab closes, goes offline or sits idle for 30 minutes, your orders stay open at Bitfinex. |

- The default is on (proposal).
- The setting decides whether a connect cycle arms a connection. A change takes effect at the next connect cycle. The page says so.
- `BfxStatus.dmsActive` is true while the open connection is armed.
- While disconnected the page shows one of two lines. When the closed connection was armed: "Offline. Bitfinex is cancelling your open orders." Otherwise: "Offline. Your orders are still open at Bitfinex."
- With the switch on, a limit order does not outlive the tab. The review step says so when `OrderPreview.dms` is true and the order can rest: "This order is cancelled if this tab closes."
- Idle warning. 60 000 ms before the idle lock (section 4.2) the page shows, when the connection is armed: "No activity. In 1 minute Niscoa disconnects and Bitfinex cancels every open order on this account." Otherwise: "No activity. In 1 minute Niscoa disconnects." The button reads `Stay connected`.

Open (open item 4). The owner's check of section 11.4 settles these parts. Whether the switch fires while another authenticated connection of the same account is open: row 13. What it does to orders placed in a reconnect gap: row 15. Whether it reaches orders placed at bitfinex.com, and how fast it acts: row 12. That an auth without `dms` arms nothing: rows 2 and 18.

One part stays open: that an armed auth frame whose auth fails arms nothing. No row tests it, because the session sends an armed frame only right after the probe of the same key has succeeded. This part fails toward cancelling. Such a frame is sent only when the user has turned the switch on, for the account the probe has just accepted. If it did arm the switch, the close that follows the failure (section 4.4) would cancel the open orders of that account, which is what the user chose. This part does not block G1.

### 4.15 Limits and confirmations

`RiskPolicy`. Amounts are in units of the quote currency (`USD` or `TESTUSD`).

| Field | Meaning | Default (proposal) | Highest allowed (proposal) |
|---|---|---|---|
| `max_order_notional` | largest value of one order | 100 | 5 000 |
| `max_daily_notional` | sum of the values of all orders sent in the last 24 hours | 500 | 25 000 |
| `max_open_orders` | open orders placed through Niscoa | 10 | 50 |
| `price_band_bps` | how far through the market a limit price may be | 200 | 1 000 |
| `retype_notional` | at or above this value the user types the quantity again | 50 | `max_order_notional` |
| `min_interval_ms` | least time between two orders | 1 000 | fixed |
| `max_orders_per_5min` | orders in any 5 minutes | 100 | fixed |
| `market_orders` | whether market orders may be sent | 0 (off) | owner decision 3 |

- Lowering a limit takes effect at once and needs nothing.
- Raising a limit needs the wallet password and `vault` mode. The wasm facade opens the keystore with the password before it calls `set_policy` with `password_checked` true. In `session` mode a limit cannot be raised.
- No limit can be set above the highest allowed value. No limit can be switched off.

The sent-order tally

The 24 hour and 5 minute rules count orders sent through Niscoa. The worker holds the tally for its whole life, from its creation to the reload, tab close or wallet `lock` that ends it. After `lock` the page terminates the worker (ARCHITECTURE 5.5, API 5.4 rule 3). The venue group keeps the worker's copy of the tally in its own memory: the latest tally of the worker's sessions, updated by every `tally` event, also after `bfx.disconnect`, `bfx.forget` and the idle lock. A new worker, after a reload or a wallet `lock`, gets the tally only from the page, by rules 3 to 5.

1. The tally is a list of `TallyEntry { at_ms, notional, count }`, at most 64 entries, oldest first. Each sent order adds an entry with count 1. Entries older than 24 hours are dropped.
2. When a new entry would make the list longer than 64, the two oldest entries merge into one: the later time, the sum of the values and the sum of the counts. A merged entry stays in the window longer than its parts, so a merge never lowers what the rules count.
3. The page passes its stored tally to `bfx.connectWithKey` and `bfx.connectFromVault`. The facade puts into `SessionConfig.tally` the union of that tally and the worker's copy of the tally from its earlier sessions. An entry present in both counts once. A connect in the same worker therefore cannot lower the tally. Only a new worker depends on the page for it.
4. After every sent order the worker sends the event `tally` with the whole list. The page stores it in `localStorage` under `niscoa.venue.bitfinex.tally.v1`. The leader tab does not repeat this event (section 4.17).
5. In `vault` mode the tally is also sealed in the vault record (section 4.2). On open, the facade adds the sealed tally to the union of rule 3. An entry present more than once counts once. The tally the page passes can then raise the count but not lower it below the sealed tally of the vault file the page hands in, nor below the worker's copy of the tally.
6. An entry that is not a valid time, value and count fails the connect with `invalid_request`. An entry with a time in the future is kept and counts until 24 hours after that time.

Who holds the rule in a new worker, after a reload or a wallet `lock`: the page, in both modes. The page alone stores the tally and the vault file, because the worker cannot reach `localStorage`.

- In `session` mode a script on the page can pass an empty tally at the first connect in a new worker, after a reload or a wallet `lock`.
- In `vault` mode the sealed tally resists a script that edits the tally it passes. It does not resist a script that drops the `vault` events, so that the stored file is never sealed again with new entries, or that puts back an older vault file. The first open in a new worker, after a reload or a wallet `lock`, then counts only the older sealed tally and the tally the page passes. An older file also brings back the limits and the dead man switch setting it held, limits the user lowered later included (section 9.1).

`preview` runs these checks in this order. The first that fails gives the refusal.

| # | Check | `VenueRefusal` |
|---|---|---|
| 1 | The state is `Ready` | `venue_not_ready` |
| 2 | The venue is not paused by the pause file (the page passes the flag) | `venue_paused` |
| 3 | The market is known and its quote is `USD` or `TESTUSD` | `unknown_market`, `quote_not_supported` |
| 4 | The market belongs to the mode (section 4.12) | `symbol_not_allowed` |
| 5 | The order maps to a row of section 4.8 that is enabled | `post_only_needs_gtc`, `market_orders_off` |
| 6 | The price is positive. It is then rounded. | `invalid_price` |
| 7 | The quantity is at least `minQty` and at most `maxQty` | `below_min_qty`, `above_max_qty` |
| 8 | `BookTop.state` is `live` and the side needed for the next check is present | `no_reference_price` |
| 9 | Price band: a buy price is at most `best_ask * (10 000 + price_band_bps) / 10 000`. A sell price is at least `best_bid * (10 000 - price_band_bps) / 10 000`. | `outside_price_band` |
| 10 | The value (price times quantity, or for a market order the best opposite price times quantity) is at most `max_order_notional` | `over_order_limit` |
| 11 | The value plus the 24 hour tally is at most `max_daily_notional` | `over_daily_limit` |
| 12 | Open orders placed through Niscoa are fewer than `max_open_orders` | `too_many_open_orders` |
| 13 | `min_interval_ms` and `max_orders_per_5min` hold | `too_fast` |
| 14 | When the available balance is known, it covers the order | `insufficient_available` |

- The price band stops a buy far above the market and a sell far below it. A passive price far from the market is not limited.
- `BookTop` comes from the page. The band guards against a mistyped price. It does not guard against a page that lies (section 9.5).
- A preview that passes returns an `OrderPreview` with a `ticket`. A ticket is valid for 30 000 ms and for one `place`. A new preview cancels the ticket before it. `place` with another ticket fails with `unknown_ticket` or `ticket_expired`.
- `place` runs checks 1, 2, 11, 12 and 13 again. For check 2 it uses the `paused` flag the page passes to `place`, not the flag of the preview. When `OrderPreview.retype` is true it also requires `typed_qty` to equal the previewed quantity, and fails with `retype_mismatch` otherwise.

The review step

- It shows, from the `OrderPreview` only: the badge and the user id, buy or sell, the market, the Bitfinex order type, the quantity, the price after rounding, the value, post-only when set, and the dead man switch line when it applies. A changed price carries the note "Price rounded to" and the price.
- Above `retype_notional` it has a field in which the user types the quantity again.
- Focus starts on Back. The confirm button ignores key repeat and acts on a full press and release only.
- The review step cannot be switched off for the money class `real` or `test`.

### 4.16 Worker protocol and wasm exports

The message protocol of ARCHITECTURE 5.5 and API 5.4 gains the methods below and one new message kind. Requests and responses keep the shapes `WalletRequest` and `WalletResponse` of API 5.4: `params` is an argument list, in order. A method name with the prefix `bfx.` is routed to the venue group.

```ts
interface BfxMethods {
  "bfx.connectWithKey": { params: [apiKey: string, apiSecret: string, dms: boolean, store: boolean, tally: TallyEntry[]]; result: BfxStatus };
  "bfx.connectFromVault": { params: [file: VenueVaultFile, tally: TallyEntry[]]; result: BfxStatus };
  "bfx.status": { params: []; result: BfxStatus };
  "bfx.view": { params: []; result: AccountView };
  "bfx.confirmMode": { params: [mode: BitfinexMode]; result: BfxStatus };
  "bfx.preview": { params: [request: BfxOrderRequest, top: BookTop, paused: boolean]; result: OrderPreview };
  "bfx.place": { params: [ticket: string, typedQty: Qty | null, paused: boolean]; result: { cid: string } };
  "bfx.cancel": { params: [target: CancelTarget]; result: null };
  "bfx.setPolicy": { params: [policy: RiskPolicy, password: string | null]; result: RiskPolicy };
  "bfx.setDms": { params: [dms: boolean]; result: null };
  "bfx.activity": { params: []; result: null };
  "bfx.disconnect": { params: []; result: null };
  "bfx.forget": { params: []; result: null };
}
```

- `store` true and `bfx.connectFromVault` need an unlocked `Wallet` in the worker. Without one they fail with `wallet_locked`. Every other `bfx.` method works without a `Wallet`.
- A connect method answers at once with the state `connecting`. The worker then creates the socket itself, and the next one when the session arms. It reads its own clock and passes the time into every venue call.
- `bfx.confirmMode` succeeds only in the state `confirming` and only with the mode the session holds. Otherwise it fails with `venue_not_ready`. The page calls it from a panel that shows the new badge, the user id and the button `Continue`.
- The page sends `bfx.activity` on user input in the terminal, at most once every 10 000 ms.
- The worker handles one request at a time (API 5.4 rule 2). Frames that arrive during a slow request, such as an unlock or a `bfx.setPolicy` that checks the password, wait in the worker's event queue and are handled after it. A very slow request can trip the silence rule of section 4.6. The session then reconnects by the normal rule.
- Secrets in these messages: the API key and secret in the params of `bfx.connectWithKey`, and the password in the params of `bfx.setPolicy`. No result and no event holds a secret.

Events. The worker also sends messages that answer no request. An event has no `id`, so the page cannot take it for a `WalletResponse`.

```ts
interface WorkerEvent { event: "bfx"; payload: VenueEvent }
```

```ts
type BfxSessionState =
  | "idle" | "connecting" | "authenticating" | "checking" | "confirming" | "arming" | "syncing"
  | "ready" | "read_only" | "paused" | "disconnected" | "refused" | "failed" | "locked";

interface BfxStatus {
  state: BfxSessionState;
  mode: BitfinexMode | null;
  userId: string | null;
  keyHint: string | null;
  dms: boolean;          // the setting
  dmsActive: boolean;    // the open connection is armed
  stored: boolean;
  policy: RiskPolicy;
}

interface TallyEntry { atMs: number; notional: Notional; count: number }

interface RiskPolicy {
  maxOrderNotional: Notional;
  maxDailyNotional: Notional;
  maxOpenOrders: number;
  priceBandBps: number;
  retypeNotional: Notional;
  minIntervalMs: number;
  maxOrdersPer5min: number;
  marketOrders: boolean;
}

interface BfxOrderRequest { market: MarketId; side: Side; kind: OrderKind; qty: Qty; tif: Tif; postOnly: boolean }
interface BookTop { bestBid: Price | null; bestAsk: Price | null; state: FeedState }

interface OrderPreview {
  ticket: string;
  mode: BitfinexMode;
  userId: string;
  market: MarketId;
  symbol: string;
  side: Side;
  bfxType: string;
  qty: Qty;
  price: Price | null;
  priceWasRounded: boolean;
  notional: Notional;
  postOnly: boolean;
  retype: boolean;
  dms: boolean;
  expiresAtMs: number;
}

type CancelTarget =
  | { type: "order"; id: string }
  | { type: "client"; cid: string; cidDate: string }
  | { type: "mine" }
  | { type: "all" };

type VenueOrderState = "sent" | "open" | "part_filled" | "filled" | "cancelled" | "rejected" | "unconfirmed";

interface VenueOrder {
  venue: "bitfinex";
  mode: BitfinexMode;
  id: string | null;
  cid: string | null;
  mine: boolean;
  market: MarketId | null;
  symbol: string;
  side: Side;
  bfxType: string;
  qty: Qty;
  remaining: Qty;
  price: Price | null;
  avgPrice: Price | null;
  postOnly: boolean;
  state: VenueOrderState;
  venueText: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}

interface VenueFill {
  venue: "bitfinex";
  mode: BitfinexMode;
  id: string;
  orderId: string;
  market: MarketId | null;
  symbol: string;
  side: Side;
  price: Price;
  qty: Qty;
  liquidity: Liquidity;
  fee: Amount | null;
  feeCurrency: string | null;
  timeMs: number;
}

interface VenueBalance { currency: string; total: Amount; available: Amount | null }

interface AccountView { status: BfxStatus; balances: VenueBalance[]; orders: VenueOrder[]; fills: VenueFill[] }

type VenueEvent =
  | { type: "state"; status: BfxStatus; reason: string | null }
  | { type: "refused"; permissions: string[] }
  | { type: "balances"; balances: VenueBalance[] }
  | { type: "order"; order: VenueOrder }
  | { type: "fill"; fill: VenueFill }
  | { type: "notice"; text: string }
  | { type: "alarm"; alarm: "positions_present" | "mode_changed" }
  | { type: "idle"; lockAtMs: number }
  | { type: "tally"; tally: TallyEntry[] }
  | { type: "vault"; file: VenueVaultFile };
```

- Bitfinex ids cross as decimal strings (API 1.2). `fee` is the absolute value of Bitfinex's fee field.
- `fills` in `AccountView` holds the fills of this session, newest last, at most 500.
- No event and no result carries the API key, the secret, the nonce or a signature.

Venue group of `niscoa-wasm`. It runs in the worker only.

| Export | Arguments | Returns | Notes |
|---|---|---|---|
| `BitfinexVenue.open` | `apiKey: string, apiSecret: string, dms: boolean, tally: TallyEntry[], markets: BitfinexMarket[], testMarkets: BitfinexMarket[], nowMs: number` | `BitfinexVenue` | `session` mode. Uses the union of `tally` and the worker's copy of the tally (section 4.15). |
| `wallet.sealVenue` | `venue: BitfinexVenue, nowMs: number` | `VenueVaultFile` | moves the session to `vault` mode. Refused until the gate has passed. |
| `wallet.openVenue` | `file: VenueVaultFile, tally: TallyEntry[], markets: BitfinexMarket[], testMarkets: BitfinexMarket[], nowMs: number` | `BitfinexVenue` | `vault` mode. Uses the union of the sealed tally, `tally` and the worker's copy of the tally (section 4.15). |
| `venue.url` | | `string` | the socket URL compiled into the package |
| `venue.onOpen` | `nowMs: number` | `VenueOutput` | the auth frame of a probe or an armed connection |
| `venue.onFrame` | `text: string, nowMs: number` | `VenueOutput` | |
| `venue.onClose` | `nowMs: number` | `VenueOutput` | |
| `venue.tick` | `nowMs: number` | `VenueOutput` | every 250 ms |
| `venue.reconnectDelayMs` | `nowMs: number` | `number \| null` | |
| `venue.status`, `venue.view` | | `BfxStatus`, `AccountView` | |
| `venue.confirmMode` | `mode: BitfinexMode, nowMs: number` | `VenueOutput` | |
| `venue.preview` | `request: BfxOrderRequest, top: BookTop, paused: boolean, nowMs: number` | `OrderPreview` | throws a `VenueRefusal` |
| `venue.place` | `ticket: string, typedQty: string \| null, paused: boolean, nowMs: number` | `VenueOutput` | |
| `venue.cancel` | `target: CancelTarget, nowMs: number` | `VenueOutput` | |
| `venue.setPolicy` | `policy: RiskPolicy, password: string \| null` | `RiskPolicy` | checks the password against the keystore when a limit rises |
| `venue.setDms` | `dms: boolean` | nothing | |
| `venue.activity` | `nowMs: number` | nothing | |
| `venue.lock` | | nothing | zeroizes |

`VenueOutput` is `{ send: string[], events: VenueEvent[], close: boolean }`.

- The worker passes the market lists from its own bundle (section 3.3).
- `BitfinexMarket` (API 5.5, ARCHITECTURE 3.9 and 5.7) gains the field `maxQty: Qty | null`. A reader treats a missing key as `null` (API 1.2). The venue trades only markets whose `maxQty` is not `null`. The terminal group ignores the field.
- The venue group takes the API key and secret as arguments. This is an exception to the rule of API 5.1 that no export takes a key (section 16.3). No export returns the secret. The key and the auth signature leave the package only inside the auth frame that `venue.onOpen` returns for the socket.

### 4.17 One leader tab

A key allows one stream of increasing nonces, and Bitfinex asks for a separate key per client. Two tabs with one key would also double every limit of section 4.15.

- A tab that wants to connect asks for the Web Locks lock `niscoa.bitfinex`. The tab that holds it is the leader. Only the leader's worker opens the socket.
- The leader repeats every `VenueEvent` except `vault`, `tally` and `idle` on the `BroadcastChannel` named `niscoa.bitfinex.v1`.
- Any other tab is a follower. It shows balances, orders and fills from the channel, with the line "Open in another tab. Trade there." It has no ticket and no cancel control.
- When the leader tab closes, its socket closes and the lock is free. A follower does not take over by itself. Its user connects there on purpose.
- Another program that uses the same key breaks the nonce order. Bitfinex then answers `10114`. The page shows the line of section 4.18 that tells the user to make a key for Niscoa alone.

### 4.18 Errors

New error types. `VenueRefusal` is the list of section 4.15. `VenueErrorType` is the list below. Section 16.3 adds both to `ErrorType`.

| `errorType` | When | Words |
|---|---|---|
| `invalid_credential` | key or secret is empty, too long or not printable ASCII | Check the key and the secret. |
| `wallet_locked` | a vault action without an unlocked wallet | Unlock your Niscoa wallet first. |
| `invalid_vault` | the stored record cannot be opened | The saved key cannot be read. Enter the key again. |
| `venue_auth_failed` | auth reply not `OK`, any code but `10114` | Bitfinex did not accept this key. Then Bitfinex's text. |
| `venue_nonce_rejected` | auth reply with code `10114` | Bitfinex did not accept this key. It may be in use elsewhere. Make a key just for Niscoa. |
| `venue_key_refused` | the permission gate refused the key | This key can do too much. Delete it at bitfinex.com. Make a key with Orders read, Orders write and Wallets read. Then the list of permissions to remove. |
| `venue_live_disabled` | the account is not a paper account and the build has no live path (section 4.12) | This version works with Bitfinex paper accounts only. |
| `venue_session_changed` | the armed connection gave another user id, permission result or mode than the probe (section 4.6) | Bitfinex answered differently on the second connection. Connect again. |
| `venue_read_only` | an order or cancel with a key that cannot write orders | This key can only read. |
| `venue_not_ready` | an action in a state that does not allow it | Not connected to Bitfinex. |
| `venue_paused` | the pause file pauses the venue, or Bitfinex is in maintenance | Trading is paused. You can still cancel orders. |
| `venue_follower` | an action in a follower tab | Open in another tab. Trade there. |
| `unknown_ticket`, `ticket_expired` | `place` without a valid ticket | The price check is too old. Review the order again. |
| `retype_mismatch` | the typed quantity differs | The amounts do not match. |

Words for the refusals of section 4.15

| `VenueRefusal` | Words |
|---|---|
| `unknown_market`, `quote_not_supported`, `symbol_not_allowed` | This market cannot be traded here. |
| `post_only_needs_gtc` | Post only works with good till cancelled. |
| `market_orders_off` | Market orders are off. |
| `invalid_price` | Enter a price. |
| `below_min_qty` | Too small. The least is, then the minimum. |
| `above_max_qty` | Too large. The most is, then the maximum. |
| `no_reference_price` | No live price. Try again in a moment. |
| `outside_price_band` | This price is far from the market. Check it. |
| `over_order_limit` | Over your limit per order. |
| `over_daily_limit` | Over your limit per day. |
| `too_many_open_orders` | Too many open orders. |
| `too_fast` | Too fast. Wait a moment. |
| `insufficient_available` | Not enough balance. |

Other cases

| Case | Behaviour |
|---|---|
| Bitfinex rejects an order (`n` with `ERROR` or `FAILURE`) | The order is `rejected`. Bitfinex's `TEXT` is shown as it is. Known texts include `POSTONLY CANCELED`, `IOC CANCELED`, `FILLORKILL CANCELED` and `INSUFFICIENT BALANCE (U1)`. The code is not used. |
| `{"event":"error"}` with code `10100` after auth | The session treats the socket as lost: `Disconnected`, then the normal retry. |
| Any other `{"event":"error"}` | Shown as a notice with Bitfinex's `msg`. Codes Bitfinex documents include `10000`, `10001`, `10008`, `10020` and `11000`. |
| The socket closes while an order is `sent` | Section 4.13. |
| The worker ends (tab crash or close) | The socket closes with it. The dead man switch decides what happens to open orders. |

### 4.19 The simulator

`niscoa-bfx-sim` is a test double of the authenticated socket. Every automated test of the Bitfinex venue runs against it. No automated test connects to Bitfinex with a key.

Shape

- A sans-I/O core, `SimVenue`: frames in, frames out, time as an argument, randomness from a seed.
- A runner on tokio and axum that serves `ws://127.0.0.1:<port>/ws/2`. Binary: `cargo run -p niscoa-bfx-sim -- --listen 127.0.0.1:8790 --seed 1`.
- Matching uses `MatchingBook` of `niscoa-book`. Liquidity comes from a seeded bot, never from recorded Bitfinex frames. Recorded Bitfinex frames MUST NOT be committed (ARCHITECTURE 1 and 3.6).
- Test keys and secrets are fixtures in the crate. Each has its own `caps` text and user id.

```rust
pub struct SimConfig { pub seed: u64, pub keys: Vec<SimKey>, pub markets: Vec<SimMarket>, pub snapshot_order: Vec<SnapshotKind>,
                       pub faults: Faults, pub limits: SimLimits }
pub struct SimKey { pub api_key: String, pub api_secret: String, pub user_id: u64, pub caps: String, pub paper: bool }
pub struct ConnId(pub u64);
pub struct SimVenue { /* private */ }
impl SimVenue {
    pub fn new(config: SimConfig, now_ms: u64) -> SimVenue;
    pub fn connect(&mut self, now_ms: u64) -> (ConnId, Vec<String>);          // the info frame
    pub fn on_text(&mut self, conn: ConnId, text: &str, now_ms: u64) -> Vec<(ConnId, String)>;
    pub fn on_close(&mut self, conn: ConnId, now_ms: u64) -> Vec<(ConnId, String)>;
    pub fn on_tick(&mut self, now_ms: u64) -> Vec<(ConnId, String)>;
    pub fn inject(&mut self, event: SimEvent, now_ms: u64) -> Vec<(ConnId, String)>;   // maintenance, restart, drop
}
```

What it emulates

| Area | Behaviour |
|---|---|
| Handshake | `{"event":"info","version":2,"serverId":"...","platform":{"status":1}}` on open. `ping` and `pong`. `[0,"hb"]` every 15 s. |
| Auth | Checks the HMAC-SHA384 hex over `authPayload`, that the payload starts with `AUTH`, and that the nonce is above the last one of that key. Replies as the live server does: `status` `"FAILED"` with codes `10100`, `10111`, `10112`, `10113`, `10114`. An input before auth gets `{"event":"error","msg":"auth: invalid","code":10100}`. A second auth on one socket fails. |
| `caps` | Sent as a string. One fixture uses the unquoted form of Bitfinex's sample. |
| Snapshots | `ps`, `ws`, `os`, `bu`, honouring `filter`, in the order of `snapshot_order`. Tests run with several orders. `BALANCE_AVAILABLE` is null until a `calc`. |
| Inputs | `on`, `oc` by id and by `cid` with `cid_date`, `oc_multi` by id, `cid`, `gid` and `all`, `calc`. Each gives `n`, then the order, trade and wallet messages. |
| Orders | Every `EXCHANGE` type. A margin type is rejected. Post-only that would cross ends as `POSTONLY CANCELED`. `protect_selfmatch`. Prices cut to 5 significant digits. Minimum and maximum size. Insufficient balance. `MatchingBook` refuses `Fok` (ARCHITECTURE 3.5), so the simulator emulates `EXCHANGE FOK` itself: it sums the opposite quantity the order could take at its limit, and either sends the order as `Ioc` or cancels it with `FILLORKILL CANCELED` without a trade. |
| Lifecycle | An immediate fill gives `oc` only. `tu` follows `te` after a set delay. A partial fill gives `ou`. Fees in base or quote currency. |
| Dead man switch | On close of a socket whose accepted auth carried `dms: 4`: cancel every order of that user and send `oc` to the user's other sockets. A socket whose auth had no `dms` field, or failed, cancels nothing when it closes. The simulator records every auth frame it receives, for the tests of section 11.2. |
| Limits | 5 connections per 15 s per key, then refusal for 15 s. 15 connections per 5 minutes per key. An order cap per 5 minutes. |
| Platform | `inject` sends `20051`, `20060`, `20061` and `platform.status` 0. |
| Faults | Drop the socket in the middle of an order, with the order accepted or not, by seed. Drop the socket right after an order fills, before its `te` and `oc` are sent. Flapping: drop every socket a set time after it authenticates. Duplicate a frame. Delay the `n`. An `ERROR` with unknown text. Extra fields at the end of every array. Numbers in exponent form. |
| Accounts | A key may be a paper key or a live key (`SimKey.paper`). A live key's `ws` holds a currency without `TEST`. Orders resting on the user's account from another source can be set up by `inject`, to stand for orders placed at bitfinex.com. |

Fidelity

- Every committed fixture is written by hand in Bitfinex's wire format, with made-up ids, amounts and times. Until the owner's check has run, each is taken from Bitfinex's documentation and is marked `doc-derived`.
- The owner's check (section 11.4) produces a redacted recording. It stays in the git-ignored folder `captures/bitfinex/` at the repository root, on the owner's machine, and is never committed (ARCHITECTURE 1 and 3.6). An ignored test of `niscoa-venue-bitfinex`, run with `cargo test -p niscoa-venue-bitfinex -- --ignored replay`, replays it through the client decoder and runs the same script against the simulator, which is a dev-dependency of that test. It compares message types, the order of events, array lengths and status texts, never values.
- The owner reports the differences as text. Each is fixed by a new hand-written fixture with made-up values and a change to the simulator. Such a fixture is marked `observed`.
- Fuzzing and fault tests run against the simulator only. Bitfinex's API terms forbid vulnerability and penetration testing of its API.

### 4.20 Bitfinex terms that shape the design

| Term | Consequence |
|---|---|
| API terms 1.1: API keys are not shared with a third party without consent | The key never leaves the user's device. Whether Bitfinex sees a client-side application served by a website as sharing is open. Owner decision 1. |
| API terms 2.1(v): no application that replaces the essential user experience of the service | Open, same decision. The owner writes to Bitfinex and describes the design before the live gate (section 13). |
| API terms 2.5: no vulnerability or penetration testing of the API | Section 4.19. |
| API terms 1.5 and 1.7: Bitfinex sets limits and can suspend access | The venue can stop working without notice. The page then shows Bitfinex's message. |
| Terms of service: no service to prohibited persons, which include United States persons, Canadian persons and others | The notice of section 10.1 states it. Niscoa has no accounts and cannot check where a user lives. The app MUST NOT suggest a VPN or a proxy. |
| Terms of service 17.17: instructions sent with a user's credentials bind the user, also after an error or a fault | A wrong order caused by a Niscoa bug is the user's loss. Sections 9.5 and 10.1 say so. |

## 5. Wallet connection

### 5.1 Standards

Niscoa talks to outside wallets through open standards only. It has no code for any single wallet.

| Family | How a wallet is found | How it is called | Dependency |
|---|---|---|---|
| Ethereum and compatible chains | EIP-6963: the app listens for `eip6963:announceProvider` and dispatches `eip6963:requestProvider`. Fallback: `window.ethereum`, for a wallet that only injects there. | EIP-1193: one method, `request({ method, params })`, and the events `accountsChanged` and `chainChanged` | none. The types are written in `connect/evm.ts`. |
| Solana | Wallet Standard: the app listens for `wallet-standard:register-wallet` and dispatches `wallet-standard:app-ready` | Wallet Standard features: `standard:connect`, `standard:events`, `solana:signMessage`, `solana:signAndSendTransaction`, `solana:signTransaction` | the three packages of section 3.5 |
| Bitcoin, for links only | `window.wbip_providers`, `window.btc_providers`, `window.unisat`, `window.LeatherProvider` | one message signature (PROTOCOL 9.4), through `WalletGate.linkSignBitcoin` | none |

- Bitcoin wallets are used for wallet links only. This design has no Bitcoin trading.
- A hardware wallet is reached through the browser wallet that manages it. The app does not load a hardware vendor's library.

### 5.2 Wallets

Any wallet that follows a standard of section 5.1 connects. The table says what is known about the wallets the owner named and about open-source wallets. "Open source" means a public repository under an OSI licence that holds the wallet itself.

| Wallet | Source | Families | How it reaches Niscoa | Status |
|---|---|---|---|---|
| MetaMask | source available under a non-commercial licence. Not open source. | Ethereum | EIP-6963, documented by MetaMask | Solana through Wallet Standard without MetaMask's own package: open |
| Phantom | closed | Ethereum, Solana | EIP-6963 and Wallet Standard, documented by Phantom | |
| Solflare | closed | Solana | Wallet Standard. Phone: in-app browser link. | Open: no Solflare page states Wallet Standard support. A third party's documentation does. |
| Coinbase Wallet | closed. The SDKs and the smart wallet contracts are open. | Ethereum. Solana: open. | extension: EIP-6963 or `window.ethereum`. Phone: in-app browser link. | Coinbase renamed the app "Base App" in July 2025 and back to "Coinbase Wallet" in September 2026. A secondary source (The Block, https://www.theblock.co/post/414115/) reports that the classic Coinbase Wallet closed on 15 August 2026. Coinbase's own help page on the closure refused automated reads, so this is not confirmed. Open: which Coinbase app and extension exist today, whether the extension is still maintained under that name, its EIP-6963 support, and whether the extension and the current app sign as an ordinary account by default (open item 30). Smart wallet: section 5.7. |
| Backpack | closed. Its former public repository is gone. | Solana | Wallet Standard | Named as a Wallet Standard wallet by Coinbase's developer documentation. Its current licence: open. |
| Rabby | open, MIT | Ethereum | EIP-6963 or the fallback | Open: EIP-6963 support not confirmed from a primary page |
| Brave Wallet | open, MPL-2.0 | Ethereum, Solana | EIP-6963 or the fallback. Wallet Standard. | same |
| Taho | open, GPL-3.0 | Ethereum | EIP-6963 or the fallback | same |
| Rainbow | open, GPL-3.0 | Ethereum | EIP-6963 or the fallback | same |
| Zerion | open, GPL-3.0 | Ethereum | EIP-6963 or the fallback | same |
| Enkrypt | open, MIT | Ethereum, Solana, Bitcoin | EIP-6963 or the fallback | same. Wallet Standard and Bitcoin message signing: open. |
| Uniswap Extension | open, GPL-3.0 | Ethereum | EIP-6963 or the fallback | same |
| Ambire, Safe | open, GPL-3.0 | Ethereum | as above | Contract wallets. They cannot link (PROTOCOL 9.7) and cannot use the CoW route (section 6.9). |
| Leather | open, MIT | Bitcoin | provider lookup | links only |
| UniSat | open, MIT | Bitcoin | `window.unisat` | links only |
| Sparrow | open, Apache-2.0 | Bitcoin, desktop | the user pastes a signature | links only |

Rules

- The connect panel never shows this list. It shows only the wallets found in the user's browser, each with the name and icon the wallet itself gives.
- A wallet's name appears in Niscoa's own text, for example on a help page, only after a person has checked that wallet on a test network (section 11.5). The landing page's existing list of wallets for links is outside this rule.
- Niscoa ships no wallet logo, links to no extension store and marks no wallet as recommended.
- Niscoa does not call a wallet open source unless it is in the "open" rows above.

### 5.3 Detection and connection

Detection

1. `WalletHub.start()` runs when the connect panel is first opened, not at page load. It registers the listeners of section 5.1, dispatches the two request events, and reads `window.ethereum` and the Bitcoin globals once.
2. Each announced provider becomes a `DetectedWallet`. Wallets with exactly the same name on several families become one row.
3. Two EIP-6963 announcements with the same `uuid`, or two different providers with the same name, set `duplicate` on both. The panel then shows the line "Two wallets use this name. Check which one you trust."
4. `rdns` is self-declared. The panel shows it in a details view. No code branches on it.
5. An icon is shown only as `<img src="data:...">` at 20 px. It is never inserted as markup. An icon that is not a `data:` URI of type PNG, SVG, WebP or GIF is dropped.

Connection

1. The user presses Connect and picks a row. When the wallet covers both families and the screen needs one, the screen's family is used.
2. Ethereum: `eth_requestAccounts`, then `eth_chainId`. Solana: `standard:connect`, then the first account whose `chains` include the wanted chain.
3. The hub subscribes to account and chain changes. A change during a swap flow aborts the flow (section 6.10).
4. When the wallet's chain is not the one the screen needs, the state is `wrong_network`. Ethereum: the panel offers `wallet_switchEthereumChain`. When the wallet refuses, the panel says which network to choose in the wallet.
5. Disconnect drops the provider reference and the account. Where the wallet offers `standard:disconnect` it is called.

- There is no automatic connection. After a page load no wallet is connected and none is asked for accounts until the user presses Connect.
- The app MUST NOT call `eth_sign`. It calls `personal_sign`, `solana:signMessage` and a Bitcoin provider's `signMessage` only for a link statement (ARCHITECTURE 5.5), through `WalletGate.linkSignEvm`, `WalletGate.linkSignSolana` and `WalletGate.linkSignBitcoin` (section 6.8). Every signing or sending call of an outside wallet is made in the gate module.

Words

| Element | Text |
|---|---|
| Button | Connect |
| Nothing found | No wallet found in this browser. |
| Phone choice | Open in wallet app |
| Link page choice | Paste a signature |
| Connected | the short address, the network name, and Disconnect |
| Wrong network | Wrong network. Switch to, then the network name. |
| Wallet refused | Cancelled in your wallet. |
| Duplicate | Two wallets use this name. Check which one you trust. |

### 5.4 TypeScript interface

```ts
type ChainFamily = "evm" | "solana" | "bitcoin";
type WalletSource = "eip6963" | "window_ethereum" | "wallet_standard" | "wbip004" | "window_unisat" | "window_leather";

interface DetectedWallet {
  id: string;
  name: string;
  icon: string | null;
  rdns: string | null;
  families: ChainFamily[];
  sources: WalletSource[];
  duplicate: boolean;
}

interface ConnectedAccount {
  walletId: string;
  family: ChainFamily;
  address: string;
  chain: string;
}

type ConnectState = "none" | "connecting" | "connected" | "wrong_network";

interface WalletHub {
  start(): void;
  wallets(): DetectedWallet[];
  subscribe(listener: () => void): () => void;
  state(): ConnectState;
  account(): ConnectedAccount | null;
  connect(walletId: string, family: ChainFamily): Promise<ConnectedAccount>;
  switchChain(chain: string): Promise<void>;
  disconnect(): Promise<void>;
}
```

- `DetectedWallet.id` is unique within one page load. `name`, `icon` and `rdns` are untrusted text from the wallet.
- `ConnectedAccount.chain` is `eip155:` and the chain id in decimal, or one of `solana:mainnet`, `solana:devnet`, `solana:testnet`, `solana:localnet`.
- `ConnectedAccount.address` is the checksummed EIP-55 form for Ethereum and base58 for Solana. The guard parses it again and refuses an address it cannot parse.
- Errors: a wallet's refusal (EIP-1193 code 4001) becomes `wallet_rejected`. An unsupported method (4200) becomes `wallet_unsupported`. Anything else becomes `wallet_error` with the wallet's own message.

### 5.5 What is kept

| Data | Where | Notes |
|---|---|---|
| provider objects, the connected account, the chain | page memory | gone after a reload |
| the last wallet used | `localStorage`, key `niscoa.wallet.last.v1`, value `{ family, key }` where `key` is the `rdns` or the Wallet Standard name | used only to list that wallet first. No address is stored. |
| a wallet's signature over a link statement | page memory until the link transaction is built | PROTOCOL 9 |
| the phrase or private key of an outside wallet | never requested, never held | PROTOCOL 9.6 |

### 5.6 Phones

A phone browser has no extension. The wallet's own in-app browser injects the provider, and the same detection code then runs unchanged.

| Wallet app | Link that opens a page in its in-app browser |
|---|---|
| MetaMask | `https://link.metamask.io/dapp/{dappUrl}` |
| Coinbase Wallet | `https://go.cb-w.com/dapp?cb_url=<percent-encoded url>` |
| Phantom | `https://phantom.com/ul/browse/<url>?ref=<ref>` |
| Solflare | `https://solflare.com/ul/v1/browse/<url>?ref=<ref>` |

- "Open in wallet app" lists these four as text links. The URL passed is the app's own address and nothing else.
- Open: that each in-app browser announces through the same standard. A person checks each on a test network.
- Later: Solana Mobile Wallet Adapter for Chrome on Android, as a separately loaded part. It is not available on iOS.

### 5.7 Solflare and Coinbase

Solflare

- Supported through the Wallet Standard with no Solflare code. On phones, through the in-app browser link.
- It is closed source. Niscoa does not describe it as open source.

Coinbase

- The Coinbase Wallet extension and app, used with an ordinary account, connect by injection like any other wallet. Nothing Coinbase-specific is built. No Coinbase SDK is loaded.
- Coinbase's own guide says its wallet signatures carry the ERC-6492 wrapper of a contract account. Such a signature is refused by the guard (`contract_account`, section 6.9) and by a link (PROTOCOL 9.4). Whether the extension and the current app produce an ordinary 65-byte signature by default is open. The human check of section 11.5 settles it.
- The Coinbase smart wallet (passkey account) needs Coinbase's `@base-org/account` package, measured at about 327 kB gzip plus a 1 MB WebAssembly file. Its signatures are contract signatures bound to one chain. It is not in the first release. It can be added later as a part that loads only on the connect screen. It can then trade and cannot link.
- On Solana, Coinbase's Wallet Standard package serves its embedded wallets, which need a Coinbase developer project held by the owner. It is not used. If a Coinbase wallet registers itself through the Wallet Standard it appears by itself.

### 5.8 Not used

| Thing | Reason |
|---|---|
| WalletConnect and Reown packages | From version 2.21.9 the licence is not open source. Use requires Reown's relay and a project id from an owner account. It conflicts with R1 and R2. The licence (section 3) and Reown's Starter plan page set a free limit of 500 monthly active wallets or 2.5 million calls. A Reown blog post of 25 June 2026 says wallet connections stay free. Whether the cap applies to a project that only connects wallets is open (open item 40). The reasons above exclude Reown either way. |
| MetaMask, Phantom, Solflare and Coinbase SDKs | Not needed with the standards. MetaMask's SDK licence is non-commercial. |
| wagmi, RainbowKit, ConnectKit, web3-onboard, the Solana wallet adapter | They bring large dependency trees for what a few hundred lines do. |
| Hardware vendor libraries | Section 5.1. A vendor's connector library has been the path of a supply-chain attack. |

## 6. Swaps from an Ethereum wallet

### 6.1 Chains and the registry

`src/lib/registry/chains.evm.json` is the only source of chains, contract addresses, endpoints and tokens. The guard parses it, checks its shape and refuses a chain that is not in it.

```json
{
  "v": 1,
  "chains": [
    {
      "chainId": 1,
      "name": "Ethereum",
      "class": "mainnet",
      "native": "ETH",
      "rpc": ["https://ethereum-rpc.publicnode.com", "https://eth.drpc.org"],
      "maxHeadGap": 2,
      "permit2": "0x000000000022D473030F116dDEE9F6B43aC78BA3",
      "cow": {
        "network": "mainnet",
        "settlement": "0x9008D19f58AAbD9eD0D60971565AA8510560ab41",
        "vaultRelayer": "0xC92E8bdf79f0507f65a392b0ab4667716BFE0110"
      },
      "uniswap": {
        "universalRouter": "0x66a9893cc07d91d95644aedd05d03f95e1dba8af",
        "quoterV2": "0x61fFE014bA17989E743c5F6cB21bF9697530B21e",
        "factoryV3": "0x1F98431c8aD98523631AE4a59f267346ea31F984",
        "wrappedNative": "0x0000000000000000000000000000000000000000",
        "feeTiers": [],
        "routerLayout": "placeholder"
      },
      "tokens": [
        { "symbol": "USDC", "address": "0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48", "decimals": 6, "usd": true }
      ]
    }
  ]
}
```

In this example `wrappedNative`, `feeTiers`, `routerLayout` and `decimals` are placeholders that show the format. Real values are added by a reviewed change from the primary source (section 14). `routerLayout` names the command input layouts of the router version at that address (section 6.9). `maxHeadGap` is the rule 2 limit of section 6.3.

Chains

| Chain | Id | Class | CoW network name | Universal Router | Public endpoints | Circle USDC | Stage |
|---|---|---|---|---|---|---|---|
| Ethereum | 1 | `mainnet` | `mainnet` | `0x66a9893cc07d91d95644aedd05d03f95e1dba8af` | `ethereum-rpc.publicnode.com`, `eth.drpc.org` | `0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48` | first real chain |
| Base | 8453 | `mainnet` | `base` | `0x6ff5693b99212da76ad316178a184ab56d299b43` | `mainnet.base.org`, `base-rpc.publicnode.com` | `0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913` | second |
| Arbitrum One | 42161 | `mainnet` | `arbitrum_one` | `0xa51afafe0263b40edaef0df8781ea9aa03e381a3` | `arb1.arbitrum.io/rpc`, `arbitrum-one-rpc.publicnode.com` | `0xaf88d065e77c8cC2239327C5EDb3A432268e5831` | later |
| Sepolia | 11155111 | `testnet` | `sepolia` | `0x3A9D48AB9751398BbFa63ad67599Bb04e4BdF98b` | `ethereum-sepolia-rpc.publicnode.com` | `0x1c7D4B196Cb0C7B01d743Fbc6116a902379C7238` | test network |
| local fork | 31337 | `local` | none | that of the forked chain | `127.0.0.1` | that of the forked chain | test builds only |

- Permit2 is `0x000000000022D473030F116dDEE9F6B43aC78BA3` on every chain of the table.
- The CoW settlement contract `0x9008D19f58AAbD9eD0D60971565AA8510560ab41` and vault relayer `0xC92E8bdf79f0507f65a392b0ab4667716BFE0110` are confirmed for the CoW protocol in general. Open: confirm both per chain from CoW's deployment list before a chain is enabled.
- Open: the Uniswap v3 `QuoterV2` and factory addresses for Base, Arbitrum and Sepolia, the wrapped native token of every chain, the v3 fee tiers, and which of the listed Universal Router versions is current. Each is taken from Uniswap's deployment pages and proven on a fork before use.
- Uniswap's own notes say fee-on-transfer and rebasing tokens do not work on v3.
- The public endpoints promise nothing. Base states that its public endpoint is not suitable for production apps. The app says so on the setup page (section 10.4).

### 6.2 Routes

| Route | Used for | What the wallet is asked for | Others in the path |
|---|---|---|---|
| `cow` | selling an ERC-20 token | an approval transaction when the allowance is too low, then one EIP-712 order signature. The order itself costs no network fee. | the CoW API, keyless, and CoW's solvers |
| `uniswap_v3` | selling the native coin. The fallback when CoW gives no quote. The reference price of every swap. | for an ERC-20 sale: an approval transaction and a Permit2 signature. Then one transaction to the Universal Router. | none beyond the chain |

CoW API facts

| Item | Value |
|---|---|
| Base URL | `https://api.cow.fi/{network}/api/v1`, with the network name of section 6.1 |
| Quote | `POST /quote` with `sellToken`, `buyToken`, `from`, `kind`, `sellAmountBeforeFee`. The answer holds `sellAmount`, `buyAmount`, `feeAmount`, `validTo`, `appData`, `signingScheme`, `verified`, `protocolFeeBps`. |
| Order | `POST /orders` with the signed order. The answer is the order id. |
| Limits, per IP address | quotes: 1 per second and about 500 per hour. Other calls: 5 per second. Over the limit: HTTP 429 with `Retry-After`. |
| Key | none. The API answers browser requests from any origin. |

- The app asks for at most one quote every 2 000 ms and never polls for quotes. It obeys `Retry-After`.
- A quote is fetched again when the review step opens and again before each wallet prompt when it is older than 10 000 ms (proposal).
- Native coin sales do not use the CoW route. Open: CoW's separate flow for them was not confirmed.
- Open: the CoW routes for reading an order's status and for cancelling an order, and how the app-data document is sent with an order. They are taken from CoW's API reference and recorded as fixtures before the route is built.

Not in the first release: Velora and KyberSwap as extra quotes (section 13.3). Never the default: routers that need a key held by the owner, and routers whose contracts an owner can change at will.

### 6.3 Reading the chain

Sources: the wallet's own provider for the chain it is on, and the public endpoints of the registry.

1. A read that a signature depends on is a guarded read: a balance, an allowance, a Permit2 nonce, a token's decimals, a quoter result, a simulation.
2. A guarded read is made on two sources at one block. The block is chosen once per quote, and every guarded read and both simulations of that quote use it.
   1. The flow reads `eth_blockNumber` from both sources. The two heights MUST differ by at most `maxHeadGap` blocks of the chain's registry entry (proposal: 2 on every chain). The chosen block is the lower height.
   2. The flow reads that block with `eth_getBlockByNumber` from both sources. The two `hash` values MUST be equal and the two `timestamp` values MUST be equal. The timestamp MUST be within 60 s (proposal) of the device clock.
   3. The flow passes the chosen number as the block of every guarded call on both sources. The two answers MUST be equal.
   4. When a step fails, the flow starts again from step 1 once, and then stops with `sources_disagree`.
   5. A receipt of one of the flow's own transactions ends the block of the quote. The next guarded read or simulation runs at a new block, chosen by steps 1 to 4 with one more condition: the block MUST NOT be lower than the block number of that receipt. This floor is `pick_block`'s `not_before` and holds for every later block of the flow. When a head is still below the floor, the flow waits one polling interval (rule 8) before it starts again. When step 4 gives up after a receipt, the flow returns to `reviewing` instead of stopping. When the quote is older than 10 000 ms at that point, the flow returns to `reviewing` as section 6.10 says.
   The guard functions `pick_block` and `check_block` (section 6.8) make these decisions. One lying source can then move the block by at most `maxHeadGap` blocks, and cannot choose a block older than 60 s.
3. Two sources are two different entries of: the wallet's provider, the first endpoint, the second endpoint. At least one MUST be a registry endpoint.
4. Simulation uses `eth_simulateV1` with `traceTransfers` set. It was seen to answer on `ethereum-rpc.publicnode.com`, `eth.drpc.org` and `mainnet.base.org`. Open: a second simulation source for Base, and whether wallets pass this method through their providers. A chain without two simulation sources is not enabled for real money.
5. A chain of class `testnet` or `local` MAY use one source for guarded reads and for simulation. Sepolia has one registry endpoint. A local fork has one by nature. The flow then skips the comparisons of rule 2 and passes the one simulation answer as both inputs of `check_simulation`. The floor of rule 2 step 5 still applies. The 60 s rule of rule 2 does not apply: a fork at a pinned block has an old timestamp. None of this applies to a chain of class `mainnet`. The page holds this rule, and the test of section 11.3 checks it.
6. Other reads (receipts, status) use one source and fail over to the next.
7. Sending always goes through the wallet. Niscoa never broadcasts a transaction itself.
8. Receipts are polled every 4 000 ms (proposal). Public endpoints on some chains have no WebSocket.
9. Endpoint lists are data. An endpoint that fails three calls in a row is skipped for 60 000 ms (proposal).
10. The first release has no field for a user's own endpoint. The Content-Security-Policy names every host the page may reach (section 9.2).

### 6.4 Tokens and amounts

- A token is the pair of chain id and contract address. Nothing is ever resolved by symbol or name.
- The first release offers the pinned tokens of the registry only. They are changed by reviewed pull request. A user cannot paste an address.
- One side of every swap MUST be a token marked `usd` in the registry. This gives every swap a value in US dollars for the limits of section 6.12 without a price feed.
- Bridged versions of a stablecoin are different tokens with their own entries and their own names.
- Before the first quote of a session the flow reads `decimals()` on chain as a guarded read. A value that differs from the registry refuses the token with `token_mismatch`.
- Amounts are 256-bit unsigned integers in the guard. The page holds them as decimal strings. No float touches an amount.
- A token that keeps a part of each transfer is found by the simulation check (section 6.9) and refused.
- Some tokens refuse a new allowance while an old one is not zero. The approval plan handles this (section 6.7).

### 6.5 Quote, reference and minimum

For a swap of `amount_in`:

1. Route quote: the CoW quote, or for the `uniswap_v3` route the quoter result.
2. Reference: the Uniswap v3 quoter result for the same input, as a guarded read. The quoter is tried on the direct pool of each fee tier and on the two-pool path through the wrapped native token. The best output is the reference `reference_out`.
3. Small reference: the same quoter path with one thousandth of `amount_in`, for the price impact.
4. The guard computes the floor.

```
floor_ref = reference_out * (10 000 - max_divergence_bps) / 10 000        max_divergence_bps = 100 (proposal)
refuse with quote_below_reference when quote_out < floor_ref
min_out   = quote_out * (10 000 - slippage_bps) / 10 000                   rounded down
```

- The minimum is never taken from a router's own answer alone. A router that lies about the price is caught by the reference.
- A pair with no Uniswap v3 path has no reference and is not offered.
- For the `uniswap_v3` route the quote and the reference are the same number, read on two sources.
- Price impact in basis points is `10 000 - (quote_out * small_in * 10 000) / (small_out * amount_in)`, floored at 0.

### 6.6 What is shown before the wallet opens

The review step shows, from the guard's `StepSummary` only:

- the badge, the chain name and the user's short address
- You pay: amount and token
- You get at least: `min_out` and token
- the route name: CoW or Uniswap
- the price impact and the slippage setting
- for CoW: "Open until", then the time of `validTo`
- for Uniswap: the estimated network fee, marked as an estimate
- every wallet prompt that will follow, in order, for example "1. Approve 250 USDC. 2. Sign the order."

Words: the app never says "best price". It never ranks routes by words. When several quotes are shown (later stage), they are ordered by the amount received after fees.

### 6.7 Approvals

| Rule | Detail |
|---|---|
| Exact amount | Every approval is for `amount_in` and nothing more. Unlimited approval does not exist in the app. |
| Pinned spender | CoW route: the vault relayer of the chain. Uniswap route: Permit2. No other spender is ever approved. |
| Zero first | When an allowance exists that is not zero and is below `amount_in`, the plan is `approve(spender, 0)`, then `approve(spender, amount_in)`. The second is simulated at a block no lower than the first one's receipt (section 6.3 rule 2 step 5). |
| Permit2 message | `PermitSingle` with `token` = the sold token, `amount` = `amount_in`, `spender` = the pinned Universal Router, `expiration` = now + 1 800 s, `sigDeadline` = now + 600 s (both proposals). The nonce is a guarded read from Permit2. |
| Never requested | `eth_sign`, `personal_sign` of a hash, `setApprovalForAll`, Permit2 `PermitBatch`, an EIP-2612 permit, an EIP-7702 authorization |
| After a failed or expired swap | The page shows the allowance that is left and a button "Remove approval", which sends `approve(spender, 0)` through the same guard. |
| Allowances view | `/app/venues/wallet` lists the allowances of the pinned tokens to the pinned spenders, each with "Remove approval". |

Open: the Permit2 functions that revoke an allowance inside Permit2. Until confirmed, removal acts on the token's own allowance to Permit2.

### 6.8 The guard and the gate

The guard builds every request a wallet will see, and checks it. The gate is the only code that hands a request to a wallet.

```rust
pub struct Address20(pub [u8; 20]);
pub struct U256(/* 256-bit unsigned integer */);

pub enum Asset { Native, Erc20(Address20) }
pub enum EvmRoute { Cow, UniswapV3 }

pub struct SwapIntent {
    pub chain_id: u64,
    pub user: Address20,
    pub sell: Asset,
    pub buy: Asset,
    pub amount_in: U256,
    pub min_out: U256,
    pub valid_for_s: u64,           // at most 1 800 (proposal)
    pub route: EvmRoute,
}

pub struct Registry { /* chains.evm.json, parsed and checked */ }
impl Registry {
    pub fn parse(json: &str) -> Result<Registry, GuardError>;
}

pub enum StepKind { ApproveReset, Approve, SignPermit2, SignCowOrder, SendSwap }

pub enum EvmRequest {
    SendTransaction { chain_id: u64, from: Address20, to: Address20, value: U256, data: Vec<u8> },
    SignTypedDataV4 { chain_id: u64, from: Address20, json: String },
}

pub struct Step { pub kind: StepKind, pub request: EvmRequest, pub request_hash: [u8; 32], pub summary: StepSummary }

pub enum Verdict { Allow(Step), Deny(Vec<DenyReason>) }

pub struct V3Path { pub tokens: Vec<Address20>, pub fees: Vec<u32> }

pub struct PermitSingle { pub token: Address20, pub amount: U256, pub expiration: u64, pub nonce: u64,
                          pub spender: Address20, pub sig_deadline: U256 }
pub struct SignedPermit { pub permit: PermitSingle, pub signature: [u8; 65] }   // the output of check_signature

pub struct BlockRef { pub number: u64, pub hash: [u8; 32], pub timestamp: u64 }

pub fn min_out(quote_out: U256, reference_out: U256, slippage_bps: u32, max_divergence_bps: u32) -> Result<U256, DenyReason>;
pub fn price_impact_bps(amount_in: U256, quote_out: U256, small_in: U256, small_out: U256) -> u32;

pub fn pick_block(chain_id: u64, head_a: u64, head_b: u64, not_before: u64,      // 0 before any receipt of the flow
                  registry: &Registry) -> Result<u64, DenyReason>;            // lower head below not_before: sources_disagree
pub fn check_block(chain_id: u64, number: u64, block_a_json: &str, block_b_json: &str, now_s: u64,
                   registry: &Registry) -> Result<BlockRef, DenyReason>;

pub fn build_approvals(intent: &SwapIntent, allowance: U256, registry: &Registry) -> Vec<Verdict>;      // none, one or two steps
pub fn build_permit2(intent: &SwapIntent, permit2_nonce: u64, now_s: u64, registry: &Registry) -> Verdict;
pub fn build_cow_order(intent: &SwapIntent, quote_json: &str, now_s: u64, registry: &Registry) -> Verdict;
pub fn build_uniswap_swap(intent: &SwapIntent, path: &V3Path, permit: Option<&SignedPermit>, now_s: u64, registry: &Registry) -> Verdict;

pub fn check(intent: &SwapIntent, kind: StepKind, request: &EvmRequest, permit: Option<&SignedPermit>,
             registry: &Registry, now_s: u64) -> Verdict;
pub fn check_simulation(intent: &SwapIntent, step: &Step, allowance_before: U256, block: &BlockRef,
                        sim_a_json: &str, sim_b_json: &str, registry: &Registry) -> Result<(), Vec<DenyReason>>;
pub fn check_signature(step: &Step, signature: &[u8]) -> Result<[u8; 65], DenyReason>;   // returns the normalized signature
pub fn cow_order_body(step: &Step, signature: &[u8; 65]) -> Result<String, GuardError>;
pub fn request_hash(request: &EvmRequest) -> [u8; 32];
```

Rules

1. Every `build_` function passes its own result through `check` before it returns. A build that fails its own check returns `Deny`.
2. `check` works on the request alone, plus the signed permit for a `send_swap` that sells an ERC-20. It is the function the tests attack with altered requests (section 11.2). `permit` MUST be `Some` for that step and `None` for every other step. Otherwise the result is `permit_mismatch`.
3. `request_hash` is Keccak-256 of the ASCII tag `NISCOA-WREQ-V1` followed by: for a transaction, `chain_id` as 8 bytes big-endian, `from`, `to`, `value` as 32 bytes, the data length as 4 bytes, the data. For typed data: `chain_id`, `from`, the UTF-8 bytes of `json`.
4. The page passes the guard's `request` to the wallet without change. The page never builds or edits a request.
5. The gate accepts only a `Step` object that the guard returned in this page load. Before it calls the wallet it computes `request_hash` again through the guard, compares it with `Step.request_hash`, and checks that the wallet's account equals `from`. Immediately before the call it reads `eth_chainId` again and stops with `wrong_chain` when it differs from `chain_id`. For `eth_sendTransaction` it MUST put `chainId`, as a hex quantity, in the transaction object, so that a wallet that has switched chain in the meantime refuses the transaction rather than sending it on another chain.
6. Source checks in CI, each with a test that plants a violation:
   - The text `eth_sendTransaction`, `eth_signTypedData_v4`, `wallet_sendCalls` or `personal_sign` appears in no file of `web/src` other than `src/lib/swap/gate.ts`.
   - The word `eth_sign` appears in no file of `web/src`. The match is on the whole word, so `eth_signTypedData_v4` does not match.
   - A lint rule allows reading Wallet Standard feature metadata anywhere (feature names, `chains`, `supportedTransactionVersions`). Outside `gate.ts` it forbids reading the members `signAndSendTransaction`, `signTransaction`, `signAllTransactions`, `signAndSendAllTransactions`, `signMessage` and `signIn` of any object, and forbids importing anything but types from `@solana/wallet-standard-features`. This covers a Bitcoin provider's `signMessage` member too.
   - The string literal `signMessage`, as a whole literal, appears in no file of `web/src` other than `gate.ts`. It catches `request("signMessage", ...)` on a Bitcoin provider. `solana:signMessage` is another literal and does not match. So `connect/bitcoin.ts` does not test a provider's `methods` list for this name. A provider without the method fails at the call, and the link page offers "Paste a signature".
   - These checks catch mistakes, not a determined author. Review covers the rest (section 9.4).
7. A `Deny` cannot be overridden from the interface. The page shows its reasons.

```ts
type StepKind = "approve_reset" | "approve" | "sign_permit2" | "sign_cow_order" | "send_swap";

type EvmRequest =
  | { type: "send_transaction"; chainId: number; from: string; to: string; value: string; data: Hex }
  | { type: "sign_typed_data_v4"; chainId: number; from: string; json: string };

interface StepSummary {
  title: string;
  pay: { token: string; amount: string } | null;
  getAtLeast: { token: string; amount: string } | null;
  spender: string | null;
  validUntilS: number | null;
}

interface GuardStep { kind: StepKind; request: EvmRequest; requestHash: Hex; summary: StepSummary }

type GuardVerdict = { type: "allow"; step: GuardStep } | { type: "deny"; reasons: DenyReason[] };

interface WalletGate {
  evmSend(step: GuardStep): Promise<Hex>;
  evmSignTypedData(step: GuardStep): Promise<Hex>;
  solanaSignAndSend(step: SolanaStep): Promise<string>;
  linkSignEvm(statement: string): Promise<Hex>;          // personal_sign of a link statement (PROTOCOL 9)
  linkSignSolana(statement: string): Promise<Hex>;       // solana:signMessage of a link statement
  linkSignBitcoin(statement: string): Promise<string>;   // BIP-322 simple signature of a link statement, as the
                                                         // base64 text the wallet returns (PROTOCOL 9.4)
}
```

- `linkSignEvm`, `linkSignSolana` and `linkSignBitcoin` take the rendered statement of PROTOCOL 9.3 from the link page and nothing else. They are in the gate so that every signing call of an outside wallet is in one module.
- `linkSignBitcoin` calls the `signMessage` method of the Bitcoin provider that the hub connected, in the form that provider's source of section 5.1 takes: a WBIP004 provider, `window.unisat` or `window.LeatherProvider`, always asking for the BIP-322 simple variant for the connected P2WPKH address. The global names come from the wallets' own documentation and are not checked against today's extensions. The human check of section 11.5, row 4, confirms them for each Bitcoin wallet before it is named. Turning the base64 text into the bytes of a link stays in the wallet layer (PROTOCOL 9.4). A pasted signature (Sparrow) needs no call.

`value` and the amounts in `StepSummary` are decimal strings of digits. `StepSummary.title` is fixed text chosen by the guard from the step kind.

### 6.9 Checks

| Step | The guard allows it only when all of this holds |
|---|---|
| `approve_reset`, `approve` | `to` is the sold token of the intent. The call is `approve(spender, amount)`. The spender is the pinned vault relayer (CoW route) or Permit2 (Uniswap route) of the chain. The amount is 0 for a reset and exactly `amount_in` otherwise. `value` is 0. |
| `sign_permit2` | EIP-712 domain: name `Permit2`, the chain id of the intent, verifying contract = Permit2. Primary type `PermitSingle`. `token` = the sold token. `amount` = `amount_in`. `spender` = the pinned Universal Router. `expiration` and `sigDeadline` within the limits of section 6.7. |
| `sign_cow_order` | EIP-712 domain: name `Gnosis Protocol`, version `v2`, the chain id of the intent, verifying contract = the pinned settlement contract. Type `Order` with exactly the twelve fields of the CoW contract. `sellToken` and `buyToken` equal the intent. `receiver` is zero or the user. `sellAmount + feeAmount` is at most `amount_in`. `buyAmount` is at least `min_out`. `validTo` is in the future and at most now + `valid_for_s`. `kind` is `sell`. `partiallyFillable` is false. Both balance fields are `erc20`. `appData` is the hash of the app-data document that the guard itself wrote, which has no hooks and no partner fee. |
| `send_swap` | `to` is the pinned Universal Router. The call is `execute(commands, inputs, deadline)` with `deadline` at most now + `valid_for_s`. `commands` and `inputs` match one row of the template table below exactly. `value` is the value of that row. |
| signature of an order or permit | `check_signature` takes a 65-byte signature `r`, `s`, `v`. A `v` of 0 or 1 is read as 27 or 28. A high `s` is replaced by `n - s` and `v` is swapped between 27 and 28, as PROTOCOL 9.4 rule 2 does. The signer is then recovered over the EIP-712 hash and MUST be the user (`signer_mismatch`). `r` outside 1 to `n - 1`, `s` of 0 or not below `n`, or another `v` is `malformed_signature`. Any other length, an ERC-6492 wrapper included, is `contract_account`: a contract wallet cannot use a signing step in the first release. The function returns the normalized signature. Only that form is used after this point, in the order body and in `PERMIT2_PERMIT`. |
| simulation of any transaction step | Both `eth_simulateV1` calls name the block chosen by rule 2 of section 6.3. Every call of the step reports success. Transfers: for `send_swap`, the only transfers that touch the user are `amount_in` of the sold asset going out and at least `min_out` of the bought asset coming in. For an approval step, no transfer touches the user. Approval events: exactly the expected ones of the table below appear, and no other approval event names the user as owner (`unexpected_approval`). The two answers agree, as defined below. |

Templates for `send_swap`. `M` is the sentinel `MSG_SENDER` (`address(1)`) and `T` is `ADDRESS_THIS` (`address(2)`). The command bytes are those of the router's `Commands.sol`: `V3_SWAP_EXACT_IN` `0x00`, `PERMIT2_PERMIT` `0x0a`, `WRAP_ETH` `0x0b`, `UNWRAP_WETH` `0x0c`.

| Sold | Bought | `commands` | `inputs`, in order | `value` |
|---|---|---|---|---|
| ERC-20 | ERC-20 | `0a 00` | 1. `PERMIT2_PERMIT`: the `PermitSingle` of the signed permit, byte for byte, and its normalized signature. 2. `V3_SWAP_EXACT_IN`: recipient `M`, `amountIn` = `amount_in`, `amountOutMin` at least `min_out`, path from the sold token to the bought token, `payerIsUser` true. | 0 |
| ERC-20 | native | `0a 00 0c` | 1. `PERMIT2_PERMIT` as above. 2. `V3_SWAP_EXACT_IN`: recipient `T`, `amountIn` = `amount_in`, `amountOutMin` at least `min_out`, path from the sold token to the wrapped native token, `payerIsUser` true. 3. `UNWRAP_WETH`: recipient `M`, `amountMin` at least `min_out`. | 0 |
| native | ERC-20 | `0b 00` | 1. `WRAP_ETH`: recipient `T`, amount = `amount_in`. 2. `V3_SWAP_EXACT_IN`: recipient `M`, `amountIn` = `amount_in`, `amountOutMin` at least `min_out`, path from the wrapped native token to the bought token, `payerIsUser` false. | `amount_in` |

- `commands` MUST equal one of the three byte strings exactly. So there is exactly one `V3_SWAP_EXACT_IN`, no `SWEEP` and no other command, and no command carries the allow-revert flag `0x80`. A different string is `command_not_allowed`. A flagged command is `allow_revert_flag`.
- `payerIsUser` is true when an ERC-20 is sold and false when the native coin is sold (`payer_mismatch`). On a native sale with true, the router would pull wrapped tokens from the user through any Permit2 allowance the user gave this router before, and the wrapped `amount_in` would stay in the router, where any caller can take it with `SWEEP`.
- The swap's recipient is `T` only when `UNWRAP_WETH` to `M` follows. Otherwise it is `M`. Every recipient that differs from the template is `recipient_mismatch`.
- `WRAP_ETH`'s amount, `amountIn` and `value` are all `amount_in` for a native sale (`amount_mismatch`, `value_mismatch`).
- `PERMIT2_PERMIT` is present only when an ERC-20 is sold. Its `PermitSingle` MUST equal `check`'s `permit` field for field, and its signature MUST equal the normalized signature (`permit_mismatch`).
- The path is a token, then for each hop a fee tier of the registry and a token. It has one or two hops. With two hops the middle token is the wrapped native token and neither end is (`path_mismatch`).
- `inputs` has one entry per command. Each entry decodes with the layout named by the chain's `routerLayout` and re-encodes to the same bytes, with nothing left over (`malformed_request`). The layouts are taken from the router's source at the pinned version and frozen as test vectors from a local fork. The router's main branch is reported to carry one more input in `V3_SWAP_EXACT_IN`, `minHopPriceX36`. This is not confirmed against the deployed version. A router version with another layout is a new `routerLayout` value and a reviewed change (open item 19).

Approval events. An approval event is one of these logs. The guard matches topic 0, the Keccak-256 of the signature text, and the emitting address.

| Event | Emitted by | Signature |
|---|---|---|
| ERC-20 `Approval` | any address other than Permit2 | `Approval(address,address,uint256)`: owner, spender, value |
| Permit2 `Approval` | Permit2 | `Approval(address,address,address,uint160,uint48)`: owner, token, spender, amount, expiration |
| Permit2 `Permit` | Permit2 | `Permit(address,address,address,uint160,uint48,uint48)`: owner, token, spender, amount, expiration, nonce |
| Permit2 `Lockdown` | Permit2 | `Lockdown(address,address,address)`: owner, token, spender |

The three Permit2 signatures above are reported, not yet checked against Permit2's source. They MUST be checked against the source at the pinned address and frozen as vectors from a fork before G2 (open item 16).

| Step | Expected approval events with the user as owner |
|---|---|
| `approve_reset`, `approve` | exactly one ERC-20 `Approval` from the sold token: spender the pinned spender, value the approved amount |
| `send_swap`, an ERC-20 sold | exactly one Permit2 `Permit`: token the sold token, spender the pinned router, amount `amount_in`, expiration and nonce of the signed permit. At most one ERC-20 `Approval` from the sold token with spender Permit2 and value `allowance_before - amount_in`, which some tokens emit when Permit2 pulls the tokens. |
| `send_swap`, the native coin sold | none |

Any other approval event with the user as owner is `unexpected_approval`.

When two answers agree. `check_simulation` compares only these, and both MUST be equal:

1. the success or failure of each call
2. the ordered list of ERC-20 and native transfers that touch the user, each as token, from, to and value
3. the ordered list of approval events that name the user as owner, each with every field of its signature and the emitting address

Every other field is ignored: block hashes and numbers, timestamps, `gasUsed`, the order of fields in the JSON, and the text form of numbers. A difference in a compared item is `sources_disagree`.

- Open: whether CoW requires `feeAmount` to be 0 in a signed order. Once confirmed, the guard also requires it.
- A CoW app-data document is a small fixed JSON text written by the guard. A quote's own `appData` is ignored.

`DenyReason` values

```ts
type DenyReason =
  | "unknown_chain" | "wrong_chain" | "unknown_token" | "token_mismatch" | "target_not_pinned" | "spender_not_pinned"
  | "amount_mismatch" | "unlimited_approval" | "recipient_not_user" | "min_out_too_low" | "deadline_passed" | "deadline_too_far"
  | "domain_mismatch" | "type_mismatch" | "order_not_sell" | "partially_fillable" | "balance_not_erc20" | "app_data_mismatch"
  | "command_not_allowed" | "allow_revert_flag" | "path_mismatch" | "value_mismatch" | "call_not_allowed" | "permit_mismatch"
  | "payer_mismatch" | "recipient_mismatch"
  | "quote_below_reference" | "price_impact_too_high" | "slippage_too_high" | "over_swap_limit" | "over_daily_limit"
  | "sources_disagree" | "simulation_unavailable" | "simulation_failed" | "unexpected_transfer" | "unexpected_approval"
  | "output_too_low" | "signer_mismatch" | "malformed_signature" | "contract_account" | "malformed_request";
```

### 6.10 The swap flow

| State | What happens | Next |
|---|---|---|
| `idle` | the user edits the ticket | `quoting` |
| `quoting` | route quote, reference, small reference, balance, allowance, as section 6.3 and 6.5 | `quoted`, or `failed` |
| `quoted` | the ticket shows the minimum, impact and route. The quote ages. | `reviewing` |
| `reviewing` | a fresh quote. The limits of section 6.12. The guard builds the plan. The review step is shown. | `approving`, `signing`, `simulating`, or back to `idle` |
| `approving` | for each approval step: simulate at the current block, gate, wallet prompt, wait for the receipt. Then a new block by section 6.3 rule 2 step 5, and the allowance is read again at it. The second approval of a zero-first plan is simulated at that new block. | `signing` or `simulating`, or `reviewing` (section 6.3 rule 2 step 5) |
| `signing` | Permit2 message or CoW order through the gate, with the Permit2 nonce read at the current block. `check_signature`. | `simulating` (Uniswap) or `posting` (CoW) |
| `simulating` | `build_uniswap_swap`, then the simulation check on two sources at the current block, with the allowance read at that block as `allowance_before` | `wallet_open` |
| `wallet_open` | the transaction is handed to the wallet through the gate | `submitted`, or `idle` when the user refuses |
| `submitted` | the transaction hash is in the journal. Receipts are polled. | `done` or `failed` |
| `posting` | the order is posted to CoW | `order_open` or `failed` |
| `order_open` | the order id is in the journal. Status is polled every 5 000 ms (proposal). | `done`, `expired` |
| `done` | balances are read again and shown | `idle` |

- An account change or chain change in the wallet aborts the flow in every state before `submitted` and `order_open`.
- A quote older than 10 000 ms at any wallet prompt sends the flow back to `reviewing` with the new numbers. The user confirms again. Terms never get worse without a new confirmation.
- A flow in `submitted` or `order_open` survives a reload: the journal holds the hash or order id, and status polling resumes without a wallet connection.
- The journal is the object store `live_journal` of section 4.11. A swap is one record, written when the swap is handed to the wallet and updated as its state changes:

```ts
interface SwapRecord {
  venue: "wallet";
  mode: NetworkClass;
  money: MoneyClass;
  family: WalletFamily;
  chain: string;                     // as ConnectedAccount.chain
  route: "cow" | "uniswap_v3" | "jupiter_build" | "raydium_trade";
  user: string;
  sell: string;                      // token address or mint; "native" for the native coin
  buy: string;
  amountIn: string;                  // decimal string of digits, in the token's smallest unit
  minOut: string;
  ref: string;                       // transaction hash, CoW order id or Solana signature
  state: "submitted" | "order_open" | "done" | "failed" | "expired";
  received: string | null;
  createdAtMs: number;
  updatedAtMs: number;
}
```
- The first release cannot cancel a CoW order. The order ends at `validTo`. The page says "Open until" and the time.
- The first release sends approval and swap as separate transactions. Batching through EIP-5792 is later.

### 6.11 Status and failures

| Case | Words |
|---|---|
| the user refuses in the wallet | Cancelled in your wallet. |
| the guard denies | Niscoa stopped this swap. Then one line per reason, from a fixed table. |
| `sources_disagree`, `simulation_unavailable` | Niscoa could not check this swap. Try again later. |
| `quote_below_reference` | This price is worse than the market. Niscoa stopped the swap. |
| `unexpected_transfer`, `output_too_low` in simulation | This swap would not give what was shown. Niscoa stopped it. |
| no route or no quote | No route for this pair now. |
| rate limited by an API | Too many requests. Wait a moment. |
| transaction sent | Sent. Waiting for the network. |
| transaction succeeded | Done. You got, then the amount. |
| transaction reverted | The swap failed on the network. You paid the network fee. Your tokens did not move. |
| no receipt 120 s after the deadline | Not confirmed. Check your wallet. |
| CoW order open | Open until, then the time. |
| CoW order filled | Done. You got, then the amount. |
| CoW order expired | Not filled. Your tokens did not move. |
| approval left after a failed or expired swap | An approval is still set. Then the button Remove approval. |

### 6.12 Slippage, impact and limits

| Setting | Default (proposal) | Range (proposal) | Rule |
|---|---|---|---|
| slippage | 50 basis points | 10 to 500 | above the range: `slippage_too_high` |
| price impact | | | above 100 basis points: a warning line. Above 500: a second confirmation. Above 1 500: `price_impact_too_high`. |
| value per swap, in US dollars | 100 | up to 5 000 | `over_swap_limit` |
| value per 24 hours, in US dollars | 500 | up to 25 000 | `over_daily_limit` |

- The settings and the 24 hour tally are in `localStorage` under `niscoa.swap.settings.v1` and `niscoa.swap.tally.v1`. Raising a limit asks the user to type the new number twice. These limits guard against mistakes. Any script of the site's origin can change them (section 9.5).
- The page never retries with a higher slippage by itself.
- The slippage setting has a short help line: "If the price moves more than this before the swap lands, the swap fails."
- On Ethereum, a transaction sent through a public mempool can be traded against by others, up to the slippage. The CoW route is therefore tried first there. The setup page carries one line: "Your wallet decides how a swap is sent. A protected network setting in your wallet can stop others trading ahead of you."

## 7. Swaps from a Solana wallet

### 7.1 Networks, registry and modes

`src/lib/registry/solana.json` holds networks, pinned programs, endpoints, allowed RPC hosts and pinned tokens.

| Network | Wallet Standard chain | Class | Router | Chain reads | Stage |
|---|---|---|---|---|---|
| Solana mainnet | `solana:mainnet` | `mainnet` | Jupiter `/build` | the user's own RPC address, or none (basic mode) | real |
| Solana devnet | `solana:devnet` | `testnet` | Raydium devnet Trade API | `https://api.devnet.solana.com`, which answers browsers | test network |
| local validator or fork | `solana:localnet` | `local` | the fork's | `http://127.0.0.1:8899` | test builds only |

Pinned programs

| Program | Id |
|---|---|
| Jupiter swap | `JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4` |
| Raydium routing, mainnet | `routeUGWgWzqBWFcrCfv8tritsqukccJPu3q5GPP3xS` |
| Raydium routing, devnet | `DRaybByLpbUL57LJARs3j8BitTxVfzBg351EaMr5UTCd` |
| Lighthouse (assertions that a wallet may add) | `L2TExMFKdjpN9kozasaurPirfHy9P8sbXoAN1qA3S95` |
| ComputeBudget, System, Token, Token-2022, Associated Token Account | their fixed ids, written in the registry |

Pinned tokens: SOL and USDC (`EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v`) at first. Each entry has the mint, the decimals, the token program and the extensions the mint is expected to have. Others are added by reviewed pull request.

Why modes exist. The public Solana mainnet endpoint answered every request that carried a browser `Origin` header with HTTP 403. A web page therefore cannot read mainnet state through it. Sending needs no RPC, because the wallet sends. Quoting needs none, because the router returns a block hash. Reading mints, resolving lookup tables, simulating and confirming do need one.

| Mode | Needs | Checks | Tokens | Value limit |
|---|---|---|---|---|
| `full` | an RPC that answers the browser | static checks, mint check, simulation, outcome check | pinned | section 7.9 |
| `basic` | nothing | static checks only. Lookup table contents are taken from the router's answer. The wallet's own preview is the only dynamic check. | pinned | a lower limit (section 7.9) |

- On mainnet, full mode needs an RPC address the user supplies on `/app/venues/wallet`. The user gets it from a provider of their choice, for example with a free account there. Niscoa needs no account.
- The address is stored in `localStorage` under `niscoa.swap.solana.rpc.v1`. It often contains the user's provider key. Any script of the site's origin can read it. Such a key reads the chain and cannot move funds.
- The app accepts an address only when its host is in the registry's `rpcHosts` list. The same list is in the Content-Security-Policy (section 9.2). Open: which provider hosts are listed. Each is added only after its browser access and terms have been checked.
- The mode is shown beside the badge as `Full checks` or `Basic checks`.
- Whether basic mode may be used with real money at all is owner decision 9. This design allows it with the lower limit, and only once check 6 of section 7.5 is written from Jupiter's published interface description (gate G3 row 2). In basic mode, check 6 is the only check on where Jupiter's output goes.

### 7.2 Routes

Jupiter

| Item | Value |
|---|---|
| Call | `GET https://api.jup.ag/swap/v2/build` with the input mint, the output mint, the amount, the user's address as `taker`, `slippageBps`, `maxAccounts` and `transactionVersion` 0. The parameter names are those of Jupiter's reference. |
| Answer | plain instructions, not a finished transaction: `computeBudgetInstructions`, `setupInstructions`, `swapInstruction`, `cleanupInstruction`, `otherInstructions`, `addressesByLookupTableAddress`, `blockhashWithMetadata` |
| Key | none. Keyless callers get 0.5 requests per second. |
| Jupiter's guidance | Its plans page (https://developers.jup.ag/docs/portal/plans.md) calls keyless access "great for AI agent or test use cases" and says production apps that serve users should use a key. This design uses keyless access in production against that guidance. A key is not an option: it would be disclosed to every visitor, and Jupiter's licence forbids disclosing keys. Owner decision 7. |
| Fee | Jupiter charges no swap fee on `/build`. Niscoa adds none. |
| Networks | mainnet. Jupiter does not route on devnet. |

- The app asks for at most one build every 2 500 ms, obeys `x-ratelimit-reset` after HTTP 429, and never polls.
- Jupiter's `/order` and `/execute` are not used: they add a fee, can need a second signer, can change the fee payer, and cannot be tested without funds.
- Open: whether the keyless limit is counted per caller or shared by all keyless callers. If it is shared, keyless Jupiter will not carry many users, and the owner decides what follows.
- Open: whether Jupiter's licence terms bind keyless callers. They ask for the line "Powered by Jupiter" and put screening duties on the integrator. Owner decision 7.
- When Jupiter refuses keyless calls (an HTTP 401 or 403, or HTTP 429 on every try for 60 000 ms, proposal), the flow shows "No route for this pair now." and builds nothing. No other mainnet route exists in the first release. The owner can then pause Solana mainnet with the pause file (section 3.4) and decide between the options of owner decision 7. Raydium as a mainnet route is a later item (section 13.3).

Raydium

| Item | Value |
|---|---|
| Hosts | `https://transaction-v1.raydium.io` (mainnet), `https://transaction-v1-devnet.raydium.io` (devnet) |
| Calls | `GET /compute/swap-base-in`, then `POST /transaction/swap-base-in` |
| Answer | finished base64 v0 transactions |
| Key | none. Per IP address: 120 quotes and 60 builds a minute. Over the limit: HTTP 429 with `Retry-After`. |

- The source of Raydium's routing program is not public. A Raydium transaction is allowed only in full mode, where simulation is mandatory.
- First release: Raydium transactions serve the devnet test network only. Raydium as a mainnet fallback is later.
- A Raydium transaction arrives compiled and is never compiled again. Niscoa adds no compute budget instruction to it. Check 3 of section 7.5 holds its compute budget instructions against the fee limits of section 7.9.
- The answer gives no `last_valid_block_height`. In full mode the flow reads `getBlockHeight` when the answer arrives and uses that height plus 150. The router's block hash is at least as old as that read, so its real limit is not later, and the flow never calls a swap expired too early.
- Raydium's SDK is under GPL-3.0 and MUST NOT be bundled. The app calls the HTTP API.

Second price. On mainnet, when the review step opens, the flow also asks Raydium's mainnet `GET /compute/swap-base-in` for the same swap. No Raydium transaction is built.

- When Jupiter's quoted output is more than 100 basis points (proposal) below Raydium's, the swap is refused with `quote_below_reference`.
- When Raydium has no quote or does not answer, the swap can go on only up to the basic-mode value per swap of section 7.9, in either mode. A larger swap is refused with `no_second_price`. The review step carries the line "No second price. Check the price yourself."
- Raydium quotes its own pools only, so its quote is a floor to compare with and not a market price.

### 7.3 Tokens

- A token is its mint address. Names, symbols and logos are never trusted. The app loads no token logo from another host.
- The first release offers pinned tokens only, and one side of every swap MUST be the pinned USDC.
- In full mode, before the first quote, the flow reads both mint accounts and `parse_mint` reads decimals, token program, authorities and extensions. A difference from the registry blocks the token.

Policy for Token-2022 extensions and authorities. `token_policy` applies it to every mint, pinned or not, so that the rules are in place when more tokens are added.

| On the mint | Decision |
|---|---|
| `TransferFeeConfig` | Show the fee. Subtract it from the minimum received. Block above 100 basis points (proposal). |
| `TransferHook` | Block, unless the pinned entry expects it. |
| `PermanentDelegate` | Block, unless the pinned entry expects it. |
| `DefaultAccountState` | Block, unless the state is initialized. |
| `Pausable` | Block for a mint that is not pinned. Note for a pinned one. |
| `NonTransferable` | Block. |
| `ConfidentialTransferMint`, `ConfidentialMintBurn`, `ConfidentialTransferFeeConfig` | Block. |
| `MintCloseAuthority` | Note. |
| `InterestBearingConfig`, `ScaledUiAmount` | Show raw amounts as well. The checks use raw amounts only. |
| `MetadataPointer`, `TokenMetadata`, `GroupPointer`, `TokenGroup`, `GroupMemberPointer`, `TokenGroupMember` | Allow. They hold names, links and groupings. Niscoa never shows them as trusted (first rule of this section). |
| a freeze authority, on any token program | Note: "The issuer can freeze this token." |
| any extension not named in this table | Block. This holds also for an extension the parser can decode. |

### 7.4 Rust interface of niscoa-solana

```rust
pub struct Pubkey(pub [u8; 32]);

pub enum SolNetwork { Mainnet, Devnet, Localnet }
pub enum CheckMode { Full, Basic }
pub enum SolRoute { JupiterBuild, RaydiumTrade }

pub struct SolIntent {
    pub network: SolNetwork,
    pub user: Pubkey,
    pub input_mint: Pubkey,
    pub output_mint: Pubkey,
    pub in_amount: u64,
    pub quoted_out: u64,
    pub slippage_bps: u16,
    pub cu_price_cap: u64,            // micro-lamports per compute unit
    pub max_fee_lamports: u64,
    pub route: SolRoute,
    pub mode: CheckMode,
}

pub struct SolRegistry { /* solana.json, parsed and checked */ }
impl SolRegistry { pub fn parse(json: &str) -> Result<SolRegistry, SolDeny>; }

pub struct LookupTable { pub address: Pubkey, pub addresses: Vec<Pubkey> }
pub struct Message { /* a decoded legacy or v0 message */ }
pub struct MintInfo { pub mint: Pubkey, pub token_program: Pubkey, pub decimals: u8,
                      pub mint_authority: Option<Pubkey>, pub freeze_authority: Option<Pubkey>,
                      pub extensions: Vec<MintExtension> }
pub enum TokenDecision { Allow { notes: Vec<TokenNote>, transfer_fee_bps: u16 }, Block { reasons: Vec<SolDeny> } }

pub struct SolStep { pub chain: SolNetwork, pub transaction: Vec<u8>, pub transaction_hash: [u8; 32],
                     pub last_valid_block_height: u64, pub min_out: u64, pub max_fee_lamports: u64,
                     pub summary: SolSummary }
pub enum SolVerdict { Allow(SolStep), Deny(Vec<SolDeny>) }
pub enum Outcome { AsApproved { received: u64 }, Differs { reasons: Vec<SolDeny> }, Failed { reason: SolFailure } }

pub fn decode_message(bytes: &[u8]) -> Result<Message, SolDeny>;
pub fn decode_transaction(bytes: &[u8]) -> Result<(Vec<[u8; 64]>, Message), SolDeny>;
pub fn parse_lookup_table(address: &Pubkey, account_data: &[u8]) -> Result<LookupTable, SolDeny>;
pub fn parse_mint(mint: &Pubkey, owner_program: &Pubkey, account_data: &[u8]) -> Result<MintInfo, SolDeny>;
pub fn token_policy(mint: &MintInfo, registry: &SolRegistry) -> TokenDecision;
pub fn associated_token_address(owner: &Pubkey, mint: &Pubkey, token_program: &Pubkey) -> Pubkey;
pub fn min_out(quoted_out: u64, slippage_bps: u16, transfer_fee_bps: u16) -> u64;

pub fn compile_jupiter(intent: &SolIntent, build_json: &str, tables: &[LookupTable], cu_limit: u32, cu_price: u64,
                       last_valid_block_height: u64, registry: &SolRegistry) -> SolVerdict;
pub fn check_static(intent: &SolIntent, transaction: &[u8], tables: &[LookupTable], last_valid_block_height: u64,
                    registry: &SolRegistry) -> SolVerdict;
pub fn writable_accounts(step: &SolStep, tables: &[LookupTable]) -> Result<Vec<Pubkey>, SolDeny>;   // for accounts.addresses
pub fn check_simulation(intent: &SolIntent, step: &SolStep, tables: &[LookupTable], pre_accounts_json: &str,
                        simulation_json: &str, rent_lamports: u64) -> Result<u32, Vec<SolDeny>>;
pub fn check_outcome(intent: &SolIntent, step: &SolStep, transaction_json: &str, rent_lamports: u64) -> Outcome;
pub fn transaction_hash(transaction: &[u8]) -> [u8; 32];
```

- The guard's output is the full unsigned serialized transaction, as the Wallet Standard expects: `solana:signAndSendTransaction` takes `transaction: Uint8Array`, documented as the serialized transaction as raw bytes (anza-xyz/wallet-standard, `packages/core/features/src/signTransaction.ts`). The bytes are the compact-u16 signature count 1 (`0x01`), 64 zero bytes for the one signature slot, then the version 0 message. With one signer the message is at most 1 167 bytes, so that the transaction is at most 1 232.
- `decode_message` is strict: it accepts legacy and v0 messages, rejects trailing bytes and lengths that are not in shortest form, and rejects version 1 messages. A v1 decoder exists behind a cargo feature that no release build enables. `decode_transaction` reads the signature count and slots, then the message, with the same strictness. `check_static` accepts only version 0 (check 1 of section 7.5).
- `compile_jupiter` builds a v0 message from the router's instruction lists and Niscoa's own compute budget instructions, wraps it as above, then runs `check_static` on its own output before it returns. `last_valid_block_height` comes from Jupiter's `blockhashWithMetadata`.
- For a Raydium transaction the page passes the router's bytes to `check_static`, with the height of section 7.2. Nothing is compiled.
- `check_simulation` returns the compute unit limit to use: 1.2 times the units the simulation consumed, at most 1 400 000. For a Raydium transaction the value is only checked, never used to compile again.
- `transaction_hash` is SHA-256 of the ASCII tag `NISCOA-SREQ-V1` followed by the serialized transaction bytes. The gate computes it again over exactly the bytes it is about to pass to the wallet, and compares it with `SolStep.transaction_hash`, as section 6.8 does with `request_hash`.
- `SolanaStep` in TypeScript is `{ chain: string, transactionBase64: string, transactionHash: Hex, lastValidBlockHeight: number, minOut: string, maxFeeLamports: string, summary: StepSummary }`.

Facts the checks rest on: a program id, a signer and the fee payer can never come from a lookup table. They are always in the static key list of the message. Open: that a lookup table can only grow, so that an index keeps its address. It is a reading of the program, not a documented promise.

### 7.5 Static checks

These need no network once the bytes are in hand. They run on the exact bytes the wallet will get.

| # | Check | Detail |
|---|---|---|
| 1 | Shape | The serialized transaction is at most 1 232 bytes. Version 0 only (`version_not_allowed`), for both routes. Exactly one required signature, and its slot is 64 zero bytes. The fee payer is the connected account. The block hash is the one the router returned. |
| 2 | Programs | Every program id of every top-level instruction is a pinned program of section 7.1 for this network and route. |
| 3 | Compute budget | At most one `SetComputeUnitLimit` and one `SetComputeUnitPrice`. The price is at most `cu_price_cap`. Price times limit, plus the base fee, is at most `max_fee_lamports`. No other compute budget instruction. |
| 4 | Templates | Every instruction that is not the swap matches one of: create the user's associated token account, idempotent form, for the input mint or the output mint, at the derived address. A System transfer from the user to the user's own wrapped SOL account of at most `in_amount`, when SOL is sold. Token `SyncNative` on that account. Token `CloseAccount` of that account with destination and authority both the user. Lighthouse assertions. |
| 5 | Forbidden | No `Approve`, `ApproveChecked` or `SetAuthority`. No token or System transfer to anyone but the user's own accounts. No `Assign`, no `Allocate`, no account created for a foreign owner, no `CloseAccount` that pays someone else. |
| 6 | The swap instruction, Jupiter | The discriminator is a variant of the table below. Every account position the variant's interface description defines holds the value the table gives. `in_amount` equals the intent. `quoted_out_amount` and `slippage_bps` equal the quote shown. `platform_fee_bps` is 0 and every `platform_fee_account` is none, otherwise `platform_fee_present`. Any other wrong account is `account_not_expected`. |
| 7 | The swap instruction, Raydium | Program and accounts only: the user's accounts are at the expected places. The instruction data is opaque, so simulation is mandatory. |
| 8 | Account placement | The user, the user's token accounts, the mints and every destination that checks 4 to 6 rely on are static keys. Lookup tables supply pool and vault accounts only. No other token account owned by the user appears anywhere in the resolved key list. |

- The user's input token account and output token account are the user's associated token accounts for the input mint and the output mint. For a side that is native SOL, that account is the user's wrapped SOL account: the user's associated token account of the native mint (the mint of the registry's SOL entry) under the Token program. These two are the step's expected accounts (section 7.6).
- A route that needs a token account of the user for a third mint is refused: its create instruction fails check 4 (`instruction_not_allowed`) and the account fails check 8 (`placement_violation`). Such routes are a later item (section 13.3, open item 44).
- Open: which instructions and which account a Raydium transaction uses to wrap and unwrap SOL. Check 4 accepts only the forms above. A Raydium transaction in another form is refused until check 4 gains a reviewed template for it (open item 43).

Check 6, accepted Jupiter route variants. Only exact-in variants are accepted. "None" is Anchor's value for an optional account that is not given: the Jupiter program id itself. The account names are those of Jupiter's v6 interface description (IDL).

| Variant | Account | Allowed value |
|---|---|---|
| `route` | `token_program` | the pinned token program of the input mint |
| | `user_transfer_authority` | the user |
| | `user_source_token_account` | the user's input token account |
| | `user_destination_token_account` | the user's output token account |
| | `destination_token_account` (optional, writable) | none, or the user's output token account |
| | `destination_mint` | the output mint |
| | `platform_fee_account` (optional, writable) | none |
| | `event_authority`, `program` | Jupiter's event authority and the Jupiter program id, from the registry |
| `route_v2` | the accounts of `route`, with `source_mint`, `destination_mint` and one token program for each mint | as for `route`. Each mint is the intent's. Each token program is the pinned program of that mint. |
| | `destination_token_account` (optional, writable) | none, or the user's output token account |
| | `platform_fee_account`, when the variant has it | none |
| `shared_accounts_route` | `user_transfer_authority`, `source_token_account`, `destination_token_account`, `source_mint`, `destination_mint`, the token programs | the user, the user's input token account, the user's output token account, the intent's mints, the pinned programs of the mints |
| | `program_authority`, `program_source_token_account`, `program_destination_token_account` | Jupiter's program authority for the instruction's `id` argument, and its token accounts for the two mints, derived as the IDL states |
| | `platform_fee_account` (optional, writable) | none |
| | `event_authority`, `program` | as for `route` |
| `shared_accounts_route_v2` | as `shared_accounts_route` | as `shared_accounts_route`. `destination_token_account` MUST be the user's output token account. |

- A variant whose IDL at the pinned program has a writable account that this table does not name is not accepted (`account_not_expected`). The same holds for a variant the table does not list. Accounts after the fixed positions are the route plan's pool accounts and fall under check 8.
- What is known today: `route_v2` was observed in one answer, with discriminator `bb64facc31c4af14`, then `in_amount` as `u64`, `quoted_out_amount` as `u64`, `slippage_bps` as `u16`, two zero bytes, the route plan. Its accounts 0 to 6 were the user, the user's input token account, the user's output token account, the input mint, the output mint and two token programs. A third party's parsed IDL places `destination_token_account` at position 8 of `route_v2`. None of this is confirmed against Jupiter's own interface description.
- The table, its positions and its argument layouts MUST be written from Jupiter's published interface description at the pinned program, and frozen as test vectors (open item 22). Until that is done the Jupiter route is not enabled, in either mode (gate G3 row 2).
- For a Raydium transaction check 8 can only verify where accounts ended up. Niscoa did not compile it.
- Jupiter route: Niscoa always adds its own compute budget instructions. A wallet that would add priority fees of its own then leaves the fee alone, as Phantom documents. Open: what other wallets do. In full mode the outcome check catches a fee above `max_fee_lamports` (section 7.6). Raydium route: section 7.2.

### 7.6 Simulation and outcome checks

Full mode only. Inputs:

1. `writable_accounts` lists every writable account of the resolved message: the writable static keys and the writable addresses loaded from lookup tables, in message order.
2. The page calls `simulateTransaction` with the serialized transaction, `encoding` base64, `sigVerify` false, `replaceRecentBlockhash` true, `innerInstructions` true, and `accounts` with `encoding` base64 and `addresses` set to that whole list. The method allows as many addresses as the message has account keys.
3. The page then calls `getMultipleAccounts` for the same list, with `encoding` base64 and `minContextSlot` set to the slot of the simulation's `context`. This is the state before. It is read after the simulation, so a change in between makes the comparison fail, never pass.
4. It reads the rent-exempt minimum for a token account from the RPC and never uses a fixed number.

`check_simulation` reads every account of the list in both states. A token account is an account owned by the Token or Token-2022 program whose data parses as a token account. The user's token accounts are those whose token-account owner field is the user. The expected accounts are the input token account and the output token account of section 7.5. For a native SOL side, that account is the user's wrapped SOL account.

Missing accounts. An account is missing in a state when the answer gives `null` for it: `getMultipleAccounts` for the state before, the simulation's `accounts` for the state after. The Solana RPC reference gives `null` in `getMultipleAccounts` for an account that does not exist. For the simulation's `accounts` it says only that an entry is `null` or an account (open item 41).

1. Missing before: allowed only for an expected account that a `CreateIdempotent` of check 4 in this transaction creates. It counts as balance 0 and 0 lamports.
2. Missing after: allowed only for the user's wrapped SOL account, when the transaction closes it with the `CloseAccount` template of check 4. It counts as balance 0 and 0 lamports.
3. Any other missing account is `account_unreadable`.

Native value. These figures are computed in 128-bit signed integers.

- `N` is the user's lamports plus the lamports of the user's wrapped SOL account. A missing account counts as 0. A step with no native side has no wrapped SOL account in its expected set, so `N` is the user's lamports alone.
- `F` is the fee of the transaction, from the message: 5 000 lamports per signature, plus the compute unit price times the compute unit limit divided by 1 000 000, rounded up.
- `R` is `rent_lamports` times the number of expected accounts, other than the wrapped SOL account, that are missing before and present after. The wrapped SOL account is left out because its lamports are already part of `N`.

| Check | Rule | `SolDeny` |
|---|---|---|
| success | the simulation reports no error | `simulation_failed` |
| loaded addresses | the answer's `loadedAddresses` equal the addresses Niscoa resolved from the lookup tables, in order. An answer without the field is refused (open item 41). | `lookup_mismatch` |
| missing accounts | rules 1 to 3 above | `account_unreadable` |
| parsing | an account owned by a token program, in a state where it is present, whose base token-account fields (mint, owner, amount, delegate) cannot be parsed | `account_unreadable` |
| input, a token sold | the input token account falls by at most `in_amount` | `input_over_spent` |
| output, a token bought | the output token account rises by at least `min_out` | `output_too_low` |
| SOL sold | `N` falls by at most `in_amount + F + R` | `sol_over_spent` |
| SOL bought | `N` after is at least `N` before, plus `min_out`, minus `F` and `R` | `output_too_low` |
| neither side SOL | `N` falls by at most `F + R` | `sol_over_spent` |
| other token accounts | no token account of the user that is not expected appears in the list. Its presence alone is a denial, changed or not. | `unexpected_account_change` |
| balances | no token account of the user in the list falls, except the input token account, and the wrapped SOL account when the `CloseAccount` template closes it to the user | `unexpected_account_change` |
| delegates and owners | in the state after, no token account of the user in the list has a delegate, and none has a new owner | `delegate_set` |
| user account | in the state after, the user's account is owned by the System program, holds no data and is not executable | `unexpected_account_change` |

- The user account row covers an inner `Assign` or `Allocate`. Check 5 sees top-level instructions only. A program that the swap instruction calls with the user's signature can pass that signature on to the System program, and only an account's owner program can take lamports from it (Solana documentation, CPI execution and privileges, and account structure). An account assigned to another program can later lose all its SOL to that program. The SOL rules do not see this, because an `Assign` does not change `N` in the simulated state.
- The SOL bought rule counts the whole wrapped SOL account in `N`. A balance the user held there before the swap therefore cannot hide a swap that pays too little: it is in `N` before and after.
- Open: whether the state after a simulation has the fee taken from the fee payer (open item 41). When it has, the SOL rules are exact. When it has not, the SOL bought rule accepts a swap that pays up to `F` less than `min_out`, and `F` is at most `max_fee_lamports`. On the Jupiter route the program's own slippage check still enforces `min_out` on chain. On the Raydium route the instruction is opaque, so this bound is the only check.
- `rent_lamports` is the rent-exempt minimum for a token account of the step's token program, read from the RPC. A new account that costs more, such as a Token-2022 account with extensions, is still counted as `rent_lamports`. The rest falls on the SOL rules, which can then refuse the swap. They never accept more than the table allows.
- Jupiter route: after the first simulation the message is compiled again with the returned compute unit limit, checked again by `check_static`, and simulated once more with the same inputs. The second result is the one that counts. Raydium route: one simulation. Nothing is compiled again.
- Simulation cannot prove what happens later. State can change before the transaction lands, and a program can behave differently when it is simulated.
- After sending, in full mode, the flow reads the confirmed transaction and `check_outcome` compares the real balance changes with the approved ones. It applies the input, output and SOL rules of the table to the balances the confirmed transaction reports, with the fee the transaction record states in place of `F`. A recorded fee above `SolStep.max_fee_lamports` gives `Differs` with `fee_over_limit`. `R` is `rent_lamports` times the number of expected accounts, other than the wrapped SOL account, that have 0 lamports before and more than 0 after in the record. The record gives the lamports of each static key before and after (`preBalances` and `postBalances` in the Solana RPC reference of `getTransaction`). The flow passes the `rent_lamports` of the simulation, or reads it again from the RPC as input 4 does. A wallet may have added assertion instructions, so effects are compared, not bytes. A difference is shown at once (section 7.9).
- Later: Niscoa's own Lighthouse assertions at the end of the transaction. Open: the instruction encoding and the space they need.

### 7.7 The flow

| State | What happens | Next |
|---|---|---|
| `idle` | the user edits the ticket | `quoting` |
| `quoting` | full mode: mint check. Then one router call. | `quoted`, or `failed` |
| `quoted` | the ticket shows the minimum, the fee limit and the mode | `reviewing` |
| `reviewing` | a fresh router answer. The limits of section 7.9. Full mode: lookup tables are read from the RPC. `compile_jupiter` or `check_static`. Full mode: the two simulations. The review step is shown. | `wallet_open`, or `idle` |
| `wallet_open` | the gate hands the serialized unsigned transaction to the wallet with `solana:signAndSendTransaction` and the chain of the network | `submitted`, or `idle` when the user refuses |
| `submitted` | the signature is in the journal. Full mode: the status is read until it is final or the block height passes `last_valid_block_height`. | `done`, `failed`, `expired` |
| `done` | full mode: the outcome check. Balances are shown. | `idle` |

- The flow sends version 0 transactions only. It reads the wallet's `supportedTransactionVersions` from the feature's metadata and refuses a wallet that does not list 0 (`wallet_version_unsupported`). Reading metadata outside the gate is allowed (section 6.8 rule 6).
- A block hash expires after 150 blocks. When the review step has been open for more than 20 000 ms (proposal) the flow fetches a new answer and shows the review again.
- The gate checks before the call that the wallet's account equals the fee payer, that the `Step` came from the guard, and that `transaction_hash` over the bytes it passes equals the step's, as in section 6.8.
- In basic mode the flow cannot read the status. It shows the signature and the line "Sent. Check your wallet for the result."
- `solana:signTransaction` is not used in the first release. When it is added, the guard decodes the returned bytes and accepts only added signatures and added Lighthouse instructions.

### 7.8 What is shown before the wallet opens

From the guard's summary only: the badge with the mode, the network, the short address. You pay. You get at least. The route name. The largest network fee. The rent line for each new token account that the transaction keeps open. A wrapped SOL account that the same transaction closes gets no rent line. Every token note of section 7.3.

### 7.9 Fees, limits and words

Facts: the base fee is 5 000 lamports per signature. The priority fee is the compute unit price times the limit. Both are charged whether the transaction succeeds or fails.

| Setting | Default (proposal) | Range (proposal) |
|---|---|---|
| slippage | 50 basis points | 10 to 500 |
| largest network fee | 0.001 SOL | up to 0.01 SOL |
| value per swap, full mode, in US dollars | 100 | up to 5 000 |
| value per swap, basic mode, in US dollars | 25 | fixed |
| value per 24 hours, in US dollars | 500 | up to 25 000 |

The settings share the storage and the rules of section 6.12.

Words

| Case | Text |
|---|---|
| price can move | You get at least, then the amount. If the price moves more than, then the slippage, the swap fails and you keep your tokens. You still pay the network fee. |
| network fee | At most, then the fee. Paid even if the swap fails. |
| new token account | First time you hold this token. Then the rent amount, and: is set aside for its account. |
| freeze authority | The issuer can freeze this token. |
| basic mode | Basic checks. Niscoa cannot test this swap first. Check it in your wallet. |
| expired | The swap took too long and was not sent. Nothing was spent. Try again. |
| slippage error of the Jupiter program (6001) | The price moved too much. The swap failed. You paid only the network fee. |
| not enough SOL | You need more SOL for fees. |
| frozen or paused token | The issuer has blocked this token. |
| a wallet's own assertion failed | The result did not match what you approved. The swap was stopped. You paid only the network fee. |
| the outcome check found a difference | The result differs from what you approved. Check your wallet now. |
| the user refuses | Cancelled in your wallet. |
| the guard denies | Niscoa stopped this swap. Then one line per reason. |

Error 6001 is read as a slippage failure only when the failing program is the Jupiter program. The same number means other things elsewhere.

`SolDeny` values

```ts
type SolDeny =
  | "malformed_message" | "version_not_allowed" | "too_large" | "signer_count" | "fee_payer_not_user" | "blockhash_mismatch"
  | "program_not_pinned" | "compute_budget_invalid" | "fee_over_limit" | "instruction_not_allowed" | "account_not_expected"
  | "swap_amount_mismatch" | "swap_quote_mismatch" | "platform_fee_present" | "mint_mismatch" | "placement_violation"
  | "token_blocked" | "token_mismatch" | "table_unresolved" | "wallet_version_unsupported"
  | "simulation_unavailable" | "simulation_failed" | "input_over_spent" | "output_too_low" | "sol_over_spent"
  | "unexpected_account_change" | "delegate_set" | "account_unreadable" | "lookup_mismatch"
  | "quote_below_reference" | "no_second_price" | "slippage_too_high" | "over_swap_limit" | "over_daily_limit";
```

## 8. Waitlist

### 8.1 What it is

- A person leaves an email address to hear when the real Niscoa network opens. They get the launch message, and at most one message before it that asks them to confirm (section 8.6).
- The node keeps the list. The node sends no email. Nothing is sent when a person joins.
- Stored: the email address, the time of joining, and the version of the notice shown. Nothing else. No Niscoa address, no IP address, no browser details. The node holds client addresses, or their prefixes, in memory for up to one hour for the limits of section 8.2, and never writes them down.
- This is the one place where a Niscoa server stores personal data. R1 is not touched: an email address is not a secret, an order or a balance. The privacy page says exactly what is kept.

### 8.2 Routes

The routes exist only when the node runs with `--waitlist-dir`. Without the flag each answers `not_found`.

| Route | Request | Response |
|---|---|---|
| `POST /v1/waitlist` | body `WaitlistJoin` | `WaitlistAck` |
| `POST /v1/waitlist/remove` | body `WaitlistRemove` | `WaitlistAck` |
| `POST /v1/waitlist/unsubscribe/{token}` | form body `List-Unsubscribe=One-Click` | HTTP 200, `text/plain`, the text `You are off the list.` |

```ts
interface WaitlistStamp { hour: number; nonce: string }   // nonce: 32 lower-case hex digits
interface WaitlistJoin { email: string; website: string | null; stamp: WaitlistStamp }
interface WaitlistRemove { email: string; stamp: WaitlistStamp }
interface WaitlistAck { status: "ok" }
```

Rules

1. `POST /v1/waitlist` answers HTTP 200 with `{ "status": "ok" }` for a new address, for an address already on the list, and for a request whose `website` is not empty. The three responses have the same status, the same body and the same set of header names. Header values are equal except `Date`.
2. `website` is a hidden field of the form that people leave empty. A request with text in it is dropped after the normal answer.
3. `POST /v1/waitlist/remove` answers the same, by the comparison of rule 1, for an address that was on the list and for one that was not.
4. No `GET` route says anything about the list. There is no count and no lookup.
5. The first two routes take `application/json` only. A cross-site page can therefore not post to them without a preflight, which the node does not allow for origins outside `--cors-origin` (API 1.7).
6. Origin rule, for the first two routes only. The node's own origin is the value of the flag `--public-origin <origin>`, the scheme, host and port at which the public reaches the node, for example `https://niscoa.example`. A node started with `--waitlist-dir` MUST refuse to start without `--public-origin`. A request whose `Origin` header equals `--public-origin` or a `--cors-origin` passes. Two origins are equal when scheme, host and port are equal. The host is compared without regard to ASCII case. A missing port is the scheme's default port. A request with another `Origin` is refused with `origin_not_allowed`. A request with no `Origin` header passes: it does not come from a browser page.
7. The body is at most 1 024 bytes (proposal). A larger body is `malformed`.
8. The unsubscribe route is for the one-click header of a launch email sent through a sending service (RFC 8058, section 8.6). It is the only route of the node that takes a form body and answers with plain text. The Origin rule does not apply to it: the token is the authority. `token` is 32 lower-case hex digits. A well-formed token gets the same answer whether it is known or not. A token of another form is `malformed`. It never redirects.

The stamp

Each join or remove carries a small proof of work, so that every address added or removed costs the sender some seconds of computing. It needs no key and no third party.

- `hour` is the current UTC hour: Unix seconds divided by 3 600, rounded down.
- `digest = SHA-256( "NISCOA-WLPOW-V1" || len || key || hour || nonce )`. `key` is the email after the white space rule below, in ASCII lower case, the same form as the lookup key. `len` is its length as one byte. `hour` is a `u64`, big-endian. `nonce` is the 16 bytes that the 32 hex digits encode.
- The stamp is valid when the digest begins with at least `WAITLIST_POW_BITS` zero bits and `hour` is the node's current UTC hour or the one before. Otherwise the request is `invalid_stamp`.
- `WAITLIST_POW_BITS` is a constant of the node. Its value is set by measurement so that the page's own code needs 1 to 2 s at the median on a set of test phones (proposal, open item 42). The node's tests set it lower through the router's configuration.
- `src/landing/waitlist.ts` computes the stamp before it posts, with `crypto.subtle.digest`, counting the nonce up from a random start. It needs no dependency and no WebAssembly.
- A device clock that is more than an hour wrong produces `invalid_stamp`. The page then shows "Check the clock on your device."

Validation of `email`

- Leading and trailing ASCII white space is removed.
- At most 254 bytes in all and at most 64 before the `@`.
- It MUST match the WHATWG rule for a valid email address, the rule a browser applies to `<input type="email">`. Page and node then agree.
- The address is stored as typed. Only the lookup key uses the lower-case form.
- No DNS lookup is made.
- A failure is `invalid_email`.

Order of checks for the two JSON routes: the route is enabled, the `POST` rate limit of API 1.6, the `Authorization` header rule of API 1.4, the `Origin` rule, the body length and decoding, the email rules, the stamp, the waitlist limits below, then the write.

| Limit (all proposals) | Value | Error |
|---|---|---|
| joins and removes that passed validation, per client IP address | 5 per hour. An IPv6 address counts by its /64 prefix. | `rate_limited`, HTTP 429, with `Retry-After` |
| joins and removes that passed validation, per IPv6 /48 prefix | 20 per hour, alongside the /64 limit. One holder of a /48 has 65 536 /64 prefixes. | `rate_limited`, HTTP 429, with `Retry-After` |
| joins, whole node | 1 000 per hour | `unavailable` |
| records | 100 000 | `unavailable` |

- The counters are in memory and start again when the node restarts (API 1.6).
- The node MUST NOT log an email address, its lookup key, a remove token, or the client address of a waitlist request.
- A node behind a reverse proxy sees the proxy's address for every client. The flag `--trusted-proxy <ip>` names one proxy. For a connection from that address, the client address is the last entry of `X-Forwarded-For`. Without the flag the node reads no forwarding header (API 1.6).

Errors

| `errorType` | HTTP | When |
|---|---|---|
| `not_found` | 404 | the waitlist is not enabled |
| `malformed` | 400 | the body is not JSON of the documented type, is too large, or has another content type. A token of the wrong form. |
| `invalid_email` | 422 | the address fails validation |
| `invalid_stamp` | 422 | the stamp is missing its work or names another hour |
| `origin_not_allowed` | 403 | rule 6 |
| `rate_limited` | 429 | a per-address or per-prefix limit |
| `unavailable` | 503 | the hourly limit of the node or the record limit is reached |
| `internal` | 500 | a storage fault. The body carries no detail. |

`invalid_email`, `invalid_stamp` and `origin_not_allowed` are new error types (section 16.3). A body without a `stamp` object of the documented shape is `malformed`.

### 8.3 Storage

- File `<waitlist-dir>/waitlist.redb`, apart from `--data-dir`. A devnet reset does not touch it.
- The node opens it in redb's `SingleWriter` mode. In that mode one process writes while any number of processes open the file read-only (redb changelog, 4.5.0 and 5.0.0, https://github.com/cberner/redb/blob/master/CHANGELOG.md). The workspace pins redb 5.0.1. The default mode, `ExclusiveWriter`, locks the whole file and MUST NOT be used here.
- File `<waitlist-dir>/waitlist.key`: 32 random bytes, made at the first start, readable by the node's user only.

| Table | Key | Value |
|---|---|---|
| `entries` | `HMAC-SHA256(waitlist_key, lower-case email)`, 32 bytes | the record below, as JSON |
| `tokens` | `SHA-256(remove token)`, 32 bytes | the entry key, 32 bytes |
| `meta` | `version`, `count`, `created_at_ms` | `u64`, big-endian |

Record, first release

```json
{ "v": 1, "plain": true, "email": "ada@example.com", "removeToken": "<32 hex>", "joinedAtMs": 1796428800000, "notice": "w1" }
```

Record, once sealing is built

```json
{ "v": 1, "sealed": "<base64>", "joinedAtMs": 1796428800000, "notice": "w1" }
```

- `removeToken` is 16 random bytes in hex. It goes into the one-click link of a launch email sent through a sending service (section 8.6).
- `notice` names the version of the notice text of section 8.5. It is a constant in the node and changes whenever that text or the privacy page changes.
- Every join commits one write transaction, also for a duplicate and for a trapped request, so that the three cases take the same path.
- Sealing: the node is started with `--waitlist-recipient <public key file>` and stores `{"email":...,"removeToken":...}` encrypted to that key. The private key stays on the owner's own computer. A break-in then yields no address list. It still lets the intruder test a guessed address and read new addresses as they arrive.
- Open: the sealing format. The candidate is the `age` format with a hybrid ML-KEM-768 and X25519 recipient. Whether the Rust `age` crate implements exactly that recipient is not confirmed. Sealing ships after that check. Records stored before it are sealed by a one-time command and the plain copies are deleted.

### 8.4 Operator commands

There is no admin route and no admin secret. The owner works on the file with the node binary.

| Command | Effect |
|---|---|
| `niscoa-node waitlist count --waitlist-dir <dir>` | prints the number of records |
| `niscoa-node waitlist export --waitlist-dir <dir> [--identity <file>]` | prints CSV `email,joined_at,remove_token` to standard output. `--identity` is the private key file, needed once records are sealed. |
| `niscoa-node waitlist remove --waitlist-dir <dir>` | reads one address from standard input and deletes its record |
| `niscoa-node waitlist purge --waitlist-dir <dir>` | deletes every record after the user types `yes` |

- `export` and `count` open the file read-only and work while the node runs.
- `remove` and `purge` write. They need the node to be stopped. While the node holds the file they fail with the message "The node is running. Stop it first." and change nothing.
- No command takes an email address or a key as an argument or an environment variable (ARCHITECTURE 3.10).

### 8.5 The landing page

- A section with `id="waitlist"` sits after the section `#open-source` and before the footer. The footer navigation gains the link `Waitlist`. The header and the hero are unchanged.
- `src/landing/waitlist.ts` posts with `fetch` to `${NODE_URL}/v1/waitlist`, where `NODE_URL` is the value of `site.config.ts` and `''` means the same origin (ARCHITECTURE 5.10). A node on another origin lists the site's origin as a `--cors-origin`. Without JavaScript the form does not submit.
- While the stamp is computed the button shows its working text (Words below) and is disabled.
- The page checks the address with the browser's own email rule before it posts.
- Success and error lines appear in an `aria-live="polite"` region.
- `site.config.ts` gains `WAITLIST`: `'node'`, `'github'` or `'off'`. `'node'` shows the form. `'github'` shows the link of section 8.7. `'off'` shows nothing.

Words

| Element | Text |
|---|---|
| Heading | Join the waitlist |
| Field label | Email |
| Placeholder | none |
| Button | Join |
| Notice under the button | We will email you when Niscoa opens, then delete your address. Then the link Privacy. |
| Removal link | Remove my email |
| Button in remove mode | Remove |
| After joining | You are on the list. |
| After removing | If it was on the list, it is gone. |
| Bad address | Check your email address. |
| Button while working | Joining. In remove mode: Removing |
| `invalid_stamp` | Check the clock on your device. |
| HTTP 429 | Too many tries. Try again later. |
| Anything else | Something went wrong. Try again later. |
| Footer link | Waitlist |

"You are on the list." is true for a new and for a known address, so it reveals nothing.

### 8.6 Privacy page, launch email and deletion

The privacy page is `/privacy`, a static page. Words in square brackets are filled in by the owner.

```
Privacy

The waitlist
We keep your email address, the day you joined, and which version of this page you saw.
We use it for one thing: to tell you when Niscoa opens.
We may first write once to ask if you still want this.
Then we delete the whole list.
If Niscoa has not opened by [date], we delete the list anyway.

Who keeps it
[Name], [contact email].
No one else gets your email. We do not sell it or share it.

How it is kept
We do not use cookies. We do not track you.
We do not store your IP address. The server holds it in memory for up to one hour to limit abuse.

Your choices
To leave the list, use "Remove my email" on the home page, or write to [contact email].
You can ask what we hold about you.
You can complain to the data protection authority where you live.
```

- The line "Your email is locked with a key that is not on the server." is added under "How it is kept" only after sealing is in use.
- "We do not store your IP address." is true only when no proxy or host in front of the node keeps address logs. The owner confirms this for the chosen host before the page goes live (open item 35).

At launch

1. The owner runs `export` on their own computer.
2. When owner decision 16 calls for it, the owner first runs the confirmation step below.
3. The owner sends the launch message by one of two methods (owner decision 16).
   - Own mailbox, the default. The owner sends from the mailbox's normal web or mail program, with no script and no extra credential. Such a program cannot set custom headers, so the message carries no `List-Unsubscribe` header. Each message goes to one person, or to many in `Bcc` only. No message shows one person's address to another. Gmail personal accounts allow 500 recipients per message and 500 emails a day (https://support.google.com/mail/answer/22839). A list larger than that takes days, or a sending service.
   - Sending service. One message per person. Each carries its own link `<public-origin>/v1/waitlist/unsubscribe/<removeToken>` in the header `List-Unsubscribe`, together with the header `List-Unsubscribe-Post: List-Unsubscribe=One-Click` (RFC 8058). `<public-origin>` is the node's `--public-origin` (section 8.2).
   - With either method the body says how to leave: use "Remove my email" on the home page, or answer the message. The message asks for no key, no phrase and no signature.
4. Batches. The owner sends at most 200 addresses a day (proposal). After each batch the owner counts bounced messages and complaints. A complaint is a spam report the sending service shows, or a reply that says the person never joined. When bounces pass 5 % of a batch, or complaints pass 0.1 % of a batch (proposals), the owner stops and runs the confirmation step for every address not yet sent.
5. The unsubscribe route stays up for at least 30 days after the last message.
6. The owner runs `purge`.

Confirmation step. The owner sends a short message that asks each person to answer it to stay on the list. It asks for nothing but an answer: no key, no phrase, no signature. Every address with no answer after 14 days (proposal) is deleted with `remove`. Only those who answered get the launch message. This is the fallback of owner decision 16.

Known limits, stated plainly. There is no confirmation at signup, so anyone can add or remove any address. Joining sends no mail, so the form cannot mail anyone at once. The harm comes at launch, and it is larger than one unwanted email.

- Someone can fill the list with the addresses of real people. Without the stamp and the /48 limit, a holder of one IPv6 /48 has 65 536 /64 prefixes, so the per-address limit does not bind and only the node limit of 1 000 joins an hour does. Real joins would then fail every hour, and the record cap of 100 000 would close the list for good in about 100 hours.
- At launch the owner would then mail up to 100 000 people who never asked, from the owner's own mailbox, with no proof of consent. Spam complaints can get the owner's mailbox and domain blocked. Email and data protection law may apply (open item 34).
- The stamp, the /48 limit, the batches and the confirmation step reduce this. They do not remove it. A sender with many devices and much time can still add addresses that are not theirs.

### 8.7 Without a public node

The waitlist needs a node that the public can reach. When the owner runs none, `WAITLIST` is `'github'`. The section then shows the heading "Follow the launch" and one link, "Watch releases on GitHub", to the repository. Niscoa collects nothing. The visitor needs a GitHub account.

## 9. Security

The software is unaudited. This section says who can do what, what limits the damage, and what stays at risk. It adds to PROTOCOL 11 and does not replace it.

### 9.1 Threat model

| Attacker capability | Can | Cannot | Mitigation and residual risk |
|---|---|---|---|
| Whoever serves the web app: the host, or anyone who takes over the host, the build, the domain name or the certificate | Serve other code. That code reads the Bitfinex key and secret when they are typed or when the vault opens. It places and cancels any order the key allows, margin and derivatives orders included, with no limit of this document. It can take value out of the account by trading against the attacker's own orders in a thin market. It shows false figures and hands a connected wallet any request. | Withdraw from Bitfinex or move funds between Bitfinex wallets with a key that has no such permission. That limit is set and enforced at Bitfinex. Move wallet funds without an approval in the wallet. Read the keys of an outside wallet. | Open source. No script from another origin. A key that cannot withdraw. A small account. The wallet's own prompt. Release hardening is owner decision 15. Residual: everything the key can trade, in every wallet of the account, and everything the user approves in the wallet. No check inside the app can detect this case, because the checks are part of the served code. |
| A malicious package in the page bundle | Everything the page can do: read what is typed, change what is shown, call a wallet's provider without the gate, ask the worker to preview and place orders, read and write `localStorage`. In `session` mode, pass an empty tally at the first connect in a new worker, after a reload or a wallet `lock`. In `vault` mode, drop the `vault` events or put back an older vault file. | Read the secret from the worker's memory. Exceed, for the life of one worker, the per-order, open-order, rate and 24 hour limits the worker enforces. The tally of the rate and 24 hour rules holds across a disconnect and a new connect in the same worker (section 4.15). Raise a limit through `bfx.setPolicy` without the wallet password. Fetch from a host the policy does not name. | Section 9.4. Few dependencies (section 3.5). The policy of section 9.2. Residual: a script that is present while a key, a secret or the wallet password is typed has them. It can send data out through any `connect-src` host that stores what a caller sends, or by sending the page to another address (section 9.2). In both modes the 24 hour rule in a new worker, after a reload or a wallet `lock`, is held by the page (section 4.15). In `vault` mode a script that withholds or replaces the vault file makes the first open in a new worker, after a reload or a wallet `lock`, count only an older sealed tally, and an older file brings back higher limits the user later lowered and the earlier dead man switch setting. The limits of the Wallet venue live on the page and can be changed. |
| A malicious crate in a wasm package (`niscoa-wasm`, `niscoa-guard-wasm`) | Read the key and secret, and the Niscoa entropy. Write any frame to the authenticated socket, outside every limit. Declare JavaScript imports, such as `fetch`, `WebSocket` or reflective access through `js-sys`, which wasm-bindgen writes into the worker's or the page's script. Send the secret out through a `connect-src` host that stores what any caller sends (section 9.2), without navigating anywhere. | Withdraw with a key that passed the gate. Import a browser function that is not on the committed allow-list without failing CI (section 9.4). | No new crate for the Bitfinex session (section 3.5). `Cargo.lock` is committed and builds use `--locked`. The import allow-list check and the review of crates that use `web-sys` or `js-sys` (section 9.4). Residual: a crate that hides its sending inside an allowed import, or a defect in the check. Then the secret is gone, and every wallet the account can trade from (exchange, margin and derivatives) can be traded away. |
| A wrong or malicious answer from a router or API (CoW, Jupiter, Raydium) | Quote a bad price. Return data that would pay someone else, set an approval, add a fee or add an instruction. Answer late or not at all. | Get such a request to the wallet. Ethereum: Niscoa builds every request itself from fixed templates and takes only numbers from a quote (sections 6.8 and 6.9). Solana: Niscoa compiles Jupiter's instructions after checking each one and every account position of the swap instruction, and checks a Raydium transaction byte by byte and by simulation (sections 7.5 and 7.6). A quote that is more than the allowed distance below the reference is refused. | The guard, the reference price, the simulation. Residual: a price that is worse by less than the allowed distance. A Raydium swap instruction is opaque, so simulation is the only check on it. When it buys SOL and the RPC's simulated state does not take the fee, that check accepts up to the network fee less than the minimum (section 7.6, open item 41). In basic mode on Solana, the static checks are the only check: check 6 of section 7.5 alone decides where Jupiter's output goes. On Solana mainnet with no second price, a wrong Jupiter quote is checked only by the user, up to the basic-mode value per swap (section 7.2). A defect in the guard. |
| A lying RPC endpoint | Return a false balance, allowance, quote or simulation. Hide a receipt. Report a block height that is behind. | Ethereum: deceive a guarded read without controlling both sources at once. Move the chosen block by more than `maxHeadGap` blocks, or to a block older than 60 s (section 6.3 rule 2). Change or send a transaction: the wallet sends. Lower the minimum output: it is in the signed bytes and enforced on chain. | Two sources at one block. Residual: one lying source can still choose among the last `maxHeadGap` blocks. Solana full mode has one RPC, the one the user chose. A lying one can make a simulation pass. Basic mode has no simulation at all. |
| A malicious token | In general: keep part of a transfer, block selling, hook into transfers, imitate a known name. | Be traded here. The first release offers pinned tokens only, by address. | The pinned registry, the decimals and mint checks, the token policy of section 7.3, the transfer check in simulation. Residual: the issuer of a pinned token can freeze or pause it. A wrong registry entry. |
| A stolen Bitfinex key and secret, by any path | Place and cancel orders on the account from anywhere, with no Niscoa limit. The "never sent" rules of section 4.8 bind Niscoa's encoder, not a thief: with Orders write a thief can also place margin and derivatives orders. Trade the balances away at bad prices. Read balances and orders. | Withdraw, transfer between wallets, or change settings: the gate accepts no key that can. Use the key from another address when the user set an IP list for it at Bitfinex. | The gate, which runs at every connection. A small account or a sub-account. Empty margin and derivatives wallets (section 10.4). Deleting the key at bitfinex.com stops it at once. Residual: every wallet the account can trade from: exchange, margin and derivatives. |
| A stolen device, browser profile or vault file | `vault` mode: with the vault file and the keystore file, guess the wallet password offline at Argon2id cost (PROTOCOL 11), then open the vault. With the phrase, open the vault directly. On an unattended, connected session: trade inside the limits until the idle lock. | `session` mode: find a key in storage. None is stored. Open a vault file without the phrase or the password. | `session` is the default. The idle lock of section 4.2. Residual: the strength of the password. The phrase is the devnet phrase (PROTOCOL 6.1 and 12). Whether `vault` mode is offered is owner decision 4. |
| Someone who can write the browser's storage | Put back an older vault record. The limits, the dead man switch setting and the sealed tally then return to an earlier state. Change the limits and the tally of the Wallet venue. Reset the stored tally of the Bitfinex venue, which in `session` mode resets the 24 hour rule at the first connect in a new worker, after a reload or a wallet `lock`. | Make a vault record that opens: that needs the vault key. Raise a Bitfinex limit above its highest allowed value. | Accepted risk. Whoever can write storage can usually run script on the page, which is the stronger case above. |
| Phishing: a copy of the site on another domain | Collect a Bitfinex key and secret, a Niscoa password or phrase. Ask a wallet for any approval. | Read the storage of the real origin. | Niscoa never asks for a key by email or message. The app never asks for the phrase of an outside wallet. Residual: a user who types a key into a copy. A key that cannot withdraw limits the loss. |
| Phishing: a fake wallet or an extension that imitates one | Announce itself under a known name and icon. Hold whatever keys the user gave it. | Make Niscoa treat it differently: no code branches on a wallet's name. | The duplicate line of section 5.3. The `rdns` in the details view. No store links and no recommended wallets. Residual: Niscoa cannot tell a real wallet from a fake one. |
| Phishing: a fake launch email | Send a message that looks like the launch notice, with a link to a copy of the site. | | At most two real messages are sent: an optional confirmation that asks only for a reply, and the launch message. Neither asks for a key, a phrase or a signature (section 8.6). Residual: a forged sender. The owner sets up SPF, DKIM and DMARC for the sending domain before the message goes out. |
| Cross-site scripting through text from outside | If it happens: everything a page script can do. | Run as an inline script or through `eval`: the policy allows neither. | Every text from outside is rendered as text and never as markup: wallet names, Bitfinex texts, API error messages, token names. Such text is cut at 200 characters (proposal). Icons are data images only (section 5.3). Nothing from an address or a query string is rendered. Residual: a defect in Niscoa's code or in the user interface library. |
| A browser extension with access to the page, a compromised wallet included | Read and change the page: capture what is typed, alter the review step, replace a provider, read storage. The policy does not bind it. | | None in the app. The setup pages advise a browser profile with no extension except the wallet. A key that cannot withdraw. Residual: everything the key can trade and everything the wallet signs. |
| A wrong venue label, by defect or by attack | Make a person send a real order while they believe it is simulated. | | One registry for badge text. The money class fails toward `real`. The review step of a Bitfinex order comes from the worker, with the mode and user id of the session. Paper orders and Bitfinex orders share no code path after the ticket. The market files of live and paper accounts share no symbol. A key that rule 1 of section 4.12 finds to be live is closed on the probe in a build for paper accounts only. The probe carries no dead man switch, so that account's orders stay as they were. The tests of section 11.3. Residual: the paper account rule rests on currency names (section 4.12). A session labelled test can trade test pairs only. If a live account can show only `TEST` currencies in its first snapshot (open item 6), a build for paper accounts only infers a paper account and arms the switch on it. A later currency without `TEST` then closes the armed connection, and Bitfinex cancels every open order of that live account (section 4.12 rule 7). |
| A defect in Niscoa's own order or swap code | Send a wrong side, price or quantity. Build a wrong request. | Send an order twice: no path sends again. | The limits of section 4.15. The ticket, which binds the reviewed order to the sent frame. The guard's check of its own builds. Simulation. Exact approvals. The pause file. Residual: a loss up to the limits per order and per day, and more when the limit code itself is wrong. |
| Another tab, program or person that uses the same Bitfinex key | Break the nonce order, so that connections fail with `10114`. Place orders that count toward no Niscoa limit. With the dead man switch on, lose its orders when the Niscoa tab closes. | | One leader tab (section 4.17). The advice to make a key for Niscoa alone. Orders placed elsewhere are marked. |
| A network attacker between the browser and a host | Block or delay a connection. With the dead man switch on, a blocked socket makes Bitfinex cancel the user's orders. | Read or change traffic: every connection uses TLS. | Residual: a swap or an order that cannot be sent in time. |
| Bitfinex changing, limiting or suspending its API or an account | Stop the venue without notice. | | A decoder that drops what it does not know and never guesses. Orders can always be handled at bitfinex.com. Residual: the user's funds are at Bitfinex and carry Bitfinex's own risk. Niscoa does not reduce it. |
| Others who trade ahead of a swap | Take up to the slippage of a swap sent through a public mempool. | Take more than the signed minimum allows. | The CoW route first on Ethereum. The slippage range. The line of section 6.12. |
| A break-in at the node that keeps the waitlist | Read the stored addresses until sealing is in use. Read new addresses as they arrive. Test a guessed address. Delete or change records. | Reach a key, an order or a balance: the node has none. Send mail as the owner: the node holds no mail account. | Three fields per person and nothing else. The list is deleted after the launch message. Sealing (section 8.3). Residual: the addresses themselves, until they are sealed. |
| Abuse of the waitlist form | Add other people's addresses, many of them. With one IPv6 /48 and no stamp, fill the node limit every hour and reach the record cap in about 100 hours, which closes the list. | Learn whether an address is on the list. Make Niscoa send mail by joining. Add addresses without paying the stamp's work for each. | The stamp, the limits per address, per /48 and per node, and the hidden field (section 8.2). Sending in batches with a stop rule, and the confirmation step (section 8.6). Residual: at launch the owner can mail many people who never asked, from the owner's own mailbox, with no proof of consent. Complaints can get the mailbox and the domain blocked. Legal exposure (open item 34). |

### 9.2 Content-Security-Policy

The node sends one of two policies with every response from `--web-dir`.

| Response | Policy |
|---|---|
| an HTML document outside `/app/` (the landing page, the privacy page) | the site policy: the policy of ARCHITECTURE 5.10, unchanged |
| every other response: the app document, scripts, the worker script, the wasm files | the app policy: the same directives with a longer `connect-src` |

A policy on a response that is neither a document nor a worker script has no effect. Sending the app policy with all of them is the simple rule, and it covers the worker.

`connect-src` of the app policy. `scripts/build-csp.mjs` builds it from the build flags (section 3.4) and the registries. No host is written by hand.

| Source | Purpose | Present when |
|---|---|---|
| `'self'` | the node under `/v1`, the pause file | always |
| `wss://api-pub.bitfinex.com` | public market data | always |
| `wss://api.bitfinex.com` | the authenticated socket of the worker | `bitfinex` is in either flag |
| `https://api.cow.fi` | CoW quotes and orders | `evm` is in either flag |
| the `rpc` entries of every enabled chain of `chains.evm.json` | chain reads | per chain |
| `https://api.jup.ag` | Jupiter | `solana` is in `VITE_NISCOA_REAL_VENUES` |
| `https://transaction-v1.raydium.io` | the second price | `solana` is in `VITE_NISCOA_REAL_VENUES` |
| the `rpcHosts` of `solana.json`, each as `https://` and the host | the user's own Solana RPC | `solana` is in `VITE_NISCOA_REAL_VENUES` |
| `https://transaction-v1-devnet.raydium.io`, `https://api.devnet.solana.com` | Solana devnet | `solana` is in `VITE_NISCOA_PUBLIC_TEST` |
| the node's origin, as `https` and `wss` | a node on another origin | `NODE_URL` is set (ARCHITECTURE 5.10) |

The app policy of a build with all three families enabled for Ethereum, Sepolia, Solana mainnet and Solana devnet, before any `rpcHosts` entry:

```
default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:;
font-src 'self'; worker-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';
connect-src 'self' wss://api-pub.bitfinex.com wss://api.bitfinex.com https://api.cow.fi
  https://ethereum-rpc.publicnode.com https://eth.drpc.org https://ethereum-sepolia-rpc.publicnode.com
  https://api.jup.ag https://transaction-v1.raydium.io https://transaction-v1-devnet.raydium.io https://api.devnet.solana.com
```

How the node gets it

```json
{ "v": 1, "site": "default-src 'self'; ...", "app": "default-src 'self'; ..." }
```

- The build writes this file as `dist/csp.json`. The node reads `<web-dir>/csp.json` when it starts. Without the file both policies are the policy of ARCHITECTURE 5.10.
- The node MUST refuse to start when the file is present and one of these fails: `v` is 1. `site` equals the policy of ARCHITECTURE 5.10. Every directive of `app` other than `connect-src` equals that policy. Every `connect-src` source of `app` is `'self'`, or `https://` or `wss://` followed by a host name and an optional port, with no wildcard and no path.
- A loopback source (`http://127.0.0.1:<port>` or `ws://127.0.0.1:<port>`) is accepted only when the node itself listens on a loopback address. Test builds use it for the simulator and the local chains.
- The node serves `/live.json` with `Cache-Control: no-store`.
- A separate static host MUST send the same two policies and the same header for `/live.json`.
- The Vite development server sends no policy (ARCHITECTURE 5.10).

Tests

- A unit test of `build-csp.mjs`: every host of every enabled registry entry is in the policy, and no other host is.
- A browser test with the built app served by the node: a `fetch` and a `WebSocket` to a host outside the list fail on the page and in the worker.

What the policy does not do

- It does not protect against the host (section 9.1).
- It does not bind a browser extension. A wallet extension makes its own network calls outside the policy.
- It does not stop a script from sending the page to another address.
- It does not stop data from leaving through an allowed host. Every `connect-src` host that stores what any caller sends, where others can read it, is a way out for a secret: a router API that stores documents a caller uploads (for example CoW's app-data documents, open item 14), `eth_sendRawTransaction` on a public RPC endpoint, which puts data on a public chain, and a devnet transaction with a memo sent to the node under `'self'`. A script on the page and a crate in a wasm package can use them. The policy limits where data goes. It does not keep a secret in.
- Open: which policy a browser applies to a module worker, the document's or the one sent with the worker script (open item 36). The rule above gives the same answer in both cases. Once the item is settled, the worker script gets a narrower policy of its own, whose `connect-src` holds only what the worker needs: `wss://api.bitfinex.com`, and `'self'` only if the worker fetches its wasm file itself. This is a condition of gate G1 (section 13.2).

### 9.3 Safety rails

Each rail limits what a defect can cost. The column "Held by" says where the rail lives. A rail on the page is weaker than a rail in the worker, because any script of the page can change it.

Bitfinex venue

| # | Rail | Held by | Section |
|---|---|---|---|
| B1 | A key that can withdraw, transfer or change settings is refused. The check runs at every connection. | the worker, and Bitfinex's own permission system | 4.5 |
| B2 | Spot only. The encoder has no code path for a margin type, a leverage field or a hidden order. | the worker | 4.8 |
| B3 | Limits per order, per 24 hours, on open orders and on order rate. None can be switched off. | the worker, for its whole life. Its tally holds across a disconnect and a new connect in the same worker. The 24 hour rule in a new worker, after a reload or a wallet `lock`: the page, in both modes. In `vault` mode the sealed tally resists a script that edits the tally it passes, not one that withholds or replaces the vault file. | 4.15 |
| B4 | A price band against the live book | the worker, with a book top from the page | 4.15 |
| B5 | A review step for every order. Above a set value the quantity is typed again. | the page and the worker | 4.15 |
| B6 | A ticket that binds the reviewed order to the frame that is sent. It is valid once and for 30 000 ms. | the worker | 4.15 |
| B7 | No order is ever sent twice. An order with an unknown fate is shown as not confirmed. | the worker | 4.9, 4.13 |
| B8 | Self-match protection on every order | Bitfinex | 4.8 |
| B9 | The dead man switch, on by default | Bitfinex | 4.14 |
| B10 | Raising a limit needs the wallet password. In `session` mode limits cannot rise. | the worker. A page script that puts back an older vault file brings back the limits that file held (section 4.15). | 4.15 |
| B11 | The credential is zeroized on lock, on refusal and after 1 800 000 ms without input, with a warning one minute before. | the worker | 4.2 |
| B12 | One leader tab per browser | the page | 4.17 |
| B13 | The socket address is compiled into the wasm package. The worker takes no address from a message. | the worker | 3.3 |
| B14 | A package without `bitfinex-live` closes a session on a live account. | the worker | 4.12 |
| B15 | Live and paper accounts have separate market files. | the worker | 4.12 |
| B16 | Cancel controls stay available under the pause file and outside every limit. | the worker | 4.10 |
| B17 | The dead man switch is sent only on an armed connection, after the gate, the mode check and any confirmation of a new badge. A refused key, a key that section 4.12 finds to be live in a build without a live path, and a read-only key never arm it. | the worker | 4.4, 4.6 |
| B18 | A connection budget below both of Bitfinex's connection limits, and a retry sequence that does not reset on a socket that drops at once | the worker | 4.6 |
| B19 | An order that left the book during a gap is shown as not confirmed, never as cancelled | the worker | 4.13 |

Wallet venue

| # | Rail | Held by | Section |
|---|---|---|---|
| W1 | Pinned chains, contracts, programs and tokens. Nothing is found by name. | the guard | 6.1, 7.1 |
| W2 | The guard builds or checks every request a wallet sees. A denial cannot be overridden. | the guard | 6.8, 7.5 |
| W3 | One module calls the wallet. It accepts only a step the guard returned and checks its hash. | the page, and a source check in CI | 6.8 |
| W4 | Approvals for the exact amount, to a pinned spender, with a way to remove them | the guard | 6.7 |
| W5 | Signature kinds that are never requested | the guard and the gate | 6.7 |
| W6 | The output always goes to the user's own address. | the guard | 6.9, 7.5 |
| W7 | A minimum output in the signed bytes, enforced on chain | the guard and the chain | 6.5, 7.5 |
| W8 | A reference price from a second source | the guard | 6.5, 7.2 |
| W9 | Two sources at one block for every read a signature depends on. The two heights differ by at most `maxHeadGap`, and the block is less than 60 s old. After each receipt of the flow, a new block no lower than that receipt's. | the page and the guard | 6.3 |
| W10 | Simulation before every transaction. Solana: in full mode. | the guard, with results from RPC | 6.9, 7.6 |
| W11 | A check of the real result after a Solana swap | the guard | 7.6 |
| W12 | A slippage range, price impact stops, and value limits per swap and per 24 hours | the page | 6.12, 7.9 |
| W13 | Terms never get worse without a new confirmation. Nothing is retried by itself. | the page | 6.10, 6.12 |
| W14 | A change of account or chain in the wallet ends the flow. | the page | 6.10 |
| W15 | A lower value limit in basic mode, and on Solana mainnet when there is no second price | the page | 7.2, 7.9 |
| W16 | Exact command templates for the Universal Router, and an account table for every accepted Jupiter route variant | the guard | 6.9, 7.5 |
| W17 | The chain id is in every transaction the gate hands to an Ethereum wallet, and is read again just before the call | the gate | 6.8 |

All venues

| # | Rail | Held by | Section |
|---|---|---|---|
| A1 | Venue badges, the `REAL MONEY` strip and venue names on buttons | the page | 2 |
| A2 | No automatic connection. A page load never ends on a real venue that is ready. | the page | 2.2, 5.3 |
| A3 | A notice before the first use of a real venue | the page | 10 |
| A4 | A real venue is in a build only when its flag names it. The default build has none. | the build and CI | 3.4 |
| A5 | The pause file | the page, with a file the owner publishes | 3.4 |
| A6 | A policy that names every host the app may reach | the browser | 9.2 |
| A7 | No analytics, no error reporting service, no log that holds a key, an order or a balance | the build | 1.2 |

### 9.4 Supply chain

Rules for the web app

1. Exact versions in `web/package.json`. The lockfile is committed. Installs use `--frozen-lockfile`.
2. pnpm settings: `minimumReleaseAge` of 10 080 minutes for the whole lockfile, direct and transitive packages alike, so that `@wallet-standard/features` and every other package the wallet packages pull in are covered. An exception, for example an urgent security fix, is a reviewed entry in `minimumReleaseAgeExclude`. `trustPolicy: no-downgrade`. `blockExoticSubdeps` on. Build scripts of dependencies stay blocked unless listed.
3. CI runs `npm audit signatures`. The three wallet packages carry npm provenance. Provenance ties a package to a source commit and a build. It does not show that the code is harmless.
4. A person reads the full diff of every upgrade of a wallet package before it is merged. They are a few kilobytes.
5. No script, style, font or image from another origin (ARCHITECTURE 5.10). No wallet or connector script from a content delivery network.
6. The connect code and the guard stay out of the worker. The worker bundle imports the wasm package and nothing from `node_modules`. A check in CI reads the built worker file and fails otherwise.
7. The packages of section 3.5 that are forbidden stay forbidden. A check in CI reads the lockfile for them.

Rules for Rust

1. `Cargo.lock` is committed. Every build and test uses `--locked`.
2. The Bitfinex session and the vault add no crate. A new crate in any of the crates of section 3.1 needs a review of its source and a note in the pull request.
3. The alloy crates are used only when they pass the open item of section 3.5.
4. Import allow-list. A wasm module reaches the network only through JavaScript imports, and wasm-bindgen writes any import a crate declares into the glue script. A CI check reads the import section of the built `niscoa-wasm` (every feature set of section 3.4) and `niscoa-guard-wasm` files. It fails unless every import is on a committed allow-list, `web/wasm-imports.allow`. The list holds wasm-bindgen's own glue imports and the few browser functions the crates need, such as `crypto.getRandomValues`. It MUST NOT hold `fetch`, `WebSocket`, `XMLHttpRequest`, `importScripts`, `eval` or `Function`, nor a reflective import: `Reflect.get`, `Reflect.apply`, `globalThis`, `Function.prototype.call` or `Function.prototype.apply`. Import names carry a hash suffix. The check compares them without it, and also reads the glue script to see what each import calls. Adding an entry needs a reviewed pull request.
5. A crate in these two packages that depends on `web-sys` or `js-sys`, directly or not, needs a named review of what it imports. `cargo tree` in CI lists such crates, and the list is committed, so a new one shows in the pull request.

Release (owner decision 15)

- Reproducible builds, a published hash of every release file, and who signs a release.
- These let a careful user compare what the site serves with the source. They do not protect a user who does not compare.

### 9.5 What remains at risk

Stated plainly. The notices of section 10 say the same in fewer words.

1. The website can serve other code. Then every check in this document is gone. What is left is the permission of the Bitfinex key, which is enforced by Bitfinex, and the prompt of the outside wallet.
2. A Bitfinex key that can trade can lose every wallet the account can trade from, without a withdrawal: by bad trades, or by trades against an attacker's own orders. Niscoa sends spot orders only, but a thief or a hostile page with the key can also place margin and derivatives orders. Empty margin and derivatives wallets, or a sub-account, limit this.
3. A bug in Niscoa can send a wrong order or build a wrong swap. Bitfinex treats every order sent with the user's key as binding. A swap on a chain cannot be undone. Niscoa holds no funds and can return nothing.
4. The limits bound a mistake. They do not bound an attacker who has the key, or a script on the page for the Wallet venue. For the Bitfinex venue, a script on the page can weaken the 24 hour rule in a new worker, after a reload or a wallet `lock`: in `session` mode it can empty the tally, in `vault` mode it can bring back an older vault file with its older tally and older limits.
5. The price band and the review step use numbers that pass through the page. A page that lies defeats them.
6. Any extension with access to the page can read and change it.
7. A simulation shows one possible future. The chain can differ when the transaction lands. On Solana the simulation rests on one RPC.
8. In basic mode on Solana, Niscoa checks the bytes and nothing else. The wallet's own preview is the only test of the effect.
9. Public RPC endpoints, the CoW API, Jupiter and Raydium promise nothing to Niscoa or its users. Each can fail, change or refuse service.
10. The issuer of a stablecoin can freeze an address.
11. With the dead man switch on, a lost connection or the idle lock cancels the user's orders, also orders placed elsewhere on that account. With it off, orders stay open while nobody watches.
12. The Bitfinex socket has no history. After a gap Niscoa may not know what happened to an order. It shows such an order as not confirmed. The balances are right. The story of the order is at bitfinex.com.
13. Whether Bitfinex's API terms allow this kind of application is not settled (section 4.20). Bitfinex can suspend API access.
14. In `vault` mode a real-money credential is protected by a phrase that is also used on the devnet.
15. Nothing here has been audited. The tests of section 11 show that the code does what this document says. They do not show that this document is right.
16. Data can leave through an allowed host. A script on the page or a crate in a wasm package that holds a secret can send it out through a host that stores what any caller sends (section 9.2).
17. The waitlist can be filled with other people's addresses. At launch the owner can then mail people who never asked (section 8.6).

## 10. What users are told

### 10.1 Before the first use of the Bitfinex venue

The notice opens when the user first chooses Bitfinex in the venue switch, before the setup page. It is a full panel, not a toast.

Words, build with a live path

| Element | Text |
|---|---|
| Title | Real money |
| Line 1 | Your orders go from this browser straight to your Bitfinex account. |
| Line 2 | Every order you send is binding. |
| Line 3 | Niscoa never holds your money or your key. |
| Line 4 | Niscoa is not audited. A bug can lose money. |
| Line 5 | Whoever controls this site or this browser can trade with your key. |
| Line 6 | Use a key that can trade and cannot withdraw. |
| Line 7 | Keep only what you are ready to trade in that account. |
| Line 8 | Niscoa is not part of Bitfinex. |
| Checkbox | I am allowed to use Bitfinex where I live. |
| Button | I understand |
| Second button | Back |

Words, build for paper accounts only

| Element | Text |
|---|---|
| Title | Bitfinex test |
| Line 1 | This version works with Bitfinex paper accounts only. |
| Line 2 | No real money moves. |
| Line 3 | Niscoa is not part of Bitfinex. |
| Button | Continue |

- "I understand" is disabled until the box is ticked. The box is never ticked in advance.
- The app does not check where a user lives and cannot. The checkbox is the user's own statement (section 4.20).

### 10.2 Before the first use of the Wallet venue

The notice opens when the user first chooses Wallet in the venue switch on a build with a mainnet chain.

Words

| Element | Text |
|---|---|
| Title | Real money |
| Line 1 | Swaps go from your wallet to the network. |
| Line 2 | A swap cannot be undone. |
| Line 3 | Niscoa never holds your money or your keys. |
| Line 4 | Niscoa is not audited. A bug can lose money. |
| Line 5 | Niscoa checks each swap before your wallet opens. The checks can miss things. |
| Line 6 | Read what your wallet shows before you approve. |
| Line 7 | You can pay a network fee even when a swap fails. |
| Line 8 | The issuer of a token can freeze it. |
| Button | I understand |
| Second button | Back |

On a build with test networks only, the notice has the title "Wallet test" and two lines: "This version swaps on test networks only." and "Test tokens have no value."

### 10.3 Saving the Bitfinex key

The setup page offers the two modes of section 4.2 as two radio buttons. The first is selected.

Words

| Element | Text |
|---|---|
| Choice 1 | Ask for the key each time |
| Under choice 1 | Nothing is saved. |
| Choice 2 | Save the key in this browser |
| Under choice 2 | Locked with your Niscoa phrase. Anyone with your phrase and this browser can use the key. |
| Choice 2 without an unlocked wallet | Unlock your Niscoa wallet to save the key. |
| Forget control | Forget key |
| After forgetting | Key removed from this browser. It still works at Bitfinex until you delete it there. |

### 10.4 Lines on the setup pages

`/app/venues/bitfinex`

| Element | Text |
|---|---|
| Step 1 | At bitfinex.com, make a new API key for Niscoa only. |
| Step 2 | Turn on Orders read, Orders write and Wallets read. Leave the rest off. |
| Step 3 | Enter the key and the secret here. |
| Tip, other wallets | Keep your margin and derivatives wallets empty, or use a sub-account. |
| Tip, IP list | If your IP address never changes, add it to the key at Bitfinex. |
| Tip, extensions | Use a browser profile with no extensions. |
| Tip, trouble | If anything looks wrong, delete the key at bitfinex.com. That stops it at once. |
| Fees | Niscoa adds no fee. Bitfinex charges its own. |
| Field labels | API key. API secret. |
| Button | Connect |
| Key shown after entry | Key, then the first 8 characters |

`/app/venues/wallet`

| Element | Text |
|---|---|
| Endpoints | Niscoa reads the chain through public servers. They can be slow or down. |
| Sending | Your wallet decides how a swap is sent. A protected network setting in your wallet can stop others trading ahead of you. |
| Extensions | Use a browser profile with no extension except your wallet. |
| Fees | Niscoa adds no fee. The network and the route charge their own. |
| Solana RPC field label | Your Solana RPC address |
| Under the field | With it Niscoa can test each swap first. Without it you get basic checks. |
| Address not on the list | Niscoa cannot use this address yet. |
| Allowances heading | Approvals |
| Allowance control | Remove approval |

### 10.5 Rules for all notices

- The acknowledgement is stored in `localStorage` under `niscoa.live.ack.v1` as `{ "bitfinex": "b1", "wallet": "s1" }`. The values name the version of each notice. A notice whose text changes gets a new version and is shown again.
- The acknowledgement stays in the browser. Niscoa has no record of it.
- A notice cannot be skipped by a link, a query string or a stored layout. A real venue with no acknowledgement of the current version shows the notice and nothing else.
- The lines of sections 10.1 and 10.2 can be read again at any time from the setup pages under the link "Risks".
- No notice, tooltip or help text of a real venue uses the words "safe", "secure", "protected" or "guaranteed" about Niscoa itself.
- No user-facing text of this design names the Safe or promises a main network date.

## 11. Test plan with no real funds

### 11.1 Rules and levels

Rules

1. No automated test uses real funds, a real API key, a real secret or a real seed phrase. The team's agents never do, in any test.
2. No automated test connects to `wss://api.bitfinex.com` with a key. Every authenticated Bitfinex test runs against the simulator of section 4.19.
3. Test keys are made up or made per run: the key fixtures of `niscoa-bfx-sim`, a random EVM key funded on a local fork, a random Ed25519 key funded on a local validator. A made-up secret says so in its text, for example `niscoa-test-secret-not-real`. Anvil's default accounts are public and are not used on a fork of a mainnet.
4. A step marked "owner" is done by the owner in person, with an account and a key that the owner creates and types in. No agent does it, prepares a key for it, or receives its key or its recording.
5. A step marked "person" is done by a human tester, with fresh throwaway wallets that hold test assets only. Their phrases are never written into the repository and never typed into Niscoa.
6. A read-only call to a public mainnet API MAY use a random address that holds nothing. It never signs.
7. No test loads Bitfinex or a router with traffic. Bitfinex's API terms forbid vulnerability and penetration testing (section 4.20).

Levels

| # | Level | Tool | What it proves | What it cannot prove | Runs |
|---|---|---|---|---|---|
| 1 | Unit and property tests | `cargo test` with `proptest` (already in the workspace), `pnpm test` (vitest) | Encoders, decoders, the gate, limits, state machines, the checks of both guards, the vault format, the waitlist rules, the label registry | Anything across a network | CI, every change |
| 2 | Simulator | `niscoa-bfx-sim`, in process for Rust tests and as a server for browser tests | The Bitfinex venue end to end: auth, gate, orders, cancels, reconnects, faults, the dead man switch, the leader tab | That Bitfinex behaves as its documents say | CI, every change |
| 3 | Browser tests | `puppeteer-core` (already a dev dependency of `web/`) with a local Chrome, against the test build of section 11.3 | Labels, notices, review steps, the gate module, mock wallets, the Content-Security-Policy | Real wallet extensions | CI, every change |
| 4 | Local EVM fork | Anvil, forking a mainnet at a chosen block from a keyless public endpoint. A random key per run, funded with `anvil_setBalance` and `anvil_dealERC20`. | The Uniswap route end to end, approvals with the zero-first rule, Permit2, removal of an approval, a token that keeps part of a transfer, the guard against mutated requests, `eth_simulateV1` | CoW settlement, real wallet screens, mainnet landing and MEV | CI, nightly, because it reads a public endpoint |
| 5 | In-process Solana | `litesvm` | The templates against the real Token, Token-2022, Associated Token Account and System programs. Mints with each extension of section 7.3. Delegate detection. | Real routes | CI, every change |
| 6 | Local Solana validator | `solana-test-validator` at `http://127.0.0.1:8899` with the mock Wallet Standard wallet | Discovery, `signAndSendTransaction`, refusal, a wallet that changes the transaction, confirmation and expiry | Real routes, real wallets | CI, every change |
| 7 | Solana mainnet fork | Surfpool, pinned by release or by Docker image digest, never through an install script | The Jupiter route end to end: a real keyless `/build` answer for a throwaway address, funded with Surfpool's cheatcodes, compiled, checked, simulated and sent through the mock wallet | Mainnet landing, priority fee markets, real wallet screens | CI, nightly |
| 8 | Read-only mainnet probes | keyless quote and build calls for a random address that holds nothing | The live answer shapes of CoW, Jupiter and Raydium, browser access, handling of HTTP 429. A change of shape raises an alarm. | Execution | CI, nightly, one call per route |
| 9 | Public test networks | a Bitfinex paper sub-account, Sepolia, Solana devnet | Bitfinex's real socket with test currencies. Real wallet extensions, real sending, a CoW order on Sepolia, Raydium on devnet. | Live Bitfinex accounts. Mainnet prices, liquidity and MEV. | owner (section 11.4) and person (section 11.5), before each gate |
| 10 | Mainnet canary | the owner's own account or wallet and a tiny amount | That one real order or swap lands | Anything general | owner, optional (section 11.7) |

Tools and their versions

| Tool | How it is installed | Pinned by |
|---|---|---|
| Anvil (Foundry) | a Foundry release tarball, never an install script | version tag and a committed SHA-256 of the tarball |
| `solana-test-validator` (Agave) | an Agave release tarball, never an install script | version tag and a committed SHA-256 of the tarball |
| Surfpool | a release tarball or the Docker image | release tag and SHA-256, or image digest |
| Chrome for the browser tests | the CI image | the image digest |

The versions are chosen at the first prototype and committed with the CI configuration. Changing one is a reviewed pull request.

Fork block for level 4. A fork at a block more than about 128 blocks old needs archive state. Whether the keyless public endpoints serve archive state is open (open item 37). Until it is settled, each fork run picks a recent block: the endpoint's latest height minus 10 (proposal). The run records that number in its log. The vectors that must not change from run to run, such as the router's command layouts and the Permit2 event signatures, depend on contract code, not on the block. When the item shows that archive reads work, runs pin one block, kept in the CI configuration and moved forward by a reviewed change. As a second fallback, CI keeps Anvil's fork state as a build artifact (`--dump-state`, loaded with `--load-state`) and makes it again when a run fails to load it.

### 11.2 Unit, property and attack tests

`niscoa-venue-bitfinex`. The client is tested against `SimVenue` in process, as a dev-dependency. The simulator never depends on the client (section 3.1).

| Test | Expect |
|---|---|
| `auth_sig` on the vectors of section 4.4 | equal. Frozen. |
| Nonce, random clock values and stored nonces | strictly increasing, `max(now_ms * 1000, last_nonce + 1)`, never above 2^53 - 1 |
| `parse_caps` on the documentation sample with unquoted keys, the same as JSON, a missing scope, a value of 2, empty text, trailing text | the result of the table of section 4.5 |
| Gate, every combination of `read` and `write` for the scopes of section 4.5 | trade or read-only only for the allowed combinations. Every refusal lists every offending permission. |
| Channel 0 decoder, every row of section 4.7, with extra trailing fields, short arrays, exponent numbers, a null available balance, ids above 2^53 | read, or dropped and counted, as section 4.7 says |
| Random text into `on_text` | no panic. `on_text` never returns an `on`, `oc` or `oc_multi` frame. |
| Encoder, one golden frame per row of the mapping table of section 4.8 | exact text |
| Encoder, random requests | no type without the word `EXCHANGE`, no field of the "never sent" list, no flag but 4096. A buy price never rises and a sell price never falls in rounding. At most `priceSigDigits` significant digits. |
| `preview`, one case per refusal of section 4.15, and pairs of failing checks | the first failing check in table order |
| Tickets: `place` after 30 000 ms, twice, after a newer preview, with a wrong typed quantity | `ticket_expired`, `unknown_ticket`, `unknown_ticket`, `retype_mismatch` |
| Every row of the transition table of section 4.6 | the stated state. No other transition exists. |
| Every path that ends in `Refused` or `venue_live_disabled`: a refused key, a `caps` text that does not parse, a live key with `allow_live` false, each with the switch on | every auth frame the simulator recorded for that run has no `dms` field |
| The same paths, with a second simulator socket of the same user open and an order resting on the account from another source | no `oc` reaches the second socket. The resting order stays open. |
| A paper key with the switch on | two connections. The first auth frame has no `dms`, the second has `dms: 4`. `Ready` only after the second. |
| A paper key with the switch off, and a read-only key with the switch on | one connection. No auth frame has `dms`. |
| The armed connection gives another `userId`, another gate result, or another mode than the probe | `Failed`, `venue_session_changed` |
| A paper session on a later connect cycle whose probe shows a currency without `TEST`, `allow_live` true | `Confirming`. No armed connection until `confirm_mode`. `confirm_mode` with another mode fails. |
| A key whose first `ws` holds a currency without `TEST`, `allow_live` false | `Refused`, `venue_live_disabled`, credential zeroized, no `on` frame ever produced, no `dms` ever sent |
| A paper session that receives a `wu` in `USD` | mode `Live`, alarm `mode_changed`, state `Confirming`, new orders blocked until the user confirms. Cancels work. |
| Reconcile after scripted gaps, dead man switch on and off, orders `sent`, `open` and `part_filled`, including the fault "fill, then drop before `te` and `oc`" | every order missing from the new `os` is `unconfirmed`, with the words of section 4.9 for its earlier state. None is `cancelled`. Nothing is sent again. |
| Flapping: the simulator drops every socket 2 s after auth, for 10 minutes, switch on and off | never more than 4 socket openings in any 15 000 ms nor 14 in any 300 000 ms. The retry sequence does not reset. The simulator never refuses for its own limit. |
| Idle: no `activity` for 1 740 000 ms, then for 1 800 000 ms | the `idle` event at the first time, `Locked` and a close at the second. An `activity` in between cancels both. |
| `place` with `paused` true after a preview with `paused` false | `venue_paused`, nothing sent |
| Limits, the tally: an order, then a new session given the emitted tally (the new worker of section 4.15) | the 24 hour and 5 minute rules count the earlier order |
| Limits, the tally: more than 64 entries | merged as section 4.15 says. The sum of values and of counts is unchanged. No entry moves earlier. |
| Limits, the tally, `vault` mode: a page tally emptier than the sealed one | the sealed entries still count |
| Limits: every highest allowed value, a raise without `password_checked` | nothing goes above the highest value. The raise is refused. |

`niscoa-crypto`, the vault

- Seal then open returns the payload, a payload with 64 tally entries and 128-byte key and secret included. Every reader rejection of section 4.2 gives `invalid_vault`, a `ct_len` of 2 049 included. Any single changed byte of a record gives `invalid_vault`. A record sealed under account index 0 does not open under index 1.
- The vectors `vault/decrypt` and `vault/reject`, and the new rows of `derive/info`, are frozen (section 16.1).

`niscoa-evm-guard`, attack tests. Each build function's allowed output is changed in exactly one way. `check` MUST deny it, with this reason first.

| Step | Change | `DenyReason` |
|---|---|---|
| `approve` | spender is not the pinned spender | `spender_not_pinned` |
| `approve` | amount is 2^256 - 1 | `unlimited_approval` |
| `approve` | amount is `amount_in + 1` | `amount_mismatch` |
| `approve` | `to` is another token | `token_mismatch` |
| `approve` | `value` is not 0 | `value_mismatch` |
| `approve` | the call is `increaseAllowance` or `setApprovalForAll` | `call_not_allowed` |
| `sign_permit2` | domain chain id or verifying contract changed | `domain_mismatch` |
| `sign_permit2` | `spender`, `token` or `amount` changed | `permit_mismatch` |
| `sign_permit2` | `PermitBatch` in place of `PermitSingle` | `type_mismatch` |
| `sign_permit2` | `expiration` or `sigDeadline` beyond the limit | `deadline_too_far` |
| `sign_cow_order` | domain name, version or verifying contract changed | `domain_mismatch` |
| `sign_cow_order` | a field added to or removed from `Order` | `type_mismatch` |
| `sign_cow_order` | `receiver` is someone else | `recipient_not_user` |
| `sign_cow_order` | `buyAmount` below `min_out` | `min_out_too_low` |
| `sign_cow_order` | `sellAmount + feeAmount` above `amount_in` | `amount_mismatch` |
| `sign_cow_order` | `validTo` in the past, or beyond `valid_for_s` | `deadline_passed`, `deadline_too_far` |
| `sign_cow_order` | `kind` is `buy` | `order_not_sell` |
| `sign_cow_order` | `partiallyFillable` is true | `partially_fillable` |
| `sign_cow_order` | a balance field is not `erc20` | `balance_not_erc20` |
| `sign_cow_order` | `appData` of a document with a hook or a partner fee | `app_data_mismatch` |
| `send_swap` | `to` is not the pinned router | `target_not_pinned` |
| `send_swap` | `SWEEP`, `TRANSFER` or `PAY_PORTION` added | `command_not_allowed` |
| `send_swap` | a second `V3_SWAP_EXACT_IN` of `amount_in` | `command_not_allowed` |
| `send_swap` | commands in another order, or `UNWRAP_WETH` dropped from `0a 00 0c` | `command_not_allowed` |
| `send_swap` | `PERMIT2_PERMIT` in a native sale (`0a 0b 00`), or missing in an ERC-20 sale (`00`) | `command_not_allowed` |
| `send_swap` | a command with the flag `0x80` | `allow_revert_flag` |
| `send_swap` | native sale: `WRAP_ETH(T, amount_in)`, then `V3_SWAP_EXACT_IN` with `payerIsUser` true | `payer_mismatch` |
| `send_swap` | ERC-20 sale with `payerIsUser` false | `payer_mismatch` |
| `send_swap` | `WRAP_ETH` recipient `M` or the user | `recipient_mismatch` |
| `send_swap` | `WRAP_ETH` amount above or below `amount_in` | `amount_mismatch` |
| `send_swap` | swap recipient `T` with nothing after it (`0a 00` or `0b 00`) | `recipient_mismatch` |
| `send_swap` | swap recipient `M` in `0a 00 0c`, or `UNWRAP_WETH` to `T` or to another address | `recipient_mismatch` |
| `send_swap` | swap recipient another address | `recipient_mismatch` |
| `send_swap` | `PermitSingle` with another spender, token, amount, expiration, nonce or deadline than the signed permit | `permit_mismatch` |
| `send_swap` | `PERMIT2_PERMIT` signature not the normalized signed one | `permit_mismatch` |
| `send_swap` | `check` given no permit for an ERC-20 sale, or a permit for a native sale | `permit_mismatch` |
| `send_swap` | path reversed, a token swapped, a fee tier not in the registry, three hops | `path_mismatch` |
| `send_swap` | `amountIn` not `amount_in` | `amount_mismatch` |
| `send_swap` | minimum output lowered, in the swap or in `UNWRAP_WETH` | `min_out_too_low` |
| `send_swap` | deadline beyond `valid_for_s` | `deadline_too_far` |
| `send_swap` | `value` not `amount_in` on a native sale, or not 0 on an ERC-20 sale | `value_mismatch` |
| `send_swap` | an input in the layout of another router version, for example with the extra `minHopPriceX36` input | `malformed_request` |
| `send_swap` | trailing bytes after an input | `malformed_request` |
| any | chain id changed | `wrong_chain` |
| any | data that does not decode | `malformed_request` |

| Other test | Expect |
|---|---|
| `check_signature` with a signature of another key, a 6492-wrapped signature, a length other than 65, `r` of 0, `s` of 0, a `v` of 29 | `signer_mismatch`, `contract_account`, `contract_account`, `malformed_signature`, `malformed_signature`, `malformed_signature` |
| `check_signature` with the user's own signature in high-`s` form, and with `v` 0 or 1 | accepted. The returned signature has low `s` and `v` 27 or 28, and recovers to the user. |
| `check_simulation`, `send_swap` selling an ERC-20, with the expected Permit2 `Permit` | accepted |
| the same with an ERC-20 `Approval` from the sold token to Permit2 of `allowance_before - amount_in` | accepted |
| the same with that `Approval` of another value, or to another spender | `unexpected_approval` |
| the same with the `Permit` naming another spender, another amount, or another nonce | `unexpected_approval` |
| the same with no `Permit` | `unexpected_approval` |
| the same with an added Permit2 `Approval`, or a Permit2 `Lockdown`, naming the user | `unexpected_approval` |
| `check_simulation`, a native sale, with any approval event naming the user | `unexpected_approval` |
| `check_simulation`, an approval step, with the expected `Approval` and with a second one | accepted, `unexpected_approval` |
| `check_simulation` with an extra transfer out of the user, less received than `min_out`, a failed call, no answer | `unexpected_transfer`, `output_too_low`, `simulation_failed`, `simulation_unavailable` |
| two answers that differ only in block hash, block number, timestamps, `gasUsed`, JSON field order or number format | accepted |
| two answers that differ in a call's status, in a transfer touching the user, or in an approval event naming the user | `sources_disagree` |
| `pick_block` with heights `h` and `h - 50`, and with `h` and `h - 3` when `maxHeadGap` is 2 | `sources_disagree`, `sources_disagree` |
| `pick_block` with heights `h` and `h - 2` | `h - 2` |
| `pick_block` with heights `h` and `h - 2`, `not_before` `h - 2`, then `not_before` `h - 1` | `h - 2`, then `sources_disagree` |
| `check_block` with two different hashes, two different timestamps, or a timestamp 61 s before the device clock on a `mainnet` chain | `sources_disagree` |
| Random changes to the bytes of an allowed request | `check` denies, or it decodes exactly the original intent |
| EIP-712 hashes, `request_hash` and signer recovery | equal to an independent JavaScript implementation in the test harness, the one the mock wallet uses to sign |
| Universal Router command inputs | frozen as vectors from the Anvil fork at the pinned router version |
| Permit2 event signatures and topics | frozen as vectors from the Anvil fork at the pinned Permit2 address |
| On the Anvil fork: a zero-first approval followed by the swap. A test registry entry pins a token that refuses a new allowance while the old one is not zero, for example USDT. `anvil_setERC20Allowance` sets the user's allowance to Permit2 to a value above 0 and below `amount_in`. The flow runs `approve_reset`, `approve`, the Permit2 signature and `send_swap` through the mock wallet, each transaction mined before the next step. | every guarded read and simulation after a receipt names a block at or above that receipt's. The second approval simulates and lands without a revert. The allowance to Permit2 read before the swap is `amount_in`. The swap simulates and lands, and the balances read after it show at least `min_out` received. |
| On the Anvil fork: the malicious native sale of the first `payer_mismatch` row, run directly against the router with a Permit2 allowance left from an earlier swap | expected: the wrapped coin stays in the router, where `SWEEP` can take it. The template forbids this request whatever the result. |
| `Registry::parse` with a duplicate token, an address with a bad checksum, a missing field | refused |

`niscoa-solana`

| Test | Expect |
|---|---|
| Random bytes into `decode_message` and `decode_transaction` | no panic |
| `decode_message` against `solana-message` 6.0.0 on random valid messages | the same accounts, instructions and lookups |
| Lengths that are not in shortest form, trailing bytes, a version 1 message | refused |
| The output of `compile_jupiter` | a signature count of 1, 64 zero bytes, then a v0 message. Its `transaction_hash` covers exactly these bytes. |
| `check_static` with a legacy transaction, a transaction of 1 233 bytes, two signature slots, a slot that is not zero | `version_not_allowed`, `too_large`, `signer_count`, `malformed_message` |
| One change to an allowed message: an `Approve`, a `SetAuthority`, a transfer to someone else, another fee payer, a program that is not pinned, two compute unit limits, a price above the cap, the user's account taken from a lookup table, a non-zero platform fee, a changed `in_amount`, `quoted_out_amount` or `slippage_bps` | `instruction_not_allowed`, `instruction_not_allowed`, `instruction_not_allowed`, `fee_payer_not_user`, `program_not_pinned`, `compute_budget_invalid`, `fee_over_limit`, `placement_violation`, `platform_fee_present`, `swap_amount_mismatch`, `swap_quote_mismatch`, `swap_quote_mismatch` |
| Jupiter swap instruction, `route` or `route_v2`: `destination_token_account` set to a token account of someone else | `account_not_expected` |
| the same, `destination_token_account` set to none, and set to the user's output token account | accepted, accepted |
| `platform_fee_account` set to any account other than none, in every variant that has it | `platform_fee_present` |
| `shared_accounts_route`: `destination_token_account` set to none, or to someone else's token account | `account_not_expected` |
| A route variant not in the table, and a variant whose IDL has a writable account the table does not name | `account_not_expected` |
| `token_policy` on mints made in `litesvm` with each extension of section 7.3, and with an extension the table does not name | the decision of the table, then `token_blocked` |
| `check_simulation`: a delegate set on a user token account, a new owner on one | `delegate_set`, `delegate_set` |
| `check_simulation`: in the state after, the user's account owned by another program, as after an inner `Assign` made through a program the swap calls, and the user's account holding data, as after an inner `Allocate` | `unexpected_account_change`, each |
| `check_simulation`: a writable token account of the user that is not expected, unchanged | `unexpected_account_change` |
| `check_simulation`: such an account whose balance falls | `unexpected_account_change` |
| `check_simulation`: more input spent | `input_over_spent` |
| `check_simulation`: `loadedAddresses` that differ from the resolved ones, or are missing | `lookup_mismatch` |
| `check_simulation`, SOL sold for USDC: the wrapped SOL account missing before and after, created, funded, synced, swapped and closed to the user by the templates of check 4 | accepted |
| `check_simulation`, SOL sold for USDC: the user's USDC account missing before and created by the template, a first-time output token account. `R` is one rent. | accepted |
| `check_simulation`, USDC sold for SOL: the wrapped SOL account created and closed, `N` rising by `min_out - F` | accepted |
| `check_simulation`, USDC sold for SOL: `N` rising by less than `min_out - F` | `output_too_low` |
| `check_simulation`, USDC sold for SOL: a wrapped SOL account that held a balance before and is closed to the user, and the swap pays less than `min_out` | `output_too_low` |
| `check_simulation`, SOL sold: `N` falling by more than `in_amount + F + R`, also when the wrapped SOL account held a balance before | `sol_over_spent` |
| `check_simulation`: an account missing before that no template of the transaction creates, an expected account missing after that is not the wrapped SOL account, the wrapped SOL account missing after with no `CloseAccount` template, token-account data that does not parse | `account_unreadable`, each |
| `check_static`: a `CreateIdempotent` of the user's token account for a third mint, and that account in the key list | `instruction_not_allowed`, `placement_violation` |
| `check_outcome` on a confirmed USDC to SOL swap that paid less than `min_out` | `Differs` |
| `check_outcome` on a confirmed SOL to USDC swap whose USDC account did not exist before, given the `rent_lamports` of the simulation, and the same swap with `N` falling by one lamport more than `in_amount + F + R` | `AsApproved`, `Differs` |
| `writable_accounts` on messages with writable static keys and writable table addresses | every writable account, in message order, and no other |
| `check_outcome` on a confirmed transaction to which a wallet added a Lighthouse assertion, and on one that received less | `AsApproved`, `Differs` |
| `check_outcome` on a confirmed transaction whose recorded fee is one lamport above `max_fee_lamports`, everything else as approved | `Differs` with `fee_over_limit` |

Router answers fetched for a random address that holds nothing MAY be committed as fixtures. They hold no secret and no Bitfinex data.

Surfpool case (level 7). A real keyless `/build` answer for a throwaway address, with `destination_token_account` set to a token account of a second throwaway address. Expected: `check_static` denies with `account_not_expected`. A test harness that calls `check_simulation` on the same transaction directly, skipping the static checks, gets `output_too_low`, and the fork shows the output in the second address's account.

`niscoa-node`, the waitlist. Tests run through the router without a socket.

| Test | Expect |
|---|---|
| A valid join | HTTP 200, the body `{"status":"ok"}`, one record, `notice` is the current version |
| The same address again, also in other letter case | identical answer, still one record |
| The hidden field filled | identical answer, no record |
| New, repeated and trapped joins | the same status, the same body, the same set of header names, and header values equal except `Date` |
| Remove of a present and of an absent address | answers equal by the same comparison. The record is gone in the first case. |
| A join without `stamp` | HTTP 400 `malformed` |
| A stamp with one zero bit too few, a stamp made for another address, a stamp of two hours ago, a stamp of the next hour | HTTP 422 `invalid_stamp`, nothing stored |
| A stamp of the previous hour | accepted |
| The address in other letter case with the same stamp | accepted: the stamp covers the lookup key |
| Addresses: empty, no `@`, a local part of 65 bytes, 255 bytes in all, spaces inside, a domain label that ends in a dot | HTTP 422 `invalid_email`, nothing stored |
| Broken JSON, a wrong type, a form body, `text/plain`, a body of 1 025 bytes | HTTP 400 `malformed`, nothing stored |
| An `Origin` that is not allowed | HTTP 403 `origin_not_allowed` |
| Behind a proxy: the node listens on `http://127.0.0.1:8787` with `--public-origin https://niscoa.example` and `--trusted-proxy 127.0.0.1`. Joins with `Origin` `https://niscoa.example`, `https://NISCOA.example:443`, a `--cors-origin`, and none. | accepted, all four |
| The same node, `Origin` `http://niscoa.example` and `https://niscoa.example:8443` | HTTP 403 `origin_not_allowed`, both |
| The node started with `--waitlist-dir` and no `--public-origin` | it refuses to start |
| Unsubscribe with an `Origin` that is not allowed | the normal answer: the Origin rule does not apply |
| An `Authorization` header | HTTP 401 `unauthorized` (API 1.4) |
| The sixth request from one address in an hour, then a request from another address of the same IPv6 /64 | HTTP 429 with `Retry-After`, both |
| Requests from 21 different /64 prefixes of one /48 within an hour | the 21st gets HTTP 429 |
| The hourly limit of the node, the record limit | HTTP 503 `unavailable` |
| The node without `--waitlist-dir` | HTTP 404 `not_found` on all three routes |
| Unsubscribe with a known token, an unknown token, a malformed token, and with `GET` | 200, 200, 400 `malformed`, 404 `not_found`. Only the first deletes. No redirect. |
| Restart | records kept. Rate counters start again. |
| Devnet reset: delete `--data-dir` | the waitlist file is untouched |
| Logs during a join and a remove | no address, no lookup key, no token, no client address |
| `export` and `count` while the node runs and writes | every committed record. The node keeps accepting joins. |
| `remove` and `purge` while the node runs | the message of section 8.4, nothing changed |
| `purge` with the node stopped | no records. The file still opens. |
| Random strings into the email check | no panic. The check agrees with the WHATWG rule on every string. |

Web

- `registry.ts`: the badge and money class for every venue and mode. Unknown or empty inputs give `real`.
- `live.ts`: a missing file, broken JSON and another `v` pause every real venue. A `true` flag never adds a venue that the build lacks.
- `build-csp.mjs`: section 9.2.
- Components with a fake `BitfinexClient`: the strip, `document.title`, the ticket buttons and the review step for every `BitfinexMode`, the follower line, the refusal line.
- `WalletHub` with mock providers: two wallets with one name, one `uuid` announced twice, an SVG icon with a script inside (shown only as a data image), an `rdns` that imitates a known wallet.
- Source checks in CI: section 6.8 rule 6, the forbidden packages of section 3.5, the worker bundle of section 9.4 rule 6, the built files of section 3.4, the wasm import allow-list of section 9.4 (Rust rule 4), `npm audit signatures`. Each check has a test that plants a violation in a fixture and expects the check to fail: for the import check, a fixture crate that imports `fetch` through `web-sys`, and one that reaches `Reflect.get` through `js-sys`. For the gate checks, among others, a call of `window.unisat.signMessage` and a `request("signMessage", ...)` on a Bitcoin provider outside `gate.ts`.
- `swap/evm/flow.ts` with mock sources: after a receipt at block `b`, no guarded read or simulation names a block below `b`. While one source still reports a head below `b`, the flow waits, retries once as section 6.3 rule 2 says, and then is in `reviewing`.
- `gate.ts` with the mock Bitcoin provider of `test/mocks/`, announced in both `window.wbip_providers` and `window.btc_providers`: `linkSignBitcoin` returns the base64 BIP-322 simple signature the mock made, and it passes `parse_bip322_text` and `verify_legacy_signature` of `niscoa-wallet` (ARCHITECTURE 3.3).
- `waitlist.ts`: the stamp it makes is accepted by the node's check, for the same `WAITLIST_POW_BITS`, and it posts to `NODE_URL` when that is set.

### 11.3 Browser and label tests

The test build. It cannot reach Bitfinex or a mainnet chain.

```
cargo run -p niscoa-bfx-sim -- --listen 127.0.0.1:8790 --seed 1
cd web
VITE_NISCOA_TEST_VENUES=1 pnpm build:wasm
VITE_NISCOA_TEST_VENUES=1 pnpm build:guard
VITE_NISCOA_TEST_VENUES=1 pnpm build:test     # writes web/dist-test. Only this script accepts the test flags.
cd ..
cargo run -p niscoa-node -- --listen 127.0.0.1:8787 --data-dir ./data-test --web-dir web/dist-test
```

- Anvil listens on `127.0.0.1:8545` and the Solana validator on `127.0.0.1:8899`. Both are `local` chains of the test registries.
- The mock wallets live in `web/test/mocks/`. Each test injects them with `page.evaluateOnNewDocument` and bridges their signing to Node with `page.exposeFunction`. The Node side holds the run's keys and signs with an independent implementation. The mocks can refuse (4001), return a high `s`, return `v` 0 or 1, return a 6492-wrapped signature, change account or chain in the middle of a flow, announce twice with one `uuid`, carry an icon with a script, change a Solana transaction, or offer only `solana:signTransaction`.

| Test | Expect |
|---|---|
| Every venue and mode of section 2.1 that the test build has: Paper, Devnet, Bitfinex simulator, Wallet local | the badge and detail of section 2.1, and the button text and review title of section 2.3 for its money class. The strip and the `REAL MONEY` title prefix appear exactly when the money class is `real`. |
| Reload while connected to the simulator and to a mock wallet | Bitfinex disconnected, no wallet connected, ticket disabled |
| Choose Bitfinex or Wallet with no acknowledgement of the current notice, also through a query string or a stored layout | the notice and nothing else |
| A notice version changes | the notice is shown again |
| A paper order, then the Bitfinex view, and the other way round | neither venue shows the other's order, fill or balance |
| A second tab of the same browser | the follower line, no ticket and no cancel control |
| `/live.json` with `bitfinex` false, then missing | no new order. Cancel works. Missing: every real venue paused. |
| A simulator key with `withdraw` permission | the refusal line and the permission list. No order possible. |
| The same key with the dead man switch on, while a second browser context holds a simulator connection of the same user and an order rests on the account | the second context gets no `oc`. The order stays open. |
| A simulator live key in the test build, which has no `bitfinex-live`, with the switch on, the same second context and resting order | `venue_live_disabled`. The second context gets no `oc`. The order stays open. |
| A paper key with the switch on | the setup page shows the badge, then `Ready`. `BfxStatus.dmsActive` is true only after the second connection. |
| A reconnect whose probe shows another mode | the confirmation panel with the new badge. No order possible until `Continue`. |
| The idle lock with the switch on | the warning with `Stay connected` one minute before. Pressing it keeps the session. |
| An order through the simulator, then `bfx.disconnect` and a new connect with an empty tally, without a reload or a wallet `lock` | the 24 hour and 5 minute rules count the earlier order |
| The simulator drops the socket while an order is `sent`, and after an order filled but before its `te` and `oc` | `unconfirmed` with the words of section 4.9 for each, or the snapshot state after reconnect, as section 4.13 says |
| The mock wallet on a chain id that is not in the registry | no ticket |
| A test registry that marks the Anvil chain `mainnet` with one endpoint | the flow stops with `simulation_unavailable` (section 6.3 rule 5) |
| A mock wallet that changes account during review | the flow ends |
| A mock wallet that switches chain after the gate's checks and before its prompt | the transaction object carries `chainId`. The gate's second `eth_chainId` read stops the flow with `wrong_chain`. No `eth_sendTransaction` reaches the mock on the other chain. |
| A mock wallet that would accept a transaction whose `chainId` differs from its chain | the test fails if the gate ever sends one: every `eth_sendTransaction` the mock receives has the `chainId` of the step |
| `fetch` and `WebSocket` to a host outside the policy, from the page and from the worker | blocked |

### 11.4 The owner's check on a Bitfinex paper sub-account

Only the owner does this, or a trusted tester the owner names (owner decision 23). It is the one test of Bitfinex's real socket before the live gate. Rows 2 and 18 also come before the Bitfinex part of step 1 is published on the public site (section 13.1). It uses Bitfinex test currencies, which have no value.

Who may run it. A paper sub-account belongs to a Bitfinex account, and Bitfinex Terms of Service 1.48 bar Prohibited Persons from its services: any U.S. person, any Canadian person, any non-exempt Japanese or United Kingdom person, residents of prohibited jurisdictions and sanctioned persons. The person who runs the check MUST be eligible to hold a Bitfinex account. When neither the owner nor a trusted tester is eligible, the check cannot run and gate G1 cannot pass.

The frame recorder

- It exists only when `VITE_NISCOA_RECORD` is set, and only on the development server (section 3.4).
- It sits in the worker script around the authenticated socket. Before it keeps a line it replaces the values of `apiKey`, `authSig`, `authPayload`, `authNonce` and `userId` with `REDACTED`.
- It adds one worker method, `bfx.recording`, with no params, that returns the kept lines. The setup page then shows the button `Save recording`, which downloads a JSON Lines file.
- The recording never leaves the owner's computer. It is not committed, not attached to an issue and not given to an agent (section 4.19).

Steps

1. At bitfinex.com, create a sub-account marked Paper. It needs its own email and user name and cannot be changed into a regular account later. Use "Refill Paper Balances".
2. While logged in to the paper sub-account, create an API key with Orders read, Orders write and Wallets read. Leave every other permission off. Keep the key only in a password manager.
3. Build and start Niscoa on your own computer. This build has no live path: a live account key is closed on the probe, before any order and before any dead man switch (section 4.12).

```
cd web
VITE_NISCOA_PUBLIC_TEST=bitfinex VITE_NISCOA_RECORD=1 pnpm build:wasm
VITE_NISCOA_PUBLIC_TEST=bitfinex VITE_NISCOA_RECORD=1 pnpm dev
```

4. Open `http://localhost:5173/app/trade` in a browser profile with no extensions. Choose Bitfinex. Read the notice. Enter the key and the secret with the dead man switch on and "Ask for the key each time" selected.
5. Walk the checklist below. Write down what happens in each row, in words.
6. Press `Save recording`. Put the file in `captures/bitfinex/` at the repository root, which is git-ignored. Run `cargo test -p niscoa-venue-bitfinex -- --ignored replay`.
7. Report the checklist notes and the differences the replay test prints, as text. Do not share the file.
8. Delete every API key made for this check at bitfinex.com. Clear the site data of both browser profiles.

Checklist

| # | Action | Expected by this design | Settles |
|---|---|---|---|
| 1 | Connect. Note how many characters the key and the secret have. | state ready, badge `BITFINEX TEST`, balances in `TEST` currencies, the user id shown | the `caps` text, the order of snapshots, the length of a real key |
| 2 | Disconnect. Rest one order at bitfinex.com in the sub-account. Make a second key with Withdraw on. Connect with it, with the dead man switch on. Then look at bitfinex.com, delete that key there, and connect the first key again. | refused, the list names the withdraw permission, nothing sent. The order resting at bitfinex.com stays open. | the gate on a real `caps` text, and that a refused key arms nothing |
| 3 | Post-only buy at or above the best ask | `POSTONLY CANCELED` | post-only |
| 4 | Small limit buy far below the market, then Cancel | open, then cancelled | `on`, `oc`, `n` |
| 5 | IOC buy below the best ask | `IOC CANCELED`, no fill | IOC |
| 6 | FOK buy larger than what the book offers at its price | `FILLORKILL CANCELED`, no fill | FOK |
| 7 | Small marketable limit buy | filled. A `te`, then a `tu` with the fee. | fills and fees |
| 8 | Marketable order larger than the first level, where the paper book allows | part filled | `ou` |
| 9 | Rest two orders through Niscoa and one at bitfinex.com in the same sub-account | the two marked as placed through Niscoa, the third `Placed elsewhere` | `gid` |
| 10 | Cancel Niscoa orders | only the two Niscoa orders leave | `oc_multi` by `gid` |
| 11 | Cancel every order | the third order leaves too | `oc_multi` with `all` |
| 12 | Rest one order through Niscoa and one at bitfinex.com. Close the tab. After one minute, look at bitfinex.com. | which orders are gone | dead man switch scope and timing |
| 13 | Make a second trading key in the same sub-account and connect it from a second browser profile. Repeat row 12 in the first profile. | whether the switch fires while another connection is open | dead man switch with two connections |
| 14 | Connect the first key from a second browser profile while the first profile is connected | note what happens. `venue_nonce_rejected` in one of them is possible. | nonces across clients |
| 15 | Switch the dead man switch off. Rest an order. Take the browser offline for 60 seconds, then back online. Then switch it on, disconnect, connect again and do the same. Once the session is `Ready` again, rest one more order through Niscoa. After one minute, look at bitfinex.com. | Switch off: reconnect, the order is still open after reconcile. Switch on: the first order is gone and shown as not confirmed, and the order placed after the reconnect stays open. | reconnect and reconcile, and the dead man switch in a reconnect gap |
| 16 | A quantity below `minQty`, then one above `maxQty` | refused by Niscoa, nothing sent | the market file |
| 17 | A price with more than 5 significant digits | "Price rounded to" in the review, the order rests at that price | rounding |
| 18 | With the dead man switch on, connect and watch the setup page | two connections in the recording: the first auth frame without `dms`, the second with it. `Ready` after the second. | the two-connection start on a real socket |
| 19 | Forget key | state locked, the key gone from the browser | |

Not tested: maintenance, which cannot be started on demand, and rate limits, because the API terms forbid load tests.

### 11.5 Human checks on public test networks

A person does these, never an agent. They come before a wallet's name appears in Niscoa's own text (section 5.2) and before the gates of section 13.2.

Preparation

- A separate browser profile. The wallet is installed by the person from its official page. A new wallet is made in it for this test only.
- Test assets: Sepolia ETH from a public faucet, Solana devnet SOL from `faucet.solana.com`, and test USDC where a faucet gives it. Some Sepolia faucets need an account or a mainnet balance. Whether the owner funds one test wallet is owner decision 18.
- A build of the public test form, `VITE_NISCOA_PUBLIC_TEST=evm,solana pnpm build`, served with a devnet by the node at `http://localhost:8787`.
- For row 12, a phone cannot reach `localhost` on another computer. Row 12 runs on the public test site of owner decision 6, over `https`. When that site does not exist yet, the node serves the same build on the computer's LAN address: `--listen` on that address, `--public-origin` set to `http://<LAN address>:8787`, and a new devnet created with `--link-origin` set to the same origin. The phone joins the same network. Whether a wallet's in-app browser injects its provider on a plain `http` LAN address is part of open item 31. If it does not, row 12 waits for the public test site.
- Before Coinbase Wallet is checked, the person confirms on Coinbase's own pages which Coinbase wallet app and browser extension exist today, and whether the classic wallet closed on 15 August 2026 (section 5.2, open item 30). They check the product that exists.

Checklist per wallet

| # | Action | Expected |
|---|---|---|
| 1 | Open the connect panel | the wallet appears with its own name and icon. No duplicate line unless two wallets share the name. |
| 2 | Connect, reload, connect again, disconnect | connected. After the reload nothing is connected. |
| 3 | Connect on the wrong network | the switch request, or the line that names the network |
| 4 | Sign a link statement on `/app/port` against a devnet node | accepted. For Ethereum: note whether the signature is 65 bytes. |
| 5 | Sepolia, CoW route: sell test USDC | the wallet shows the exact approval amount, then the typed order. The order is open, then filled or expired. Note which. |
| 6 | Sepolia, Uniswap route, where a pool for the pair exists | one transaction, then done or the failure line |
| 7 | Remove approval | the allowance is 0 |
| 8 | Refuse in the wallet | Cancelled in your wallet. |
| 9 | Change account in the wallet during review | the flow ends |
| 10 | Solana devnet, Raydium route | the wallet lists version 0. Sent, status read, done. |
| 11 | Solana devnet: wait more than 20 seconds on the review step | a new answer and a new review |
| 12 | On a phone: open Niscoa through the wallet's in-app browser link (section 5.6) | detection works as on the desktop |

Results are written in the pull request that first names the wallet in Niscoa's text. They settle the wallet open items of section 14.

### 11.6 What only the owner can check

| Item | Section |
|---|---|
| The check on a Bitfinex paper sub-account, with keys the owner creates and types in, or a trusted tester when the owner is not eligible under Bitfinex Terms 1.48 | 11.4, 15 |
| The question to Bitfinex about its API terms | 4.20, 15 |
| Funding a Sepolia test wallet, when a faucet needs an account | 11.5, 15 |
| Whether the host or proxy in front of the public node keeps IP logs | 8.6 |
| SPF, DKIM and DMARC for the domain that sends the launch email | 8.6, 9.1 |
| Sending the launch email in batches, counting bounces and complaints, and the confirmation step | 8.6 |
| The optional mainnet canary | 11.7 |

### 11.7 What these tests do not prove

- Live Bitfinex accounts beyond what a paper account shares with them.
- Mainnet prices, liquidity and MEV. CoW settlement and Jupiter landing on a mainnet. Real wallet screens on a mainnet.
- Behaviour under load, during maintenance, or after Bitfinex or a router changes its interface.
- That this document is right. The tests show that the code does what it says.

The mainnet canary. It is optional. No gate requires it.

- The owner alone, after every other item of the gate. No agent does any part of it or sees its keys.
- Bitfinex: a live sub-account holding a small amount. A key with Orders read, Orders write and Wallets read. A local build with `VITE_NISCOA_REAL_VENUES=bitfinex`, served by the node on `127.0.0.1`. One post-only order far from the market, then cancel it. One small IOC order that fills. Compare with bitfinex.com. Delete the key.
- Wallet: from the owner's own wallet, one swap of a small value on Ethereum through CoW, and one on Solana mainnet through Jupiter in full mode.

### 11.8 CI jobs

| Job | When | Network |
|---|---|---|
| Rust: build, test, clippy, fmt, `--locked`, and `cargo check --target wasm32-unknown-unknown` for `niscoa-venue-bitfinex`, `niscoa-evm-guard`, `niscoa-solana`, `niscoa-guard-wasm`, and `niscoa-wasm` with each feature set of section 3.4 | every change | none |
| Wasm imports: build `niscoa-wasm` with each feature set and `niscoa-guard-wasm`, read their import sections and compare with `web/wasm-imports.allow`. List the crates that depend on `web-sys` or `js-sys` and compare with the committed list. | every change | none |
| Web: typecheck, vitest, source checks, `npm audit signatures`, a default production build and the check of its files | every change | the npm registry |
| Browser: the test build of section 11.3 with the simulator, a plain Anvil chain, `solana-test-validator` and the mock wallets, each tool at its pinned version (section 11.1) | every change | none |
| Fork: Anvil at the block of section 11.1, Surfpool at a pinned release, and the browser tests that need a mainnet's contracts | nightly | keyless public endpoints |
| Probes: one read-only call per route | nightly | CoW, Jupiter, Raydium |

## 12. Real against simulated

| Thing | Status |
|---|---|
| Bitfinex venue, live account | Real orders with real money on the user's own account. Every order sent with the key is binding (section 4.20). |
| Bitfinex venue, paper account | Bitfinex's real software and socket. Test currencies without value. Whether it behaves like a live account in every detail is open. |
| Bitfinex simulator | Simulated. Written from Bitfinex's documents and corrected from the owner's check. It agrees with Bitfinex only where a test showed it. |
| Order book, trades and candles on the Bitfinex venue | Live public data, read by the browser directly, as on Paper (ARCHITECTURE 7). |
| Limits, price band, review and ticket of the Bitfinex venue | Real rails in the worker. They bound a mistake. They do not bound someone who holds the key. |
| Wallet venue on a mainnet | Real swaps from the user's own wallet. A swap cannot be undone. |
| Wallet venue on Sepolia and Solana devnet | Real public networks. Test tokens without value. Prices and liquidity there mean nothing. |
| Local chains and forks: Anvil, Surfpool, `solana-test-validator`, `litesvm` | Simulated copies of chain state at one block, on the developer's machine |
| Mock wallets | Test code that behaves like a wallet. Not a real wallet. |
| The guards' checks | Real code, unaudited. They check requests against this document. |
| Simulation before a swap | One possible future, computed by an RPC. The chain can differ when the transaction lands. |
| Reference price and second price | Real quotes from a second source. Not a market price. |
| Value limits of the Wallet venue | Real, on the page. Any script of the site can change them. |
| Waitlist | Real storage of real email addresses on the owner's node |
| Numbers marked "proposal" | Choices, not measurements |

## 13. Staged scope and gates

### 13.1 First release

The first release is built in two steps. Step 1 has no real money. Step 2 turns on each real venue only when its gate of section 13.2 has passed (rule R8).

| Part | Step 1: no real money | Step 2: behind a gate |
|---|---|---|
| Waitlist | the node routes, the store, the operator commands, the landing section, the privacy page. Plain records until sealing is confirmed. | none |
| Wallet connection | EIP-6963 with the `window.ethereum` fallback, the Wallet Standard, the Bitcoin providers for links, the in-app browser links | none |
| Bitfinex venue | paper sub-accounts (`VITE_NISCOA_PUBLIC_TEST=bitfinex`): `session` mode, spot limit orders with GTC, post-only, IOC and FOK, every cancel, balances, fills, the journal, the dead man switch, every limit, the leader tab | live accounts (gate G1). `vault` mode, when owner decision 4 allows it and row 6 of G1 is done. |
| Ethereum wallets | Sepolia: CoW for token sales, Uniswap v3 direct for the native coin and as fallback, pinned tokens, exact approvals, removal | Ethereum mainnet (gate G2) |
| Solana wallets | devnet with the Raydium devnet Trade API, full mode. Swaps start only once `api.devnet.solana.com` returns `loadedAddresses` and gives `null` for an account the transaction closes (open item 41). | mainnet with Jupiter `/build`, full and basic modes, Raydium's second price (gate G3) |

Market orders on Bitfinex stay off in the first release (owner decision 3).

Step 1 on the public site (owner decision 6). The Sepolia and Solana devnet parts MAY be published before any gate. The Bitfinex part MUST NOT be published on the public site until rows 2 and 18 of the owner's check (section 11.4) have passed: a refused key arms nothing, and the first auth frame of a connect cycle carries no `dms` on Bitfinex's real socket. Until then the public site's build leaves `bitfinex` out of `VITE_NISCOA_PUBLIC_TEST`, and the Bitfinex part runs in local builds only. When no eligible person can run the check (owner decision 23), the Bitfinex part is not published. Open item 6 stays open after these rows. Its residual is named in section 9.1, wrong-label row.

### 13.2 Gates

A gate passes when every row is done. The owner records the result in the pull request that adds the venue to `VITE_NISCOA_REAL_VENUES` of the production build.

G1, live Bitfinex accounts

| # | Condition |
|---|---|
| 1 | Every test of section 11 for the Bitfinex venue passes in CI. |
| 2 | The owner's check of section 11.4 is done by a person eligible under Bitfinex Terms 1.48 (owner decision 23). Every difference is fixed in the simulator and the client. |
| 3 | Open items 1, 4 and 6 of section 14 are settled, in the parts that their "Blocks" column names for G1. |
| 4 | Owner decision 1 is made: the owner has written to Bitfinex about API terms 1.1 and 2.1(v), and decided whether to wait for the answer. |
| 5 | Owner decisions 2, 3 and 5 are made. The notice of section 10.1 and the limits of section 4.15 carry the decided text and values. |
| 6 | `vault` mode only: the protocol team has accepted the vault record of section 16.1, and owner decision 4 allows it. Otherwise the build offers `session` mode only. |
| 7 | A person other than the author has read `niscoa-venue-bitfinex`, the venue group and the worker's socket code end to end. This is a review, not an audit. |
| 8 | Owner decision 15 on release hardening is made. |
| 9 | Open item 36 is settled. Where a browser applies the policy sent with the worker script, the worker script is served with the narrower policy of section 9.2. The import allow-list check of section 9.4 passes. |

G2, an Ethereum mainnet chain. Each chain passes on its own. Ethereum is first. Base and Arbitrum One are later.

| # | Condition |
|---|---|
| 1 | Every test of section 11 for Ethereum wallets passes, the Anvil fork of that chain included. |
| 2 | The registry entry of the chain is complete and proven on a fork: the CoW settlement and vault relayer for that chain, the Universal Router, its `routerLayout`, `QuoterV2`, the factory, the wrapped native token, the fee tiers, `maxHeadGap`, every pinned token and its decimals (open items 11 and 12). The command layouts of open item 19 and the Permit2 events of open item 16 are frozen. |
| 3 | Two simulation sources answer `eth_simulateV1` for the chain (open item 15). |
| 4 | Whether CoW requires `feeAmount` 0 is settled, and the guard enforces the answer (open item 17). Whether CoW's API terms allow this use is settled (open item 38). |
| 5 | The human checks of section 11.5 on Sepolia pass for at least one wallet. |
| 6 | Owner decisions 10 to 14 are made. |
| 7 | A person other than the author has read `niscoa-evm-guard` and `gate.ts` end to end. |

G3, Solana mainnet

| # | Condition |
|---|---|
| 1 | Every test of section 11 for Solana wallets passes, the Surfpool fork included. |
| 2 | The table of check 6 of section 7.5 is written from Jupiter's published interface description, with every account position of every accepted variant, and frozen as vectors (open item 22). Until then the Jupiter route is off, and basic mode with it. |
| 3 | Owner decision 7 on Jupiter's terms and on keyless use against Jupiter's guidance is made, and open item 20 is settled or its risk accepted by the owner. Whether Raydium's API terms allow the second price is settled (open item 39). |
| 4 | Owner decisions 8 and 9 are made. When full mode is offered on mainnet, `rpcHosts` lists at least one checked host (open item 26), and that host returns `loadedAddresses` and gives `null` for an account the transaction closes (open item 41). |
| 5 | The human checks of section 11.5 on devnet pass for at least one wallet. |
| 6 | Owner decisions 11 to 14 are made. |
| 7 | A person other than the author has read `niscoa-solana` and the Solana flow end to end. |

### 13.3 Later

| Item | Section | Condition |
|---|---|---|
| Base, then Arbitrum One | 6.1 | gate G2 for that chain |
| Raydium as a mainnet fallback route | 7.2 | full mode only, simulation mandatory, Raydium's API terms checked (open item 39) |
| Velora and KyberSwap as extra quotes | 6.2 | their limits and terms checked |
| Cancel and status of a CoW order through CoW's routes, CoW's flow for native coin sales | 6.2, 6.10 | open items 13 and 14 |
| Approval and swap in one request through EIP-5792 | 6.10 | |
| Market orders on Bitfinex | 4.8 | owner decision 3 |
| Amending a Bitfinex order in place | 4.8 | until then: cancel, then place |
| Niscoa's own Lighthouse assertions on Solana | 7.6 | open item 25 |
| Jupiter routes through a token account of the user for a third mint | 7.5 | the mint is pinned and passes the token policy, the account is a static key, and in simulation it ends at its starting balance. Full mode only. Open item 44. |
| `solana:signTransaction` | 7.7 | the guard checks the returned bytes |
| Solana Mobile Wallet Adapter on Android | 5.6 | loaded as a separate part |
| The Coinbase smart wallet through `@base-org/account`, trading only | 5.7 | owner decision 20 |
| A field for a user's own Ethereum RPC address | 6.3 | the same host list rule as Solana |
| Tokens a user pastes, with the checks of sections 6.4 and 7.3 | 6.4, 7.3 | owner decision 14 |
| Sealed waitlist records | 8.3 | open item 33 |
| Reproducible builds, published hashes, signed releases | 9.4 | owner decision 15 |
| Property tests at larger scale and coverage-guided fuzzing | 11 | |

### 13.4 Deliberately left out

| Left out | Why |
|---|---|
| Custody of any kind. A Niscoa server that sees a secret, an order or a balance. A relay or proxy for Bitfinex, a router or an RPC. | Rule R1 |
| WalletConnect and Reown | Section 5.8 |
| Margin, derivatives, funding, lending, withdrawals and transfers between Bitfinex wallets | The gate refuses keys that allow them (section 4.5). Spot only (section 4.1). |
| Unlimited approvals, `setApprovalForAll`, Permit2 `PermitBatch`, EIP-2612 permits, EIP-7702 authorizations, `eth_sign` | Section 6.7 |
| Jupiter `/order` and `/execute` | They add a fee, can need a second signer and cannot be tested without funds (section 7.2). |
| Any Niscoa fee, partner fee, integrator fee or Bitfinex affiliate code | Owner decision 12. Nothing in the design pays Niscoa. |
| Keys for real funds derived from the Niscoa phrase | Rule R7, PROTOCOL 3.5 and 6.1 |
| A key or paid service held by the owner for routers or RPC | Rule R2. Owner decision 8 can add one browser key for Solana. |
| Analytics, error reporting services, remote logs | Rail A7 |
| Bitcoin trading | Bitcoin wallets are used for links only (section 5.1). |
| External token lists and third-party token risk services | Pinned tokens only. A risk service would learn what each user trades. |
| Retrying with a higher slippage, ranking routes as "best" | Sections 6.6 and 6.12 |
| Mail at signup, double opt-in at signup, any count or lookup of the waitlist | Section 8. A confirmation step at launch is the fallback of owner decision 16. |
| The Safe | Its own design (section 1.1) |

## 14. Open items

Code MUST NOT rely on an item of this table before the step in "Settled by" is done. "Blocks" names what waits for it.

| # | Item | Section | Settled by | Blocks |
|---|---|---|---|---|
| 1 | The exact `caps` text of a real key, and whether it changes when the key's permissions are edited | 4.5 | the owner's check, rows 1 and 2 (section 11.4) | G1 |
| 2 | Whether `authNonce` must be a string, whether the payload form of Bitfinex's Node client is also accepted, and what `calc` in the auth frame does | 4.4 | the owner's check, row 1, shows that the documented form works. The rest is not needed. | nothing |
| 3 | The order of the snapshots after auth | 4.6 | the recording of section 11.4 | nothing. The session waits for both. |
| 4 | The dead man switch: whether it fires while another connection of the account is open, what it does in a reconnect gap, whether it reaches orders placed at bitfinex.com, how fast it acts, that an auth without `dms` arms nothing, and that an armed auth that fails arms nothing | 4.4, 4.14 | the owner's check (section 11.4): row 13 for another open connection, row 15 for a reconnect gap, row 12 for orders placed at bitfinex.com and for timing, rows 2 and 18 for an auth without `dms`. No row settles an armed auth that fails. That part stays open (section 4.14). | G1, through the words of section 4.14: every part except an armed auth that fails. That part fails toward cancelling and blocks nothing. The Bitfinex part of step 1 on the public site: the part settled by rows 2 and 18 (section 13.1). |
| 5 | Which limit on new authenticated connections is current (5 per 15 s, or 15 per 5 minutes), and whether Bitfinex's order limit per 5 minutes counts socket inputs | 4.6, 4.15 | a written question to Bitfinex, with owner decision 1. Not by testing. | nothing. The connection budget and `max_orders_per_5min` stay inside both readings. |
| 6 | Whether a paper sub-account behaves like a live account on the same socket in every detail. Whether a live account can hold or trade `TEST` pairs. Whether any message tells the two apart. | 4.12 | the owner's check for the first. The others stay open, and section 4.12 fails toward `real`. | G1: the first |
| 7 | Whether Bitfinex sees a client-side app served by a website as sharing keys (API terms 1.1), or as replacing its user experience (2.1(v)) | 4.20 | owner decision 1 | G1 |
| 8 | The real lengths of Bitfinex keys and secrets | 4.2 | the owner's check, row 1 | nothing while they fit in 128 bytes |
| 9 | The size of `niscoa-wasm` with the venue group against the budget of ARCHITECTURE 3.9, and the size of `niscoa-guard-wasm` | 3.1 | measuring the first prototype build | nothing. A package over budget is split further. |
| 10 | Whether `alloy-primitives` and `alloy-sol-types` build for `wasm32-unknown-unknown` in this workspace, and their size | 3.5 | `cargo check --target wasm32-unknown-unknown -p niscoa-evm-guard` on a prototype, then measuring | the choice of decoder. Fallback: hand-written. |
| 11 | The CoW settlement and vault relayer addresses for each chain | 6.1 | CoW's deployment list, then a fork test | G2, per chain |
| 12 | Uniswap `QuoterV2`, factory, wrapped native token and fee tiers for each chain, and which Universal Router version is current | 6.1 | Uniswap's deployment pages, then a fork test | G2, per chain |
| 13 | CoW's flow for selling the native coin | 6.2 | CoW's documentation | a later item |
| 14 | CoW's routes for order status and for cancel, and how the app-data document is sent | 6.2 | CoW's API reference, recorded as hand-written fixtures | the CoW route |
| 15 | A second `eth_simulateV1` source for Base. Whether wallets pass the method through their providers. | 6.3 | a probe from a browser page | Base. The wallet as a simulation source. |
| 16 | The Permit2 functions that revoke an allowance inside Permit2, and the exact signatures of Permit2's `Approval`, `Permit` and `Lockdown` events | 6.7, 6.9 | Permit2's source at the pinned address, then vectors from a fork | G2 for the events. Nothing for removal, which acts on the token's allowance. |
| 17 | Whether CoW requires `feeAmount` 0 in a signed order | 6.9 | CoW's current SDK source and API reference | G2 |
| 18 | Whether CoW's solvers fill orders on Sepolia | 6.2 | the human check, row 5 (section 11.5) | nothing. Expiry is handled. |
| 19 | The input layouts of the Universal Router commands at the pinned version, including whether `V3_SWAP_EXACT_IN` carries the extra `minHopPriceX36` input reported on the main branch, and the name of each layout as `routerLayout` | 6.1, 6.9 | the router's source at the tag of the deployed version, frozen as vectors on a fork | the Uniswap route |
| 20 | Whether Jupiter counts the keyless limit per caller or across all keyless callers | 7.2 | Jupiter's documentation or a written answer from Jupiter | G3, or the owner accepts the risk |
| 21 | Whether Jupiter's licence terms bind keyless callers | 7.2 | owner decision 7 | G3 |
| 22 | The layout of `route_v2`, the full set of Jupiter route variants, and for each accepted variant every account position, which positions are optional and writable, and the argument layout. A third party's parsed IDL places `destination_token_account` at position 8 of `route_v2`. | 7.5 | Jupiter's published interface description at the pinned program, frozen as vectors | G3, the Jupiter route and basic mode |
| 23 | That a lookup table can only grow | 7.4 | the program's source | nothing. Full mode reads the tables at review. |
| 24 | What wallets other than Phantom do with fees and added instructions when they sign | 7.5 | the human checks of section 11.5 | nothing. The outcome check compares effects, and the fee with `max_fee_lamports`. |
| 25 | The Lighthouse instruction encoding and the space it needs | 7.6 | Lighthouse's source | a later item |
| 26 | Which RPC hosts go into `rpcHosts` | 7.1 | each provider's browser access and terms, then owner decision 8 | full mode on mainnet |
| 27 | Surfpool's behaviour for a page on localhost, and the release to pin | 11.1 | a prototype run | test level 7 |
| 28 | EIP-6963 support of the Coinbase Wallet extension, Rabby, Brave Wallet, Taho, Rainbow, Zerion, Enkrypt and Uniswap Extension | 5.2 | the human checks of section 11.5 | naming those wallets |
| 29 | Wallet Standard support of Solflare (only a third party states it), of Coinbase Wallet on Solana, and of the MetaMask extension without MetaMask's own package | 5.2 | the human checks of section 11.5 | naming those wallets |
| 30 | Which Coinbase wallet app and extension exist today, given the secondary report that the classic Coinbase Wallet closed on 15 August 2026. Whether the extension is still maintained under that name, and whether it and the current app sign as an ordinary account with 65-byte signatures by default. | 5.2, 5.7 | Coinbase's own pages, read by a person, then the human check, row 4 | naming Coinbase Wallet |
| 31 | Whether each in-app browser announces its wallet through the same standard, and whether it injects a provider on a plain `http` LAN address | 5.6, 11.5 | the human check, row 12 | showing that wallet's link |
| 32 | Backpack's current licence | 5.2 | nothing. It is treated as closed. | nothing |
| 33 | Whether the Rust `age` crate implements the `mlkem768x25519` recipient | 8.3 | reading the crate's source and testing against the format's published vectors | sealing |
| 34 | Whether data protection and email law apply, and what they require (GDPR, UK GDPR, PECR, CAN-SPAM and its postal address rule) | 8.6 | the owner, with legal advice (owner decision 16) | the launch email |
| 35 | Where the public node runs, and whether its host or proxy keeps IP logs | 8.6 | the owner | the privacy line on IP addresses |
| 36 | Which policy a browser applies to a module worker | 9.2 | the browser test of section 9.2, in each supported browser | the narrower worker policy, and G1 |
| 37 | Whether the keyless public endpoints of the registry serve archive state, so that Anvil can fork at a block more than about 128 blocks old | 11.1 | an `eth_getBalance` of a known address at a block a week old, on each endpoint | nothing. Until settled, fork runs use a recent block (section 11.1). |
| 38 | Whether CoW's API terms allow keyless calls from the browsers of a public site's users. No API terms page was found. CoW Swap's interface terms cover swap.cow.fi only. | 6.2 | reading CoW's legal pages, or a written answer from CoW | G2 |
| 39 | Whether Raydium's API terms allow keyless calls from the browsers of a public site's users | 7.2 | reading Raydium's legal pages, or a written answer from Raydium | G3 (the second price), and Raydium as a mainnet route |
| 40 | Whether Reown's cap of 500 monthly active wallets applies to a project that only connects wallets. The Starter plan page and the licence say it does. A Reown blog post of 25 June 2026 says wallet connections stay free. | 5.8 | nothing. Reown is not used. | nothing |
| 41 | On each host of `rpcHosts`, on `api.devnet.solana.com`, on Surfpool and on `solana-test-validator`: whether `simulateTransaction` returns `loadedAddresses`, whether its `accounts` gives `null` for an account the transaction closes, and whether its state after has the fee taken from the fee payer | 7.6 | a prototype call on each, with a swap that closes a wrapped SOL account | full mode, on each host that lacks `loadedAddresses` or does not give `null` for a closed account. When `api.devnet.solana.com` lacks either, this blocks every Raydium swap of step 1 (section 13.1), and G3 row 5 through rows 10 and 11 of section 11.5, until a devnet host that meets both conditions is added to the registry (section 7.1). The fee question blocks nothing: the rules hold either way, looser by `F` when the fee is not taken. |
| 42 | The value of `WAITLIST_POW_BITS`: the number of zero bits that takes 1 to 2 s at the median with the page's code on a set of test phones | 8.2 | measuring the prototype on the phones of the human checks | the waitlist form on the public site |
| 43 | Which instructions and which account a Raydium transaction uses to wrap and unwrap SOL: the user's associated token account of the native mint, as check 4 of section 7.5 expects, or another account | 7.5 | decoding the devnet and mainnet Raydium answers captured by the study, then a fresh devnet answer for a throwaway address | Raydium swaps that sell or buy SOL, step 1 on devnet included, when the form is not the one of check 4. Check 4 then gains a reviewed template for that form, and section 7.6 treats its account as the wrapped SOL account. |
| 44 | How often a Jupiter `/build` answer for the pinned pairs needs a token account of the user for a third mint. Such an answer is refused (section 7.5). | 7.5 | counting on the nightly read-only probes of test level 8 | nothing. When it is common, the later item of section 13.3 moves forward. |

## 15. Owner decisions

Each decision has a proposal. Until the owner decides, the proposal is what this document specifies.

| # | Decision | Options | Proposal | Section |
|---|---|---|---|---|
| 1 | Bitfinex's API terms 1.1 and 2.1(v) | write to Bitfinex and wait for the answer before G1, or write and go ahead | write, describe the design, and wait for the answer | 4.20 |
| 2 | Who the Bitfinex venue is for | accept the checkbox of section 10.1, or pick another first live venue for people Bitfinex excludes | the checkbox. No VPN advice. No geo-blocking, which would need a third party. | 4.20, 10.1 |
| 3 | Bitfinex limits | the defaults and highest values of section 4.15. Market orders on or off. | the table values. Market orders off. | 4.15 |
| 4 | Storing the Bitfinex key | `session` only, or also `vault`, which is locked with the devnet phrase (PROTOCOL 6.1) | `session` as the default, `vault` offered after G1 row 6 | 4.2 |
| 5 | Dead man switch default | on or off | on | 4.14 |
| 6 | Step 1 on the public site | publish the public test form (paper accounts, Sepolia, Solana devnet) on the public site before any gate, or keep it to local builds | publish the Sepolia and Solana devnet parts. Publish the Bitfinex paper part only after rows 2 and 18 of the owner's check have passed (section 13.1). | 13.1 |
| 7 | Jupiter's licence terms, including the "Powered by Jupiter" line and the screening clause, and keyless use in production against Jupiter's own guidance that production apps use a key | accept keyless use against that guidance and the terms as they read, get written permission from Jupiter for keyless use by a public site, or make Raydium the mainnet route (full mode only, open item 39) | ask Jupiter in writing first, and enable the Jupiter route only with its answer. If Jupiter later refuses keyless traffic, the flow shows no route (section 7.2) and the owner chooses again. | 1.3, 7.2 |
| 8 | RPC for full mode on Solana mainnet | each user brings an address, the owner registers one browser key locked to the site's domain, or both | each user brings an address | 1.3, 7.1 |
| 9 | Basic mode with real money | allowed with a lower limit, or a real swap needs full mode | allowed with the lower limit | 7.1, 7.9 |
| 10 | Ethereum chains in the first release | Ethereum only, Ethereum and Base, or Arbitrum One too | Ethereum first, then Base | 6.1 |
| 11 | Swap limits | the slippage, price impact, value and fee limits of sections 6.12 and 7.9 | the table values | 6.12, 7.9 |
| 12 | Fees | no fee of any kind, or a partner, integrator or affiliate fee with its disclosure | no fee. No `aff_code`. | 6.2, 7.2, 4.8 |
| 13 | Legal advice before real swaps and real orders, the country of operation, and any countries or tokens to block | | get advice before G1, G2 and G3 | 9.5 |
| 14 | Pinned tokens | the tokens of each chain's list. Whether pasted tokens are ever allowed. | USDC and the native coin of each chain. No pasted tokens in the first release. | 6.4, 7.3 |
| 15 | Release hardening | reproducible builds, published hashes of every release file, who signs a release, an external audit before a real venue | published hashes and signed releases before G1. Whether to wait for an audit is the owner's call. | 9.4 |
| 16 | The waitlist | own node or the GitHub link. The retention date. A public contact. The way to send the launch email: own mailbox with no custom headers, or a sending service with an owner account and the one-click headers. Sealing to an offline owner key. A postal address if the law needs one. The fallback when the list may hold addresses of people who never joined: a confirmation step at launch that asks each person to answer to stay on the list, and deletes everyone who does not. | own node, a retention date 12 months after the list opens, a project mailbox, own mailbox for sending, in batches with the stop rule of section 8.6, sealing once open item 33 is settled. Run the confirmation step first when the stop rule fires, or when the list has grown faster than real interest explains. | 8 |
| 17 | The colour of `--c-real` | | `#ff6a00` | 2.2 |
| 18 | A Sepolia test wallet funded by the owner, when faucets need an account | fund one, or test CoW on the fork and in expiry only | fund one dedicated test wallet. Its phrase stays in the owner's own local configuration. | 11.5 |
| 19 | The mainnet canary | run it, or not | the owner's call. No gate requires it. | 11.7 |
| 20 | The Coinbase smart wallet | add `@base-org/account`, trading only, or the extension and app through injection only | injection only | 5.7 |
| 21 | Wallet names and the words "open source" | name a wallet only after a human check. Call a wallet open source only under an OSI licence. | both | 5.2 |
| 22 | The other values marked "proposal" | the idle lock and its warning, ticket life, the connection budget, the time in `Ready` that resets the retry sequence, quote age, polling intervals, `maxHeadGap`, the 60 s block age, body size, the waitlist limits and batches | the values in the text | 4, 6, 7, 8 |
| 23 | Who runs the owner's check on a Bitfinex paper sub-account (section 11.4) when the owner is not eligible under Bitfinex Terms of Service 1.48 | a trusted tester who is eligible, holds the Bitfinex account and its paper sub-account, and follows section 11.4 in the owner's place. Or no one, and then G1 cannot pass. | the owner, if eligible. Otherwise a named trusted tester. No agent, in either case. | 1.3, 11.4, 13.2 |

## 16. Additions to PROTOCOL, ARCHITECTURE and API

Each team makes these changes in its own document once this design is accepted. Until then this document is the only place where they are written.

### 16.1 PROTOCOL.md

| # | Where | Addition |
|---|---|---|
| 1 | 6.1, label table | The label `venue-vault/key`, `L` = 32, no generation counter (the field is written as `00 00 00 00`), output: the key of a venue vault record. It is not a signing key. The vector `derive/info` gains this label at account index 0 and 1. |
| 2 | 6.1, rules | A sentence on the vault key: it protects the credential of a real-money account with a key derived from a phrase that may be a devnet phrase. Either the rule that a phrase typed into a devnet page MUST NOT be used where value is at stake gains this stated exception, or the label is not added and `vault` mode is dropped (owner decision 4). |
| 3 | 6, a new section "Venue vault record" | The layout, AAD, `VenueVaultPayload` and reader rules of section 4.2, with `ct_len` from 1 to 2048 and field 8 `tally`, a `list<TallyEntry>(64)`. Magic `NISCOA-VV`, version 1, venue tag 1 = Bitfinex, aead 1 = XChaCha20-Poly1305. One reader error for every failure. |
| 4 | 6.5 | The browser wallet worker MAY hold one third-party venue credential, a Bitfinex API key and secret, in wasm memory. It is zeroized on lock. It is stored only inside a venue vault record. The worker MAY open the authenticated venue socket, one connection at a time, to a URL compiled into the package. The page holds the credential only while it is typed. |
| 5 | 7.6 | A note: client code uses the tags `NISCOA-WREQ-V1` (Keccak-256, section 6.8) and `NISCOA-SREQ-V1` (SHA-256 over the serialized transaction, section 7.4), the node uses the tag `NISCOA-WLPOW-V1` (SHA-256, the waitlist stamp of section 8.2), and client code uses the text `niscoa-bfx-gid-v1` (section 4.8) for local hashes. They are not protocol hashes. They are listed so that no protocol tag reuses them or is a prefix of them. `NISCOA-VV` is a magic, like `NISCOA-KS`. |
| 6 | 11 | Two rows. A stolen keystore file together with a vault file: offline guessing at Argon2id cost opens the Bitfinex credential. Whoever serves the web app: reads a venue credential when it is typed or opened. Both refer to LIVE-TRADING 9.1. |
| 7 | 12 | A row: storage for a real-money venue credential that does not depend on the Niscoa phrase. Consequence: in `vault` mode, whoever has the phrase and the vault file can trade on the Bitfinex account. |
| 8 | 13 | The vectors `vault/decrypt` (a fixed entropy, account index, nonce and payload, and the record bytes, including one payload with a full tally of 64 entries) and `vault/reject` (each reader rejection, `ct_len` 0 and 2049 among them, and a record opened under another account index). |

### 16.2 ARCHITECTURE.md

| # | Where | Addition |
|---|---|---|
| 1 | 1, diagram and rule 1 | The worker also holds a Bitfinex credential and opens the authenticated Bitfinex socket, one connection at a time: a probe without the dead man switch, then, when the switch is on and the key can trade, an armed connection (LIVE-TRADING 4.4). The page talks to the router and RPC hosts of the Wallet venue. Outside wallets sign swaps. |
| 2 | 1, rule 3 | Four venues with the money classes of LIVE-TRADING 2.1: Paper, Devnet, Bitfinex and Wallet. The label rules of LIVE-TRADING 2.2. |
| 3 | 1, scope | A row for live trading that refers to LIVE-TRADING 13. |
| 4 | 2 | The crates of LIVE-TRADING 3.1 in the layout and the dependency table. `niscoa-bfx-sim` is native only and MUST NOT depend on `niscoa-venue-bitfinex`. The git-ignored folder `captures/`. |
| 5 | 3 | Contracts for `niscoa-venue-bitfinex` (LIVE-TRADING 4.3), `niscoa-bfx-sim` (4.19), `niscoa-evm-guard` (6.8), `niscoa-solana` (7.4) and `niscoa-guard-wasm`. In 3.2: the `vault` module (4.2). |
| 6 | 3.8 | The flags `--waitlist-dir`, `--waitlist-recipient`, `--trusted-proxy` and `--public-origin`. `--public-origin` is required with `--waitlist-dir`. Without it the node refuses to start. The waitlist store (8.3), opened in redb's `SingleWriter` mode. Client addresses are held in memory for up to one hour and never written. The `waitlist` subcommands (8.4). `remove` and `purge` refuse while the node runs. Reading `csp.json` and sending two policies (9.2). `/live.json` with `Cache-Control: no-store`. |
| 7 | 3.9 | The venue group and the cargo features `bitfinex`, `bitfinex-live` and `test-venues`. The export `venueBuild()`. The exports of LIVE-TRADING 4.16. `BitfinexMarket.maxQty`. The size of each group against the budget (open item 9). |
| 8 | 4 | The waitlist routes (LIVE-TRADING 8.2). |
| 9 | 5.1, 5.2 | The web modules of LIVE-TRADING 3.2, `public/live.json` and `test/mocks/`. |
| 10 | 5.3 | The waitlist section and the footer link. `WAITLIST` in `site.config.ts`. The form posts to `${NODE_URL}/v1/waitlist` with a stamp computed by `crypto.subtle.digest` (LIVE-TRADING 8.2, 8.5). |
| 11 | 5.4 | The routes `/app/venues/bitfinex` and `/app/venues/wallet`. Venue labels for four venues (LIVE-TRADING 2). |
| 12 | 5.5 | The exception: the worker owns the authenticated Bitfinex socket and the venue group. The `bfx.` methods, `bfx.confirmMode` and the `tally` parameter of both connect methods among them, and the `WorkerEvent` messages, including the events `vault`, `tally` and `idle`, which the leader tab does not repeat (LIVE-TRADING 4.17). The link page signs its statement through `WalletGate.linkSignEvm`, `WalletGate.linkSignSolana` and `WalletGate.linkSignBitcoin` (LIVE-TRADING 6.8). The secrets that cross: the API key and secret, page to worker. The worker imports the two market files. |
| 13 | 5.6 | The Bitfinex venue: market data from the feed `Terminal`, the account from the worker. The Wallet venue: the page, the router and RPC hosts, the guard, the gate, the wallet. |
| 14 | 5.7 | `maxQty` from index 4 of `pub:info:pair`. `markets.bitfinex-test.json` for the paper pairs. `update-markets.mjs` writes both files. Today it drops test pairs. |
| 15 | 5.8 | The brand token `--c-real`. `applyAppearance` MUST NOT set it. |
| 16 | 5.9 | The keys `niscoa.venue.bitfinex.v1`, `niscoa.venue.bitfinex.tally.v1`, `niscoa.wallet.last.v1`, `niscoa.swap.settings.v1`, `niscoa.swap.tally.v1`, `niscoa.swap.solana.rpc.v1`, `niscoa.live.ack.v1`, and the object store `live_journal`. `niscoa.venue.bitfinex.tally.v1` holds the sent-order tally as a `TallyEntry` list. It is not a secret. The worker keeps its own copy of the tally for its whole life and adds it at every connect. The page holds the 24 hour rule in a new worker, after a reload or a wallet `lock`, in both modes. In `vault` mode the worker takes the union with the sealed tally, which resists a script that edits the stored tally but not one that withholds or replaces the vault file (LIVE-TRADING 4.15). The list of things never stored gains the Bitfinex secret in the clear. |
| 17 | 5.10 | Two policies, `csp.json`, the `connect-src` table and the node's checks (LIVE-TRADING 9.2). The note that every `connect-src` host is a path out for data. The narrower worker policy, a G1 condition once open item 36 is settled. |
| 18 | 5.12 | The third HTML entry `privacy/index.html`. The build flags and build checks of LIVE-TRADING 3.4. |
| 19 | 6 | `pnpm build:wasm` with cargo features, `pnpm build:guard`, `pnpm build:test`, the simulator command, Anvil, Surfpool and `solana-test-validator`, and the CI jobs of LIVE-TRADING 11.8. The tool pins of LIVE-TRADING 11.1: release tarballs with a committed SHA-256, or an image digest, never an install script. The fork block rule of 11.1. The wasm import check against `web/wasm-imports.allow` and the committed list of crates that depend on `web-sys` or `js-sys` (LIVE-TRADING 9.4). |
| 20 | 7 | The rows of LIVE-TRADING 12. |

### 16.3 API.md

| # | Where | Addition |
|---|---|---|
| 1 | 1.1 | The unsubscribe route takes a form body and answers `text/plain`. It is the one exception to the JSON rule. |
| 2 | 1.6 | The waitlist limits of LIVE-TRADING 8.2. With `--trusted-proxy <ip>`, the client address of a connection from that address is the last entry of `X-Forwarded-For`, for every limit per client address. |
| 3 | 1.7 | The `Origin` rule of the waitlist routes (LIVE-TRADING 8.2, rule 6): an `Origin` passes when it equals the `--public-origin` value or a `--cors-origin` value in scheme, host and port, the host compared without case and a missing port read as the scheme's default. A request with no `Origin` passes. The unsubscribe route is exempt (rule 8). |
| 4 | 1.8 | `NodeErrorType` gains `invalid_email` (HTTP 422), `invalid_stamp` (HTTP 422) and `origin_not_allowed` (HTTP 403). The HTTP table gains 403. New types: `VenueErrorType` (LIVE-TRADING 4.18, `venue_session_changed` among them) and `VenueRefusal` (4.15), thrown by the venue group, and `ConnectErrorType` = `"wallet_rejected" \| "wallet_unsupported" \| "wallet_error"` (5.4), used on the page. `ErrorType` becomes the union of these and the four existing types. A spelling shared with an existing type keeps its meaning: `unknown_market`, `quote_not_supported`, `post_only_needs_gtc`, `invalid_price` and `below_min_qty` mean in `VenueRefusal` what they mean in `PaperRefusal`. |
| 5 | 1.8 | `DenyReason` (LIVE-TRADING 6.9) and `SolDeny` (7.9) are listed as types of their own. They are returned in verdicts, as `previewOrder` returns reasons in a `Decision`. They are not error types. A guard export that cannot read its input throws `malformed` or `invalid_request`. |
| 6 | 2.2 | `Tif`: `fok` is accepted by the Bitfinex venue and still refused everywhere else. |
| 7 | 3 | A section "Waitlist" with the three routes and the types `WaitlistStamp`, `WaitlistJoin`, `WaitlistRemove` and `WaitlistAck` (LIVE-TRADING 8.2). Join and remove carry a `stamp`. The stamp rule and `WAITLIST_POW_BITS` (open item 42). |
| 8 | 5.1 | A third group, venue, in the worker, behind the cargo feature `bitfinex`. Its exports take the Bitfinex API key and secret. This is the one exception to "no export takes a key". The guard package `niscoa-guard-wasm` is a second package, loaded on the page when needed. Its exports take no key and do no I/O. |
| 9 | 5.4 | `BfxMethods` joins `WalletMethods` in the request union, with `bfx.confirmMode`, the `tally` parameter of `bfx.connectWithKey` and `bfx.connectFromVault`, and the `paused` parameter of `bfx.preview` and `bfx.place`. The `VenueEvent` kinds `idle` and `tally`. Rule 4: a `bfx.` method needs no `Wallet`, except `bfx.connectWithKey` with `store` true and `bfx.connectFromVault`, which fail with `wallet_locked`. Rule 7: the worker also sends `WorkerEvent` messages, which have no `id`, and opens the authenticated Bitfinex socket, one connection at a time (LIVE-TRADING 4.4). The table of secrets gains the API key and secret in `bfx.connectWithKey` and the password in `bfx.setPolicy`, both page to worker. Development builds only: `bfx.recording`. |
| 10 | 5.5 | `BitfinexMarket` gains `maxQty: Qty \| null`. |
| 11 | 5.6, 5.7 | The venue group exports (LIVE-TRADING 4.16), `venueBuild()`, and the mapping of the Rust `VenueError` variants to `VenueErrorType`. The guard package exports (6.8 and 7.4) and their errors. |
| 12 | 6 | Rows for the new types. In `niscoa-venue-bitfinex`: `BfxSessionState` (with `checking`, `confirming` and `arming`), `BfxStatus` (with `dmsActive`), `TallyEntry`, `RiskPolicy`, `BfxOrderRequest`, `BookTop`, `OrderPreview`, `CancelTarget`, `VenueOrderState`, `VenueOrder`, `VenueFill`, `VenueBalance`, `AccountView`, `VenueEvent`, `VenueRefusal`, `VenueErrorType`, `BitfinexMode` (Rust `BfxMode`), and a third `Liquidity` enum with the same JSON. In `niscoa-wasm`: `VenueVaultFile`. `VenueOutput` is the Rust `Output` of `niscoa-venue-bitfinex`. In `niscoa-evm-guard`: `EvmRequest`, `StepKind`, `StepSummary`, `GuardStep` (Rust `Step`), `GuardVerdict` (Rust `Verdict`), `PermitSingle`, `SignedPermit`, `BlockRef`, `DenyReason` (with the values of LIVE-TRADING 6.9). In `niscoa-solana`: `SolanaStep` (Rust `SolStep`, whose `SolSummary` has the JSON of `StepSummary`, with `transactionBase64` and `transactionHash`), `SolDeny` (with the values of LIVE-TRADING 7.9). In `niscoa-node`: `WaitlistStamp`, `WaitlistJoin`, `WaitlistRemove`, `WaitlistAck`. |
| 13 | 6.8 | TypeScript only: `Venue`, `MoneyClass`, `WalletFamily`, `NetworkClass`, `VenueLabel`, `BfxMethods`, `WorkerEvent`, `ChainFamily`, `WalletSource`, `DetectedWallet`, `ConnectedAccount`, `ConnectState`, `WalletHub`, `WalletGate` (with `linkSignEvm`, `linkSignSolana` and `linkSignBitcoin`), `SwapRecord`, `ConnectErrorType`. |

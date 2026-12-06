# Handoff

Where Niscoa stands on 2026-12-06 and what to do next, in order. Read this first when picking the work back up.

## What Niscoa is

Post-quantum currency plus an open source trading platform. Users trade with their own Bitfinex key or their own wallet, in their own browser. Niscoa never holds anyone's funds or keys.

## Done

| Part | State |
|---|---|
| `niscoa-types` | Built and tested. Shared types, wire helpers, 2^53 time bounds. |
| `niscoa-book` | Built and tested. Order book and matching. |
| `niscoa-feed` | Built and tested. Bitfinex L3 feed with security caps. |
| `niscoa-paper` | Built and tested. Paper trading account and fill model. |
| `niscoa-crypto` | Built and tested. ML-DSA plus Ed25519 composite signatures, SLH-DSA recovery, bech32m addresses, Argon2id plus XChaCha20-Poly1305 keystore, NCE encoding. |
| Website (`web/`) | Landing page, docs at `/docs/`, live candle chart. TypeScript and React, built with Vite. |
| Hosting files | `web/public/_headers` (strict CSP, HSTS), `_redirects`, `404.html`. |
| Design docs | `docs/PROTOCOL.md`, `ARCHITECTURE.md`, `API.md`, `LIVE-TRADING.md`, `SAFE.md`. |
| CI | `.github/workflows/ci.yml` with SHA-pinned actions, dependabot. Toolchain pinned to Rust 1.100.1. |
| Security | Audit run 1 (Cloudflare security-audit-skill) leads all fixed in code. |

## In flight when this was written

These may have finished or stopped. Check `git status` before anything else.

1. **Chart scroll lag fix** in `web/src/landing/candles/`. Uncommitted if present. Run the web checks, look at the Paper trading section while scrolling, then commit.
2. **Crypto rulings** in `crates/niscoa-crypto/` (many modified files, new `scrub.rs`, `tests/residue.rs`, moved test data, `deny.toml`, `.github/workflows/advisories.yml`). Uncommitted. Commit only if every crate test, clippy and fmt pass. Its open topics: the signed message M' does not bind the public key (mixed-key halves), and mixed-order Ed25519 points.

## Next, in order

1. **Put niscoa.com live.** Owner decision 2026-12-06: deploy once, when the product is done, together with the node VM. Until then only keep the domain safe at the registrar. When it is time: Cloudflare Pages from this repo. Build command `cd web && pnpm install --frozen-lockfile && pnpm build`, output `web/dist`, env `NODE_VERSION=26.14.0` and `PNPM_VERSION=12.25.1`. Then DNSSEC, SPF `v=spf1 -all` and DMARC reject records.
2. **Branch protection on `main`** (owner action on GitHub). Until it is set, CI blocks nothing.
3. **Docs pass 3.** The crypto rulings' doc patch list plus the leftover doc notes. Open decision: does the node's clock maximum survive a restart (persist it, or narrow the text in PROTOCOL 10 and ARCHITECTURE 3.8)?
4. **`niscoa-wallet` and `niscoa-ledger`.** Highest care. Review at maximum effort.
5. **`niscoa-wasm`.** The wallet's cryptography compiled to WebAssembly for the browser, run in a Web Worker. The CSP will then need `'wasm-unsafe-eval'` in `script-src`.
6. **`niscoa-node` and `niscoa-cli`.** The node is the first thing that needs a server: a VM behind Cloudflare at `api.niscoa.com`.
7. **Web app screens.** Trade, wallet, port and explorer under `/app/` are placeholders.
8. **Real trading** with the user's own Bitfinex key and wallet swaps, per `docs/LIVE-TRADING.md`. The owner must first answer decisions 1 to 23 in its section 15.
9. **The Safe on a test network**, per `docs/SAFE.md`.
10. **Waitlist** on Cloudflare Workers and D1. No VM needed.
11. **Security audit run 2 (deep)** before any release. Carry over: snapshot import reads positions and orders with no count cap, MarketEvent serde shape, web lockfile and install scripts, feed poison-record market close, chart reconnect loop.
12. **README** for the public repo.

## Smaller open items

- Hero loop leftovers: a soft dark crack as the sphere opens into the symbol, a notch at symbol to ring, a faint trace of the ring's hole inside the forming ribbon.
- Stub crates print unused-dependency warnings in clippy.
- React Bits is "MIT + Commons Clause": fine inside the website, but the components themselves may not be redistributed. Vendored files stay unmodified. Provenance and hashes are in `web/src/vendor/react-bits/README.md`.

## Rules that hold

- Never custody. The app never asks for another wallet's seed phrase.
- Apache-2.0 only.
- Site copy: no em dashes, no semicolons, no slogans, no unnecessary words. Dark only, no light mode.
- Never invent facts, audits, numbers, partners or domains on the site.
- Hero: four grain shapes (sphere, symbol, ring, ribbon) looping and dissolving into each other, one grain colour, the pointer stirs gently and never cuts a lane.

## Working notes (local only, not in git)

`.superpowers/` is git-ignored. On the owner's machine it holds:

- `sdd/progress.md`: full history of every job and decision.
- `sdd/OWNER-DECISIONS.md`: plain summary of the live trading decisions.
- `handoff/`: controller rulings (`RULINGS.md`), the landing design brief, shared agent rules, the audit brief, crypto spec notes and leftover doc notes.
- `workflows/`: the workflow scripts used so far.

The security audit report for run 1 is in `~/security-audit-skill/niscoa/run-1/`.

## Checks

```bash
cargo test --workspace && cargo clippy --workspace && cargo fmt --check
```

```bash
cd web && pnpm install --frozen-lockfile && pnpm test && pnpm build
```

Dev server: `cd web && pnpm dev` (port 5180).

# Niscoa

Niscoa is a post-quantum currency protocol and an open Rust trading platform.

- **Protocol.** Accounts sign with two algorithms at once (ML-DSA-87 and Ed25519) and keep a hash-based recovery key (SLH-DSA). It composes published standards and defines no new cryptographic primitive.
- **Wallet porting.** Owners of existing Bitcoin, Ethereum and Solana wallets can bind them to a Niscoa account with a signed link.
- **Trading.** A Rust order-by-order (L3) book, matching engine and paper-trading engine, with a web terminal.

## Status

Early devnet draft, under active construction. Nothing here has been audited, the devnet uses test assets with no value, and the code is not ready to protect real funds.

## Documents

- [docs/PROTOCOL.md](docs/PROTOCOL.md): cryptography, signed formats, wallet links, threat model.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): crates, interfaces, node API, web app, and what is real versus simulated.

The Rust workspace and the web app are being added in the commits that follow.

## Licence

Apache License 2.0. See [LICENSE](LICENSE).

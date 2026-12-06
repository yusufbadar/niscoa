# Niscoa architecture

This document is the engineering contract for the repository: code layout, crate interfaces, data flow and operation.

- `docs/PROTOCOL.md` is authoritative for cryptography and for every signed or hashed format. This file names those formats and never restates their bytes. If the two files disagree about a byte, PROTOCOL.md wins.
- `docs/API.md` is authoritative for JSON: every REST route, every WebSocket frame and every TypeScript type named here.

Conventions

- MUST, MUST NOT and MAY are normative.
- "PROTOCOL 8.5" means section 8.5 of `docs/PROTOCOL.md`.
- Rust signatures are the required public surface of a crate. An implementer MAY add items. An implementer MUST NOT rename, remove or change the meaning of an item listed here.
- Every time is Unix time in milliseconds, a `u64`, unless a type says otherwise.
- "The page" is the main thread of the browser tab. "The worker" is the wallet's dedicated Web Worker.
- A "core" is a library crate that holds logic: `niscoa-types`, `niscoa-crypto`, `niscoa-wallet`, `niscoa-ledger`, `niscoa-book`, `niscoa-feed` (default features) and `niscoa-paper`.

## 1. Shape of the system

```
 user's device                                                      operator's machine
+--------------------------------------------------------------+   +-----------------------------------+
| browser tab                                                  |   | niscoa-node (Rust, axum)          |
|                                                              |   |                                   |
|  page thread                      wallet worker              |   |  sequencer loop (single writer)   |
| +-----------------------------+  +------------------------+  |   |  devnet ledger: pending block,    |
| | React app (web/)            |  | niscoa-wasm, wallet    |  |   |    block log                      |
| | niscoa-wasm, terminal group:|  | group: phrase, keys,   |  |   |  sessions, budgets, reservations  |
| |   feed core, L3 book,       |<>| keystore, signing,     |  |   |  one order book per devnet market |
| |   paper engine, view model  |  | session keys           |  |   |  labelled bot, faucet             |
| +------^---------------^------+  +------------------------+  |   +-----------------^-----------------+
+--------|---------------|-------------------------------------+                     |
         |               +------------- REST and WebSocket under /v1 ---------------+
         | WebSocket opened by the page itself
 wss://api-pub.bitfinex.com/ws/2   (raw order book, trades, ticker, candles)

 niscoa (CLI): the same Rust wallet code, native. It talks to a node under /v1.
               It MAY read Bitfinex over its own connection, for its own user.
```

Rules that shape everything

1. **Secrets stay on the device.** Phrases and keys are created, stored and used inside the wallet worker or the CLI. No node receives a user secret. In the browser the page thread never holds a key.
2. **Market data is read by each browser directly and is never relayed.** The Bitfinex Market Data Terms forbid redistribution. Each user's own client opens its own WebSocket to Bitfinex. The node has no Bitfinex connection, no proxy route and no cache of Bitfinex data. Recorded Bitfinex frames MUST NOT be committed to the repository.
3. **Two venues, always labelled.**
   - *Paper*: live Bitfinex data in the browser. Orders are simulated locally by the paper engine. It needs no account and no node.
   - *Devnet*: Niscoa's own markets on a node. Orders are signed by a session key, matched by the node and settled on the devnet ledger.
   - Every screen, order, fill, position, balance and exported record names its venue. The two venues never share an order book, a balance or a market key.
4. **No floats in any core.** Prices, quantities and balances are fixed-point integers that count units of 10^-8. JSON carries them as decimal strings. No core contains an `f32` or an `f64`.
5. **Deterministic cores.** A core takes time and randomness as arguments. It reads no clock, no environment variable, no file and no socket. The same inputs give the same outputs, byte for byte.

Scope of v1

| Priority | Content |
|---|---|
| P0, must work end to end | Landing page. Paper terminal on Bitfinex USD-quoted pairs read directly by the browser: L3 book shown as price levels with order count and own quantity, tape, chart from the WebSocket candle snapshot, limit orders (GTC, IOC, post-only) and marketable paper orders, positions, P&L. Create account (24-word phrase, keystore), Register, faucet, balances, transfer. Session grant, devnet limit order place and cancel against the labelled bot, fills settled to trading balances. |
| P1, should work | RecoveryRotate. Wallet links: EIP-191 from an external wallet, Solana raw message, then Bitcoin BIP-322 "simple" for P2WPKH, and the demo wallet. Explorer, devnet candles, paper journal, statistics, equity curve and export/import, appearance presets and custom colours, CLI. |
| P2, not in v1 | See the list below. |

Not in v1 (P2). PROTOCOL 12 states the consequence of each.

- X-Wing KEM, `SetKemKey`, seal and open, KEM keys anywhere. Payload tag 2, the HKDF label `xwing/seed` and suite id `0x02` stay reserved.
- `LinkCommit`, BIP-137, the Solana off-chain envelope, contract wallets.
- Timelocked account-key `Rotate` and `CancelRotation`, a pending-rotation record, a `rotation_delay_blocks` parameter.
- Request envelopes and header signatures, the contexts `niscoa/req/v1` and `niscoa/auth/v1`, idempotency-key headers, a node route that simulates grant evaluation. The wallet previews evaluation locally (section 3.3).
- A market-data proxy in the node and any `/v1/proxy` route. The feed's native transport inside the node. The CLI MAY use that transport.
- A devnet market order kind (a marketable limit with IOC stands in), FOK on the devnet, amend, self-trade modes other than cancel-taker.
- Paper: latency simulation, trade-through fills capped by the trade's quantity (fill rule 8 of section 3.7), quote assets other than USD, short positions.
- Appearance import and export as JSON, live contrast badges, a designed layout below 1024 px (a stacked fallback exists, section 5.11).
- Verifiable settlement, order books that survive a restart, light-client proofs, governance code. One unset `ChainParams` field, `link_sunset_height`, is the only trace.
- A main network. The hrp `nis` is reserved. CLI, wasm and UI expose `tnis` only.

## 2. Repository layout

```
Cargo.toml              workspace: resolver 3, edition 2024, rust-version 1.95, shared dependency versions, lints
Cargo.lock
rust-toolchain.toml     pins Rust 1.100.1 exactly, target wasm32-unknown-unknown, rustfmt, clippy
rustfmt.toml            edition 2024, max_width 110
LICENSE                 Apache License 2.0
README.md
.github/
  workflows/ci.yml      continuous integration: the Rust and Web jobs of section 6
  dependabot.yml        weekly update proposals for the crates and the CI actions
crates/
  niscoa-types/         fixed-point numbers, ids, shared enums, market-data types (module md)
  niscoa-crypto/        suite S1, canonical encoding (NCE), every protocol object, typed signing, keystore
  niscoa-wallet/        phrase, account keys, transaction and session building, wallet links
  niscoa-ledger/        ledger state machine, blocks, state root, block-log framing
  niscoa-book/          L3 order book and matching engine
  niscoa-feed/          Bitfinex WebSocket v2 protocol core (sans-IO); native transport behind a feature
  niscoa-paper/         paper account: queue-aware fills, positions, P&L, journal, statistics
  niscoa-node/          binary niscoa-node: REST and WebSocket server, sequencer, devnet matching, bot
  niscoa-wasm/          wasm-bindgen package for the web app: wallet group and terminal group
  niscoa-cli/           binary niscoa
docs/
  PROTOCOL.md           cryptography, signed formats, threat model
  ARCHITECTURE.md       this file
  API.md                wire contract: REST, WebSocket, TypeScript types
web/                    Vite project: static landing page and the React app (section 5)
niscoa-logo-kit/        brand source files (symbol, favicon set)
```

Crate dependencies. A crate MUST NOT depend on a workspace crate that its row does not list.

| Crate | Depends on | Builds for wasm32 | Kind |
|---|---|---|---|
| `niscoa-types` | none | yes | library |
| `niscoa-crypto` | `types` | yes (section 3.2, "Features and targets") | library |
| `niscoa-wallet` | `types`, `crypto` | yes, without the `legacy-derive` feature | library |
| `niscoa-ledger` | `types`, `crypto`, `wallet` | yes | library |
| `niscoa-book` | `types` | yes | library |
| `niscoa-feed` | `types` | yes, without the `native` feature | library |
| `niscoa-paper` | `types`, `book` | yes | library |
| `niscoa-node` | `types`, `crypto`, `wallet`, `ledger`, `book` | no | binary and library |
| `niscoa-wasm` | `types`, `crypto`, `wallet`, `book`, `feed`, `paper` | yes (it is the wasm package) | `cdylib` and `rlib` |
| `niscoa-cli` | `types`, `crypto`, `wallet` (feature `legacy-derive`), `ledger`, `feed` (feature `native`) | no | binary |

Reading the table

- `niscoa-book` and `niscoa-feed` depend on `niscoa-types` only, for the shared market-data types. They do not depend on each other.
- `niscoa-node` does not depend on `niscoa-feed` or `niscoa-paper`. It emits `niscoa_types::md::MarketEvent` for devnet markets itself.
- `niscoa-ledger` uses `niscoa-wallet` for one thing: `niscoa_wallet::link`, which renders link statements and verifies legacy signatures.
- `niscoa-wasm` does not depend on `niscoa-ledger`. Validation happens on the node.
- `"yes"` means `cargo check --target wasm32-unknown-unknown -p <crate>` MUST pass. `niscoa-crypto` needs `--features wasm-js` for that command, and `niscoa-wallet` and `niscoa-ledger` need `--features niscoa-crypto/wasm-js` (section 3.2).

Workspace rules

- `unsafe_code = "forbid"` in every crate.
- `niscoa-types`, `niscoa-ledger`, `niscoa-book` and `niscoa-paper` carry `#![deny(clippy::float_arithmetic)]`. `niscoa-crypto`, `niscoa-wallet` and `niscoa-feed` MUST NOT use floating-point types either.
- Hash maps MUST NOT be iterated on any path that produces output, a hash or an event. Ordered maps or explicit sorting are used there.
- Licence: Apache-2.0 for every crate and for `web/`.
- Every crate sets `publish = false`, so an accidental `cargo publish` fails. CI checks this (section 6).

## 3. Crate contracts

Rules for every core

- Time enters as an argument, `now_ms: u64`. Randomness enters as `&mut dyn niscoa_crypto::Entropy`.
- Arithmetic on amounts, prices, quantities, nonces and times is checked. An overflow is an error value. It is never a wrap and never a panic.
- A public function MUST NOT panic on any input. Lengths are checked before a slice is handed to a dependency.
- Error enums use `thiserror` and carry no secret.

JSON shape of Rust types. `docs/API.md` gives the exact TypeScript for each type. The serde implementations MUST follow these rules. The types of `niscoa_types::md` follow them, and `niscoa_types::wire` gives every other crate the helpers for plain `u64` fields: `u64_text` for ids and sequence numbers, `u64_number` for times and counts.

| Rust | JSON |
|---|---|
| struct field `issued_at_ms` | key `issuedAtMs` (camelCase) |
| enum without fields | lower-case text: `"buy"`, `"gtc"`, `"1h"`, `"eip191"`, `"testnet"`; several words are joined in `snake_case` |
| enum with fields | object with `"type"` naming the variant in `snake_case`; the fields sit beside it |
| `OrderKind` | an exception, as `niscoa-types` writes it: `{"limit":"<price>"}` or `"market"` |
| `Price`, `Qty`, `Amount`, and the raw `u64` fields `price_tick`, `qty_step`, `min_qty` | decimal string in whole units, for example `"0.0001"` |
| `OrderId`, trade ids, sequence numbers | decimal string, digits only |
| times, heights, nonces, generations, counts | JSON number; a value above 2^53 - 1 is an encoding error |
| `Hash32`, keys, signatures, salts, 16-byte nonces, `legacy_sig` | lower-case hex string |
| `Address` | the 64-character `tnis` text |
| `LegacyId` | the normalised text of PROTOCOL 9.2 |
| `Option<T>` without a value | `null`; a reader also accepts the key being absent |

Protocol objects are JSON-only in serde. They MUST NOT be given to a binary serde format. Their binary form is NCE.

JSON golden files. A crate that defines a type with a JSON form in `docs/API.md` has a test that writes one example of the type, compares it with `crates/<crate>/tests/golden/<Type>.json` and reads it back. The web tests parse the same files with the types of `web/src/lib/api/types.ts`. `niscoa-types` keeps its examples inside its test code.

Test vectors. PROTOCOL 13 names the vectors. Each crate below lists the vectors it owns. A vector lives in `crates/<crate>/tests/vectors/<name>.json`, where `<name>` is the PROTOCOL name with `/` replaced by `.`. The implementation produces the file once, it is checked against a second implementation where one exists, and it is then frozen. A test fails when the code no longer reproduces a frozen file.

### 3.1 niscoa-types

Purpose: plain data shared by every crate. Fixed-point numbers, identifiers, trading enums and the market-data types.

MUST NOT: contain cryptography, I/O, a clock or a float. MUST NOT depend on a workspace crate.

Public API (complete; the crate is built)

```rust
pub const SCALE: u64 = 100_000_000;
pub const DECIMALS: u32 = 8;

pub struct Price(i64);        // quote units per base unit
pub struct Qty(u64);          // quantity of the base asset
pub struct Notional(i128);    // price times quantity, in quote units
pub struct Amount(u128);      // ledger balance
// Each of the four: ZERO, MAX, from_raw, raw, parse(&str), parse_rounded(&str, Rounding),
// checked_add, checked_sub, is_zero, Display, FromStr, serde.
// Also: Price::MIN, Price::is_positive, Notional::MIN, Qty::parse_signed(&str) -> Result<(bool, Qty), FixedError>,
// From<Qty> for Amount, TryFrom<Notional> for Amount, TryFrom<Amount> for Qty.

pub enum Rounding { Down, Up, HalfEven }
pub enum FixedError { Empty, Invalid, Inexact, Overflow, Negative }
pub fn notional(price: Price, qty: Qty, rounding: Rounding) -> Notional;
pub fn parse_fixed(token: &str, scale: u32) -> Option<i64>;                      // exact, or None
pub fn parse_fixed_rounded(token: &str, scale: u32, rounding: Rounding) -> Option<i64>;

pub struct OrderId(pub u64);
pub struct TsNanos(pub u64);  // from_millis, as_millis. No wire type uses it; v1 times are u64 milliseconds.
pub struct AssetId(String);   // 1 to 16 characters of A-Z and 0-9; MAX_LEN, as_str
pub struct MarketId(String);  // "BASE-QUOTE"; new, as_str, base, quote, base_asset, quote_asset
pub enum AssetIdError { Empty, TooLong, InvalidChar }
pub enum MarketIdError { MissingSeparator, Base(AssetIdError), Quote(AssetIdError), SameAsset }
pub struct ParseU64Error;

pub enum Side { Bid, Ask }    // text "buy" and "sell"; opposite, as_str
pub enum Tif { Gtc, Ioc, Fok }
pub enum OrderKind { Limit(Price), Market }   // limit_price
pub enum Timeframe { M1, M5, M15, M30, H1, H4, D1, W1 }
// Timeframe: ALL, duration_ms, bitfinex_key() -> Option<&'static str> (None for H4),
// bitfinex_source() -> (Timeframe, u32) (H4 gives (H1, 4)).
pub struct ParseEnumError { /* private */ }   // expected() -> &'static str

pub mod md {
    pub struct L3Order { pub id: OrderId, pub side: Side, pub price: Price, pub qty: Qty }
    pub enum L3Delta { Set(L3Order), Remove { id: OrderId, side: Side } }
    pub struct BookMeta { pub seq: Option<u64>, pub venue_time_ms: Option<u64>, pub recv_time_ms: Option<u64>, pub verified: Option<bool> }
    pub struct Trade { pub id: u64, pub time_ms: u64, pub price: Price, pub qty: Qty, pub taker_side: Side }
    pub struct Ticker { pub bid: Option<Price>, pub ask: Option<Price>, pub last: Option<Price>, pub volume_24h: Amount,
                        pub high_24h: Option<Price>, pub low_24h: Option<Price>, pub change_24h: Option<Price>, pub change_24h_bps: Option<i32> }
    pub struct Candle { pub open_time_ms: u64, pub timeframe: Timeframe, pub open: Price, pub high: Price, pub low: Price, pub close: Price, pub volume: Amount }
    pub enum FeedState { Connecting, Subscribing, Live, Resyncing, Stale, Closed }
    pub enum MarketEvent {
        BookSnapshot { market: MarketId, meta: BookMeta, depth: Option<u32>, orders: Vec<L3Order> },
        BookBatch { market: MarketId, meta: BookMeta, deltas: Vec<L3Delta> },
        Trade { market: MarketId, trade: Trade },
        TradeSnapshot { market: MarketId, trades: Vec<Trade> },
        Ticker { market: MarketId, ticker: Ticker },
        Candle { market: MarketId, candle: Candle },
        CandleSnapshot { market: MarketId, timeframe: Timeframe, candles: Vec<Candle> },
        Status { market: MarketId, state: FeedState, reason: Option<String> },
    }
    // MarketEvent::market(&self) -> &MarketId
    // JSON: the time fields are numbers no larger than 2^53 - 1 (wire::u64_number). Writing or reading
    // a larger time is an error. postcard carries any u64.
}

pub mod wire {
    // For #[serde(with = "...")] on a u64 or Option<u64> field. Human-readable formats as below.
    // Binary formats carry the raw integer.
    pub mod u64_text { /* serialize, deserialize */ }          // canonical decimal digits in a string
    pub mod option_u64_text { /* serialize, deserialize */ }   // the same, or null
    pub mod u64_number { /* serialize, deserialize */ }        // a JSON number from 0 to MAX_SAFE_INTEGER
    pub mod option_u64_number { /* serialize, deserialize */ } // the same, or null
    pub const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;
}
```

Behaviour

- Text input is exact. `parse` fails instead of rounding. `parse_rounded` exists for totals that a venue computed in floating point, such as a candle volume, and for nothing that is matched or settled.
- With a human-readable serde format the numbers, `OrderId` and `TsNanos` are decimal strings and the enums are lower-case words. With a binary serde format they are raw integers and variant indices.
- `MarketEvent` and `L3Delta` carry their tag inside the object. They work with JSON and JavaScript objects only.
- The rustdoc of `md` fixes the JSON of every market-data type and the ordering duties of a producer. Both producers, `niscoa-feed` and `niscoa-node`, MUST meet them:
  - a book stream starts with `BookSnapshot`, followed by `Status` with state `Live`;
  - a trade stream starts with `TradeSnapshot`, oldest trade first, and sends one again after every reconnection;
  - a trade is sent as `Trade` at most once;
  - a `Status` with any state other than `Live` precedes the events it describes.
- `Side::Bid` is the buy side and `Side::Ask` the sell side everywhere, including NCE (section 3.2).

Required tests: unit tests for every parser and formatter, property tests for parse and display round trips, JSON golden tests for every `md` type. They exist in `crates/niscoa-types/tests/` and in the module tests.

Targets: native and wasm32. No features.

### 3.2 niscoa-crypto

Purpose: the one crate in which bytes are exact. It holds suite S1, the canonical encoding, every object that PROTOCOL.md defines in NCE, the typed signing and verifying functions, key derivation from a seed, and the keystore.

Placement rules

- NCE lives here: module `nce`. `Canonical` is implemented here for the `niscoa-types` types that appear in signed objects.
- Every object that PROTOCOL.md defines as NCE lives here: module `proto`. Other crates use these types and MUST NOT define a second encoding of them.
- The function that signs bytes with an account or session key is private to this crate. The public signing functions take a protocol object. There is one per row of the context registry (PROTOCOL 3.2) and one for the recovery key.

MUST NOT

- expose a function that signs caller-chosen bytes or a caller-chosen ctx with an account, session or recovery key;
- contain a KEM, a key-encapsulation dependency, or a derivation with the reserved label `xwing/seed`;
- fall back to deterministic signing when the random generator fails;
- print, log or `Debug`-format a secret;
- read a clock, a file or the network.

Public API: randomness, hashing, keys

```rust
pub trait Entropy { fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError>; }
pub struct OsEntropy;                               // impl Entropy with the operating-system generator

pub struct Hash32(pub [u8; 32]);                    // Display and FromStr: 64 lower-case hex digits
pub fn sha3_256(parts: &[&[u8]]) -> Hash32;         // SHA3-256 of the concatenation of parts
pub fn sha512(parts: &[&[u8]]) -> [u8; 64];
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool;           // constant time in the contents

pub struct AccountPublicKey(/* 2624 bytes */);      pub struct AccountSignature(/* 4691 bytes */);
pub struct SessionPublicKey(/* 1984 bytes */);      pub struct SessionSignature(/* 3373 bytes */);
pub struct RecoveryPublicKey(/* 64 bytes */);       pub struct RecoverySignature(/* 29792 bytes */);
// Each of the six: pub const LEN: usize; from_bytes(&[u8]) -> Result<Self, CryptoError> (length check only);
// as_bytes(&self) -> &[u8]; Clone, PartialEq, Eq; Canonical as [LEN]; serde as hex.
// Keys and signatures above 64 bytes are heap-backed.
impl AccountPublicKey { pub fn is_well_formed(&self) -> bool; }       // PROTOCOL 3.4
impl SessionPublicKey { pub fn is_well_formed(&self) -> bool; }
// is_well_formed decodes the Ed25519 part with curve25519-dalek's CompressedEdwardsY::decompress_rfc8032,
// which rejects a y coordinate not below 2^255 - 19, and then refuses a point of small order.
// CompressedEdwardsY::decompress and ed25519_dalek::VerifyingKey::from_bytes accept non-canonical
// encodings and MUST NOT be used for this check. The strict verification of PROTOCOL 3.3 decodes A and R
// the same way.

pub struct AccountSecret(/* xi [32] || ed_seed [32] */);
impl AccountSecret {
    pub fn from_seed(seed: &[u8; 64]) -> Self;
    pub fn public_key(&self) -> AccountPublicKey;
}
pub struct SessionSecret(/* xi [32] || ed_seed [32] */);
impl SessionSecret {
    pub fn generate(rng: &mut dyn Entropy) -> Result<Self, CryptoError>;
    pub fn from_seed(seed: &[u8; 64]) -> Self;
    pub fn to_seed(&self) -> zeroize::Zeroizing<[u8; 64]>;   // for the CLI session file; niscoa-wasm MUST NOT export it
    pub fn public_key(&self) -> SessionPublicKey;
}
pub struct RecoverySecret(/* SK.seed [32] || SK.prf [32] || PK.seed [32] */);
impl RecoverySecret {
    pub fn from_seed(seed: &[u8; 96]) -> Self;
    pub fn public_key(&self) -> RecoveryPublicKey;
    pub fn commitment(&self) -> Hash32;                      // recovery_commit of its public key
}
pub fn recovery_commit(recovery_pk: &RecoveryPublicKey) -> Hash32;

// The generic combiner, verification only. It exists to run the two RFC 10073 vectors and accepts an empty ctx.
pub enum MlDsaSet { MlDsa44, MlDsa65, MlDsa87 }
pub fn composite_verify(set: MlDsaSet, label: &[u8], ctx: &[u8], public_key: &[u8], message: &[u8], signature: &[u8]) -> bool;

// Strict Ed25519 of PROTOCOL 3.3: canonical decoding of A and R, no small order, S below L, cofactorless
// equation. The Ed25519 half of every composite and the SolanaRaw verifier of niscoa-wallet use it.
pub fn ed25519_verify_strict(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool;

pub enum CryptoError { Entropy, InvalidLength, AuthNotAllowed, SelfCheckFailed, Nce(nce::NceError) }
```

Public API: addresses

```rust
pub const SUITE_S1: u8 = 0x01;
pub const HRP: &str = "tnis";

pub struct Address(/* [u8; 33]: suite id, then commitment */);
impl Address {
    pub fn from_keys(account_pk: &AccountPublicKey, recovery_commit: &Hash32) -> Self;   // PROTOCOL 5
    pub fn from_payload(payload: [u8; 33]) -> Result<Self, AddressError>;                // suite id MUST be 0x01
    pub fn payload(&self) -> &[u8; 33];
}
// Display writes the lower-case 64-character tnis form. FromStr applies every decoder rule of PROTOCOL 5.
// Ord compares the 33 payload bytes. Canonical is the 33 bytes. serde is the text form.
pub enum AddressError { NotBech32m, NotLowerCase, WrongHrp, WrongLength, NonZeroPadding, UnknownSuite }
```

`Address` has one text form in v1, with hrp `tnis`. Text with hrp `nis` is refused with `WrongHrp`.

Public API: canonical encoding

```rust
pub mod nce {
    pub enum NceError { UnexpectedEnd, TrailingBytes, InvalidTag, InvalidMarker, TooLong, InvalidUtf8, InvalidText,
                        NotSorted, OutOfRange, UnsupportedVersion }
    impl NceError { pub const fn reason(&self) -> proto::Reason; }   // UnsupportedVersion, else Malformed

    pub trait Canonical: Sized {
        fn encode(&self, enc: &mut Encoder) -> Result<(), NceError>;
        fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError>;
    }
    pub fn to_bytes<T: Canonical>(value: &T) -> Result<Vec<u8>, NceError>;
    pub fn from_bytes<T: Canonical>(bytes: &[u8]) -> Result<T, NceError>;    // rejects bytes left over

    pub struct Encoder { /* output buffer */ }
    impl Encoder {
        pub fn new() -> Self;
        pub fn u8(&mut self, v: u8);    pub fn u16(&mut self, v: u16);   pub fn u32(&mut self, v: u32);
        pub fn u64(&mut self, v: u64);  pub fn u128(&mut self, v: u128); pub fn bool(&mut self, v: bool);
        pub fn raw(&mut self, bytes: &[u8]);                                             // [n]
        pub fn bytes(&mut self, bytes: &[u8], max: u32) -> Result<(), NceError>;         // bytes(max)
        pub fn string(&mut self, text: &str, max: u32) -> Result<(), NceError>;          // string(max)
        pub fn option<T: Canonical>(&mut self, value: &Option<T>) -> Result<(), NceError>;
        pub fn list<T: Canonical>(&mut self, items: &[T], max: u32) -> Result<(), NceError>;
        pub fn sorted_list<T: Canonical>(&mut self, items: &[T], max: u32, key: fn(&T) -> Vec<u8>) -> Result<(), NceError>;
        pub fn finish(self) -> Vec<u8>;
    }
    pub struct Decoder<'a> { /* input and position */ }
    impl<'a> Decoder<'a> {
        pub fn new(bytes: &'a [u8]) -> Self;
        pub fn u8(&mut self) -> Result<u8, NceError>;      // and u16, u32, u64, u128, bool
        pub fn raw<const N: usize>(&mut self) -> Result<[u8; N], NceError>;
        pub fn raw_vec(&mut self, len: usize) -> Result<Vec<u8>, NceError>;
        pub fn bytes(&mut self, max: u32) -> Result<Vec<u8>, NceError>;
        pub fn string(&mut self, max: u32) -> Result<String, NceError>;
        pub fn option<T: Canonical>(&mut self) -> Result<Option<T>, NceError>;
        pub fn list<T: Canonical>(&mut self, max: u32) -> Result<Vec<T>, NceError>;
        pub fn sorted_list<T: Canonical>(&mut self, max: u32, key: fn(&T) -> Vec<u8>) -> Result<Vec<T>, NceError>;
        pub fn finish(self) -> Result<(), NceError>;       // TrailingBytes when input is left
    }
}
```

Rules of `nce`

- `encode` refuses exactly the values that `decode` rejects. A value that passes `encode` decodes to an equal value, and `decode` then `encode` returns the input bytes.
- A length or count is compared with its maximum before any memory is reserved for the content.
- A sorted list is strictly ascending in the byte order of PROTOCOL 7.2. `sorted_list` checks it on both paths.
- `decode` of a protocol object enforces PROTOCOL 7.4 and the range rules of PROTOCOL 7.2. For `SessionGrant` it also enforces the field rules of PROTOCOL 10.1, as step 1 of PROTOCOL 10.2 requires. Rules that need chain state, and rules that have their own refusal reason, are not decode rules.
- The version byte of an object is read first. A wrong value is `UnsupportedVersion`.

`Canonical` for `niscoa-types`

| Type | NCE (PROTOCOL 7.2, 7.3) | Refused on both paths |
|---|---|---|
| `AssetId` | `AssetId` | nothing; the type is valid by construction |
| `MarketId` | `MarketId` | nothing |
| `Side` | `Side`: `Bid` is tag 1 (`Buy`), `Ask` is tag 2 (`Sell`) | |
| `Tif` | `Tif`: `Gtc` is tag 1, `Ioc` is tag 2 | `Fok`; tag 3 |
| `Price` | price, `u64` | a raw value below 1 |
| `Qty` | quantity, `u64` | 0 |
| `Amount` | amount, `u128` | nothing |
| `OrderId` | `u64` | nothing |

Public API: protocol objects

Field names, field order and types are those of PROTOCOL.md. The section that defines each object is given. Byte layouts are not repeated here.

```rust
pub mod proto {
    pub type ChainId = Hash32;  pub type TxId = Hash32;  pub type BlockHash = Hash32;  pub type GrantId = Hash32;

    // PROTOCOL 7.5
    pub const MAX_TX_BYTES: usize = 65_536;         pub const MAX_BLOCK_TXS: usize = 1_000;
    pub const MAX_BLOCK_BYTES: usize = 4_194_304;   pub const MAX_FILLS: usize = 500;
    pub const MAX_MEMO_BYTES: usize = 256;          pub const MAX_ASSETS: usize = 32;
    pub const MAX_MARKETS: usize = 64;              pub const MAX_LINK_ORIGINS: usize = 8;
    pub const MAX_ORIGIN_BYTES: usize = 128;        pub const MAX_LEGACY_SIG_BYTES: usize = 128;
    pub const MAX_LINKS_PER_ACCOUNT: usize = 16;    pub const MAX_GRANT_MS: u64 = 86_400_000;
    pub const MAX_LINK_VALIDITY_MS: u64 = 86_400_000;   pub const CLOCK_SKEW_MS: u64 = 60_000;

    // PROTOCOL 8.1, 8.2
    pub enum NetworkKind { Testnet }                 // tag 2. Tag 1 is reserved: it does not decode (NceError, malformed).
    pub struct GenesisConfig { pub version: u8, pub network_name: String, pub network_kind: NetworkKind, pub created_at_ms: u64,
                               pub salt: [u8; 16], pub sequencer: Address, pub sequencer_account_pk: AccountPublicKey,
                               pub sequencer_recovery_commit: Hash32, pub params: ChainParams }
    pub struct ChainParams { pub block_interval_ms: u32, pub assets: Vec<AssetSpec>, pub markets: Vec<MarketSpec>,
                             pub link_origins: Vec<String>, pub link_sunset_height: Option<u64> }
    pub struct AssetSpec { pub asset: AssetId, pub faucet_amount: Amount }
    pub struct MarketSpec { pub market: MarketId, pub price_tick: u64, pub qty_step: u64, pub min_qty: u64 }
    impl ChainParams {
        pub fn devnet() -> Self;                                         // the devnet defaults of PROTOCOL 8.2
        pub fn asset(&self, asset: &AssetId) -> Option<&AssetSpec>;
        pub fn market(&self, market: &MarketId) -> Option<&MarketSpec>;
    }
    pub enum GenesisError { UnsupportedVersion, InvalidNetworkName, InvalidKey, SequencerMismatch, InvalidParams }
    pub struct Chain { /* a validated GenesisConfig and its chain_id */ }
    impl Chain {
        pub fn new(genesis: GenesisConfig) -> Result<Self, GenesisError>;   // every rule of PROTOCOL 8.1 and 8.2
        pub fn genesis(&self) -> &GenesisConfig;
        pub fn chain_id(&self) -> &ChainId;
        pub fn params(&self) -> &ChainParams;
        pub fn sequencer(&self) -> &Address;
    }

    // PROTOCOL 8.3, 8.4
    pub struct TxBody { pub version: u8, pub chain_id: ChainId, pub account: Address, pub nonce: u64, pub valid_until_ms: u64, pub payload: Payload }
    pub enum Payload { Register(Register), Transfer(Transfer), Link(Link), RecoveryRotate(RecoveryRotate), Unlink(Unlink),
                       TradingDeposit(TradingDeposit), TradingWithdraw(TradingWithdraw), Faucet(Faucet), Settle(Settle) }
    pub struct Register { pub account_pk: AccountPublicKey, pub recovery_commit: Hash32 }
    pub struct Transfer { pub to: Address, pub asset: AssetId, pub amount: Amount, pub memo: String }
    pub struct Link { pub scheme: LegacyScheme, pub legacy_id: LegacyId, pub origin: String, pub nonce: [u8; 16],
                      pub issued_at_ms: u64, pub expires_at_ms: u64, pub legacy_sig: Vec<u8> }
    pub struct RecoveryRotate { pub new_account_pk: AccountPublicKey, pub new_recovery_commit: Option<Hash32> }
    pub struct Unlink { pub legacy_id: LegacyId }
    pub struct TradingDeposit { pub asset: AssetId, pub amount: Amount }
    pub struct TradingWithdraw { pub asset: AssetId, pub amount: Amount }
    pub struct Faucet { pub to: Address, pub asset: AssetId, pub amount: Amount }
    pub struct Settle { pub market: MarketId, pub fills: Vec<Fill> }
    pub struct Fill { pub maker: Address, pub taker: Address, pub taker_side: Side, pub price: Price, pub qty: Qty,
                      pub maker_order: OrderId, pub taker_order: OrderId }
    pub enum TxAuth { Composite { sig: AccountSignature }, Recovery { recovery_pk: RecoveryPublicKey, sig: RecoverySignature } }
    pub struct SignedTx { pub body: TxBody, pub auth: TxAuth }
    impl Payload { pub const fn tag(&self) -> u8; }
    impl TxBody { pub fn txid(&self) -> Result<TxId, NceError>; }

    // PROTOCOL 9
    pub enum LegacyScheme { Eip191, Bip322Simple, SolanaRaw }
    pub enum LegacyId { Evm { address: [u8; 20] }, BitcoinP2wpkh { program: [u8; 20] }, Solana { pubkey: [u8; 32] } }
    pub struct LinkRecord { pub legacy_id: LegacyId, pub account: Address, pub scheme: LegacyScheme, pub origin: String, pub nonce: [u8; 16],
                            pub issued_at_ms: u64, pub expires_at_ms: u64, pub legacy_sig: Vec<u8>, pub height: u64, pub time_ms: u64 }

    // PROTOCOL 8.6, 8.8
    pub struct AccountState { pub address: Address, pub keys: Option<KeyState>, pub nonce: u64, pub recovery_nonce: u64, pub balances: Vec<BalanceEntry> }
    pub struct KeyState { pub account_pk: AccountPublicKey, pub recovery_commit: Hash32, pub account_generation: u32, pub recovery_generation: u32 }
    pub struct BalanceEntry { pub asset: AssetId, pub main: Amount, pub trading: Amount }
    pub struct BlockHeader { pub version: u8, pub chain_id: ChainId, pub height: u64, pub prev: BlockHash, pub tx_root: Hash32,
                             pub tx_count: u32, pub state_root: Hash32, pub time_ms: u64 }
    pub struct SignedBlock { pub header: BlockHeader, pub txs: Vec<SignedTx>, pub sequencer_sig: AccountSignature }
    impl BlockHeader { pub fn hash(&self) -> BlockHash; }

    // PROTOCOL 10
    pub struct SessionGrant { pub version: u8, pub chain_id: ChainId, pub account: Address, pub session_pk: SessionPublicKey,
                              pub not_before_ms: u64, pub expires_at_ms: u64, pub salt: [u8; 16],
                              pub markets: Vec<MarketId>, pub budgets: Vec<Budget> }
    pub struct Budget { pub asset: AssetId, pub limit: Amount, pub per_order_max: Amount }
    pub struct SignedGrant { pub grant: SessionGrant, pub sig: AccountSignature }
    impl SessionGrant { pub fn grant_id(&self) -> Result<GrantId, NceError>; }
    pub struct SessionOpen { pub version: u8, pub chain_id: ChainId, pub grant_id: GrantId, pub issued_at_ms: u64 }
    pub struct GrantRevoke { pub version: u8, pub chain_id: ChainId, pub account: Address, pub grant_id: Option<GrantId>, pub issued_at_ms: u64 }
    pub struct OrderIntent { pub version: u8, pub chain_id: ChainId, pub account: Address, pub grant_id: GrantId, pub market: MarketId,
                             pub side: Side, pub price: Price, pub qty: Qty, pub tif: Tif, pub post_only: bool,
                             pub client_id: [u8; 16], pub expires_at_ms: u64 }
    pub struct SignedOrder { pub intent: OrderIntent, pub sig: SessionSignature }
    pub struct CancelIntent { pub version: u8, pub chain_id: ChainId, pub grant_id: GrantId, pub order_id: OrderId, pub issued_at_ms: u64 }

    // One variant per refusal reason named in PROTOCOL.md. as_str returns the PROTOCOL spelling.
    pub enum Reason {
        Malformed, UnsupportedVersion, WrongChain, Expired, AuthNotAllowed, SenderNotAllowed, AlreadyRegistered, NotRegistered,
        BadNonce, RecoveryKeyMismatch, InvalidSignature, Overflow, InvalidKey, AddressMismatch,
        UnknownAsset, ZeroAmount, InvalidRecipient, InsufficientBalance, KeyUnchanged, WrongFaucetAmount,
        UnknownMarket, EmptySettle, InvalidFill,
        LinkSchemeMismatch, LinkOriginNotAllowed, LinkTimeInvalid, LinkNotYetValid, LinkExpired, LinkNonceUsed, LinkExists, LinkLimit,
        InvalidLegacySignature, LinkNotFound, NotLinkOwner,
        GrantMismatch, StaleRequest, GrantNotYetValid, GrantExpired, GrantRevoked, SessionKeyReused, UnknownGrant,
        AccountMismatch, IntentExpired, ExpiryBeyondGrant, DuplicateClientId, MarketNotAllowed, InvalidPrice, InvalidQty, InvalidOrder,
        NoBudget, PerOrderLimit, BudgetExhausted, PostOnlyWouldCross, ReservedByOrders, OrderNotFound, OrderNotOpen,
    }
    impl Reason { pub const fn as_str(&self) -> &'static str; }       // "bad_nonce", "link_exists", ...
}
```

Every type in `proto` implements `Canonical`, `Clone`, `PartialEq`, `Eq`, `Debug` and JSON serde.

Public API: typed signing and verifying

```rust
pub mod proto {
    // ctx niscoa/tx/v1. Refuses a RecoveryRotate payload (AuthNotAllowed).
    pub fn sign_tx(key: &AccountSecret, body: TxBody, rng: &mut dyn Entropy) -> Result<SignedTx, CryptoError>;
    // SLH-DSA ctx niscoa/recover/v1. Refuses every payload except RecoveryRotate (AuthNotAllowed).
    pub fn sign_tx_recovery(key: &RecoverySecret, body: TxBody, rng: &mut dyn Entropy) -> Result<SignedTx, CryptoError>;
    // Checks the signature only: Composite under account_pk, Recovery under auth.recovery_pk. account_pk is ignored for Recovery.
    pub fn verify_tx(tx: &SignedTx, account_pk: &AccountPublicKey) -> bool;

    // ctx niscoa/block/v1
    pub fn sign_block_header(key: &AccountSecret, header: &BlockHeader, rng: &mut dyn Entropy) -> Result<AccountSignature, CryptoError>;
    pub fn verify_block_header(header: &BlockHeader, sig: &AccountSignature, sequencer_pk: &AccountPublicKey) -> bool;

    // ctx niscoa/grant/v1
    pub fn sign_grant(key: &AccountSecret, grant: SessionGrant, rng: &mut dyn Entropy) -> Result<SignedGrant, CryptoError>;
    pub fn verify_grant(grant: &SignedGrant, account_pk: &AccountPublicKey) -> bool;

    // ctx niscoa/grant-revoke/v1
    pub fn sign_grant_revoke(key: &AccountSecret, revoke: &GrantRevoke, rng: &mut dyn Entropy) -> Result<AccountSignature, CryptoError>;
    pub fn verify_grant_revoke(revoke: &GrantRevoke, sig: &AccountSignature, account_pk: &AccountPublicKey) -> bool;

    // ctx niscoa/session-open/v1
    pub fn sign_session_open(key: &SessionSecret, open: &SessionOpen, rng: &mut dyn Entropy) -> Result<SessionSignature, CryptoError>;
    pub fn verify_session_open(open: &SessionOpen, sig: &SessionSignature, session_pk: &SessionPublicKey) -> bool;

    // ctx niscoa/order/v1
    pub fn sign_order(key: &SessionSecret, intent: OrderIntent, rng: &mut dyn Entropy) -> Result<SignedOrder, CryptoError>;
    pub fn verify_order(order: &SignedOrder, session_pk: &SessionPublicKey) -> bool;

    // ctx niscoa/cancel/v1
    pub fn sign_cancel(key: &SessionSecret, cancel: &CancelIntent, rng: &mut dyn Entropy) -> Result<SessionSignature, CryptoError>;
    pub fn verify_cancel(cancel: &CancelIntent, sig: &SessionSignature, session_pk: &SessionPublicKey) -> bool;
}
```

Rules of signing

- These are the only public functions that produce a signature with an account, session or recovery key.
- Each function encodes the object with NCE and signs those bytes with the ctx of its row. An object that does not encode gives `CryptoError::Nce`.
- ML-DSA and SLH-DSA signing use the randomized entry points with 32 fresh bytes from `rng`. If `rng` fails, the function returns `CryptoError::Entropy`.
- Each function verifies the signature it produced before it returns it. A signature that does not verify is discarded and the result is `CryptoError::SelfCheckFailed`.
- Verification follows PROTOCOL 3.3, with strict Ed25519, and PROTOCOL 4. A `verify_*` function returns `false` for an object that does not encode.

Public API: derivation and keystore

```rust
pub mod derive {
    pub const LABEL_MLDSA87: &str = "mldsa87/xi";
    pub const LABEL_ED25519: &str = "ed25519/seed";
    pub const LABEL_SLHDSA: &str = "slhdsa-sha2-256s/seed";
    pub fn info(account_index: u32, generation: u32, label: &str) -> Vec<u8>;                          // PROTOCOL 6.1
    pub fn account_secret(seed: &[u8; 64], account_index: u32, account_generation: u32) -> AccountSecret;
    pub fn recovery_secret(seed: &[u8; 64], account_index: u32, recovery_generation: u32) -> RecoverySecret;
}

pub mod keystore {
    pub const FILE_LEN: usize = 121;
    pub struct KeystorePayload { pub version: u8, pub entropy: zeroize::Zeroizing<[u8; 32]>, pub account_index: u32 }   // PROTOCOL 6.4
    pub struct Argon2Params { pub m_kib: u32, pub t: u32, pub p: u32 }
    impl Argon2Params {
        pub const NATIVE: Self = Self { m_kib: 262_144, t: 3, p: 1 };
        pub const BROWSER: Self = Self { m_kib: 65_536, t: 3, p: 1 };
    }
    pub enum ReaderLimits { Native, Browser }       // Browser also rejects m_kib above 262 144
    pub fn seal(payload: &KeystorePayload, password: &str, params: Argon2Params, rng: &mut dyn Entropy) -> Result<[u8; FILE_LEN], KeystoreError>;
    pub fn open(file: &[u8], password: &str, limits: ReaderLimits) -> Result<KeystorePayload, KeystoreError>;
    pub enum KeystoreError { EmptyPassword, NotAKeystore, Unsupported, ParamsOutOfRange, BadLength, OutOfMemory, WrongPasswordOrDamaged, Entropy }
}
```

Behaviour

- `seed` in `derive` is the 64-byte BIP-39 seed. Turning a phrase into a seed is the job of `niscoa-wallet`.
- `keystore::seal` and `keystore::open` apply every writer and reader rule of PROTOCOL 6.4. The password is normalised to NFKC inside these functions with the `unicode-normalization` crate (`UnicodeNormalization::nfkc`). The normalisation of `bip39` is NFKD and is not used for the password. `niscoa-crypto` MUST declare `unicode-normalization` as a direct dependency.
- `keystore::open` allocates the Argon2 memory fallibly and returns `OutOfMemory` when it cannot. It MUST NOT abort.
- Secret types (`AccountSecret`, `SessionSecret`, `RecoverySecret`, `KeystorePayload`, every intermediate seed) are zeroized on drop. Their `Debug` output is the type name only. They do not implement `Clone`, `Serialize` or `Display`.
- Comparisons in which one side is secret, or is derived from a secret, use `ct_eq`.
- Parameter-set generics stay inside this crate. Every public function is non-generic, so the hot loops are compiled here at this crate's optimisation level.

Required tests

| Kind | Content |
|---|---|
| Vectors owned | `composite/rfc10073-mldsa65-ed25519`, `composite/rfc10073-mldsa44-ed25519`, `composite/account-kat`, `composite/session-kat`, `composite/reject`, `ed25519/strict`, `ed25519/edge-cases` (through `ed25519_verify_strict`), `key/well-formed`, `recovery/kat`, `recovery/reject`, `derive/info`, `address/zero-payload`, `address/reject`, `keystore/decrypt`, `keystore/reject`, `keystore/password-nfkc`, `nce/primitives`, `nce/reject`, `nce/genesis-config`, `chain-id/fixed-genesis`, `nce/tx-body`, `nce/signed-tx`, `state/account-leaf`, `state/link-leaf`, `nce/block-header`, `nce/session-grant`, `nce/session-open`, `nce/grant-revoke`, `nce/order-intent`, `nce/cancel-intent` |
| Differential | Against the dev-dependencies `fips204` and `fips205`: key generation from the same seed gives the same public key; a signature made by one implementation verifies in the other, in both directions; a set of malformed keys and signatures is rejected by both. Covers ML-DSA-87, ML-DSA-65 and SLH-DSA-SHA2-256s. |
| Property | NCE: decode of encode is the identity for every `proto` type; encode of decode returns the input for every accepted input; random bytes never panic the decoder. Addresses: text round trip; one changed character is rejected. |
| Unit | `sign_tx` refuses a `RecoveryRotate` payload and `sign_tx_recovery` refuses every other payload. A failing `Entropy` makes every signing function, `SessionSecret::generate` and `keystore::seal` return an error. A signature for one ctx fails under every other ctx. Secret types have no secret in `Debug` output. |

Features and targets

- Native and wasm32.
- Feature `wasm-js` (not default) turns on `getrandom/wasm_js`. On `wasm32-unknown-unknown`, `getrandom` 0.4 does not compile without it. Only two builds enable it: `niscoa-wasm`, through its own target-gated `getrandom` dependency, and a standalone wasm32 check or test of this crate or of a crate that depends on it (`--features wasm-js` for this crate, `--features niscoa-crypto/wasm-js` for `niscoa-wallet` and `niscoa-ledger`). No library crate enables it by default.
- `OsEntropy` is the only place in the cores that reaches the operating-system generator. Tests use a deterministic `Entropy`.
- In the `dev` profile this crate is built at `opt-level = 1`. An SLH-DSA signature is too slow to test at level 0.

### 3.3 niscoa-wallet

Purpose: everything a client does with keys. The phrase, the account keys at their generations, building and signing every transaction, session grants and intents, local order preview, and wallet links.

MUST NOT

- define an encoding or a signing function of its own; it calls `niscoa_crypto::proto`;
- accept a phrase that is not 24 words, or a BIP-39 passphrase;
- derive a Niscoa key from a legacy signature;
- compile legacy key derivation into a wasm32 build;
- perform I/O or read a clock.

Public API: phrase and keys

```rust
pub struct Phrase(/* 32 bytes of entropy */);
impl Phrase {
    pub fn generate(rng: &mut dyn Entropy) -> Result<Self, WalletError>;   // 32 fresh bytes
    pub fn from_entropy(entropy: &[u8; 32]) -> Self;
    pub fn parse(text: &str) -> Result<Self, WalletError>;                 // exactly 24 English words and a valid checksum
    pub fn words(&self) -> Zeroizing<String>;                              // lower case, single spaces
    pub fn entropy(&self) -> Zeroizing<[u8; 32]>;
    pub fn seed(&self) -> Zeroizing<[u8; 64]>;                             // BIP-39 with the empty passphrase
}

pub struct AccountKeys { /* generation-0 public keys; secrets at the current generations */ }
impl AccountKeys {
    pub fn derive(seed: &[u8; 64], account_index: u32, account_generation: u32, recovery_generation: u32) -> Self;
    pub fn address(&self) -> Address;                      // always from generation 0 of both keys
    pub fn account_index(&self) -> u32;
    pub fn account_generation(&self) -> u32;
    pub fn recovery_generation(&self) -> u32;
    pub fn account_public(&self) -> AccountPublicKey;      // at account_generation
    pub fn recovery_commit(&self) -> Hash32;               // at recovery_generation
    pub fn register_payload(&self) -> Payload;             // Register with the generation-0 key and commitment
    pub fn matches(&self, record: Option<&KeyState>) -> bool;   // PROTOCOL 6.2, steps 4 and 5
    pub fn account_secret(&self) -> &AccountSecret;
    pub fn recovery_secret(&self) -> &RecoverySecret;
}

pub enum WalletError { InvalidPhrase, KeyMismatch, NotAllowed, InvalidRequest(&'static str), Refused(Reason),
                       Link(link::LinkError), Crypto(CryptoError) }
```

- `Phrase::parse` accepts any run of ASCII white space between words and any letter case, and normalises both. It rejects 12, 15, 18 and 21 words.
- `AccountKeys::matches(None)` is true only when both generations are 0: an unregistered account uses generation 0.
- `AccountKeys::derive` computes four key pairs when a generation is not 0: generation 0 for the address and the current generation for signing.

Public API: transactions

```rust
pub struct TxTiming { pub now_ms: u64, pub ttl_ms: u64 }    // valid_until_ms = now_ms + ttl_ms; ttl_ms is 1 to 600 000

// Composite auth. Accepts Register, Transfer, Link, Unlink, TradingDeposit and TradingWithdraw.
pub fn sign_payload(chain: &Chain, keys: &AccountKeys, nonce: u64, timing: TxTiming, payload: Payload,
                    rng: &mut dyn Entropy) -> Result<SignedTx, WalletError>;

// Recovery auth. Derives the next generation of both keys, builds RecoveryRotate with a new commitment,
// signs with the recovery key of the current generation. Returns the transaction and the keys that
// are in force once it is included.
pub fn sign_recovery_rotate(chain: &Chain, seed: &[u8; 64], current: &AccountKeys, recovery_nonce: u64, timing: TxTiming,
                            rng: &mut dyn Entropy) -> Result<(SignedTx, AccountKeys), WalletError>;

// For the node. Accepts Faucet and Settle only. valid_until_ms is 0.
pub fn sign_sequencer_payload(chain: &Chain, sequencer: &AccountSecret, nonce: u64, payload: Payload,
                              rng: &mut dyn Entropy) -> Result<SignedTx, WalletError>;
```

- `sign_payload` returns `NotAllowed` for `RecoveryRotate`, `Faucet` and `Settle`. For a `Link` payload it first runs `link::verify_legacy_signature` and returns `Refused` with that reason when it fails (PROTOCOL 9.6).
- The caller is responsible for PROTOCOL 6.2: it reads the account record from a node and calls `AccountKeys::matches` before it signs. `niscoa-wasm` and `niscoa-cli` enforce this (sections 3.9 and 3.10).
- `sign_recovery_rotate` always supplies `new_recovery_commit`.

Public API: sessions and orders

```rust
pub struct GrantRequest { pub markets: Vec<MarketId>, pub budgets: Vec<Budget>, pub ttl_ms: u64 }
pub struct OrderRequest { pub market: MarketId, pub side: Side, pub price: Price, pub qty: Qty, pub tif: Tif, pub post_only: bool, pub ttl_ms: u64 }

pub struct Session { /* one fresh SessionSecret, its SignedGrant and grant_id */ }
impl Session {
    // New session key, new salt, not_before_ms = now_ms, expires_at_ms = now_ms + ttl_ms. Sorts markets and budgets.
    pub fn create(chain: &Chain, keys: &AccountKeys, request: &GrantRequest, now_ms: u64, rng: &mut dyn Entropy) -> Result<Self, WalletError>;
    pub fn grant(&self) -> &SignedGrant;
    pub fn grant_id(&self) -> GrantId;
    pub fn open(&self, now_ms: u64, rng: &mut dyn Entropy) -> Result<(SessionOpen, SessionSignature), WalletError>;
    // Draws client_id from rng. expires_at_ms = min(now_ms + ttl_ms, grant expiry).
    pub fn sign_order(&self, order: &OrderRequest, now_ms: u64, rng: &mut dyn Entropy) -> Result<SignedOrder, WalletError>;
    pub fn sign_cancel(&self, order_id: OrderId, now_ms: u64, rng: &mut dyn Entropy) -> Result<(CancelIntent, SessionSignature), WalletError>;
}
#[cfg(not(target_arch = "wasm32"))]
impl Session {                                              // for the CLI session file only
    pub fn to_parts(&self) -> (Zeroizing<[u8; 64]>, SignedGrant);
    pub fn from_parts(chain: &Chain, seed: &[u8; 64], grant: SignedGrant) -> Result<Self, WalletError>;
}

pub fn sign_grant_revoke(chain: &Chain, keys: &AccountKeys, grant_id: Option<GrantId>, now_ms: u64,
                         rng: &mut dyn Entropy) -> Result<(GrantRevoke, AccountSignature), WalletError>;

// PROTOCOL 10.6 and 10.8. The node uses the same functions.
pub fn spend_asset(market: &MarketId, side: Side) -> AssetId;
pub fn spend(side: Side, price: Price, qty: Qty) -> Result<Amount, Reason>;          // Overflow when it does not fit u128
pub fn check_order_shape(intent: &OrderIntent, spec: &MarketSpec) -> Result<(), Reason>;   // steps 12, 13 and 14

pub struct BudgetUsage { pub asset: AssetId, pub charged: Amount, pub open: Amount }
pub enum Decision { Allow { spend_asset: AssetId, spend: Amount }, Refuse { reason: Reason } }
// Steps 2, 5, 7, 8, 9 and 11 to 17 of PROTOCOL 10.6, in that order. A wallet runs it before it signs.
pub fn preview_order(chain: &Chain, grant: &SessionGrant, intent: &OrderIntent, usage: &[BudgetUsage], now_ms: u64) -> Decision;
```

Public API: client wire types

`niscoa-node`, `niscoa-wasm` and `niscoa-cli` exchange these types, so they live here, the lowest crate all three depend on. They have a JSON form only. The JSON is that of `docs/API.md` (sections 2.4, 2.6, 2.8, 2.9 and 5.2) under the rules of section 3: camelCase keys, amounts as decimal strings, nonces and times as JSON numbers through `niscoa_types::wire::u64_number`, keys and signatures as lower-case hex.

```rust
pub struct NetworkInfo { pub genesis: GenesisConfig, pub chain_id: ChainId, pub server_time_ms: u64, pub bot_accounts: Vec<Address> }
pub struct Balance { pub asset: AssetId, pub main: Amount, pub trading: Amount, pub reserved: Amount }
pub struct AccountRecord { pub address: Address, pub keys: Option<KeyState>, pub nonce: u64, pub recovery_nonce: u64,
                           pub balances: Vec<Balance>, pub links: Vec<LinkRecord> }
pub struct SessionInfo { pub grant_id: GrantId, pub account: Address, pub markets: Vec<MarketId>, pub budgets: Vec<Budget>,
                         pub not_before_ms: u64, pub expires_at_ms: u64 }
pub struct SessionOpenRequest { pub grant: SignedGrant, pub open: SessionOpen, pub open_sig: SessionSignature }
pub struct SignedGrantRevoke { pub revoke: GrantRevoke, pub sig: AccountSignature }
pub struct SignedCancel { pub cancel: CancelIntent, pub sig: SessionSignature }
// v is 1 and a reader rejects any other value. keystore_hex is the file of PROTOCOL 6.4 as 242 hex digits.
pub struct KeystoreFile { pub v: u8, pub address: Address, pub created_at_ms: u64, pub keystore_hex: [u8; 121] }   // 121 = niscoa_crypto::keystore::FILE_LEN
```

- `GenesisConfig`, `KeyState`, `LinkRecord`, `Budget`, `SignedGrant`, `SessionOpen`, `GrantRevoke` and `CancelIntent` are the `niscoa_crypto::proto` types. `ChainId` and `GrantId` are `Hash32`.
- A reader rejects a key or a signature of the wrong length.

Public API: wallet links

```rust
pub mod link {
    pub const DEMO_LABEL: &str = "demo wallet: generated here, holds nothing";

    pub fn legacy_id_from_text(text: &str) -> Result<LegacyId, LinkError>;   // the user text of PROTOCOL 9.2 and nothing else
    pub fn legacy_id_text(id: &LegacyId) -> String;                          // the normalised text
    pub fn legacy_id_statement_text(id: &LegacyId) -> String;                // EIP-55 form for Evm

    // The fields of Link without the signature.
    pub struct LinkDraft { pub scheme: LegacyScheme, pub legacy_id: LegacyId, pub origin: String, pub nonce: [u8; 16],
                           pub issued_at_ms: u64, pub expires_at_ms: u64 }
    // issued_at_ms = now_ms rounded down to a whole second; nonce from rng; validity_ms at most MAX_LINK_VALIDITY_MS.
    pub fn new_draft(scheme: LegacyScheme, legacy_id: LegacyId, origin: &str, now_ms: u64, validity_ms: u64,
                     rng: &mut dyn Entropy) -> Result<LinkDraft, LinkError>;
    pub fn render_statement(draft: &LinkDraft, account: &Address, chain: &Chain) -> Result<String, LinkError>;   // PROTOCOL 9.3

    // Turns what a legacy wallet returns into raw legacy_sig bytes (PROTOCOL 9.4).
    pub fn normalise_eip191(sig: &[u8]) -> Result<Vec<u8>, LinkError>;       // v 0 or 1 becomes 27 or 28; high s becomes low s
    pub fn parse_bip322_text(text: &str) -> Result<Vec<u8>, LinkError>;      // base64, with or without the smp prefix
    pub fn parse_signature_text(scheme: LegacyScheme, text: &str) -> Result<Vec<u8>, LinkError>;   // the text forms of API 5.3, "Text form of a legacy signature"

    // Rules L1 and L9 of PROTOCOL 9.5: scheme and identity pair, signature length, acceptance under PROTOCOL 9.4.
    pub fn verify_legacy_signature(link: &Link, account: &Address, chain: &Chain) -> Result<(), Reason>;

    // A throwaway legacy key in memory, for trying the flow. It is dropped after one signature.
    pub struct DemoWallet { /* one random secp256k1 or Ed25519 key */ }
    impl DemoWallet {
        pub fn generate(scheme: LegacyScheme, rng: &mut dyn Entropy) -> Result<Self, LinkError>;
        pub fn legacy_id(&self) -> LegacyId;
        pub fn sign(self, statement: &str) -> Result<Vec<u8>, LinkError>;    // raw legacy_sig bytes; consumes the key
    }

    pub enum LinkError { UnsupportedAddress, InvalidIdentity, InvalidOrigin, InvalidTime, InvalidSignatureText, Crypto(CryptoError) }
}

#[cfg(feature = "legacy-derive")]
pub mod legacy {
    // Derives a legacy key from a BIP-39 phrase of another wallet. Native only.
    pub struct LegacyKey { /* one secp256k1 or Ed25519 key */ }
    pub fn derive(phrase: &str, passphrase: &str, scheme: LegacyScheme, index: u32) -> Result<LegacyKey, LinkError>;
    impl LegacyKey {
        pub fn legacy_id(&self) -> LegacyId;
        pub fn sign(&self, statement: &str) -> Result<Vec<u8>, LinkError>;
    }
}
```

Behaviour of links

- `legacy_id_from_text` returns `UnsupportedAddress` for a Taproot, P2PKH or P2SH address and for a Bitcoin address of another network, so that an interface can say that the address cannot be linked.
- `verify_legacy_signature` is the single implementation of PROTOCOL 9.4. The ledger calls it for rule L9 and the wallet calls it before it signs. ECDSA verification enforces low s explicitly. `SolanaRaw` acceptance calls `niscoa_crypto::ed25519_verify_strict`. `Bip322Simple` verifies with `e = H(preimage)` and no further hashing (`k256` `PrehashVerifier::verify_prehash`).
- `render_statement` produces the exact bytes of PROTOCOL 9.3. Nothing in the workspace parses a statement.
- Derivation paths of `legacy::derive`: `m/44'/60'/0'/0/<index>` for `Eip191`, `m/84'/0'/0'/0/<index>` for `Bip322Simple` (BIP-32 over secp256k1), and `m/44'/501'/<index>'/0'` for `SolanaRaw` (SLIP-0010 over Ed25519).

Required tests

| Kind | Content |
|---|---|
| Vectors owned | `derive/phrase-to-seed`, `derive/keys-g0`, `derive/keys-g1`, `address/from-entropy`, `order/spend`, and every `link/*` vector |
| Unit | `sign_payload` refuses the three payloads it must refuse. `sign_recovery_rotate` increments both generations and keeps the address. `Session::create` sorts its lists and never reuses a key or a salt. `preview_order` returns each reason of its steps in order. `matches` fails for a key of the wrong generation. |
| Property | Statement rendering is injective in each field. `legacy_id_from_text` then `legacy_id_text` is idempotent. `spend` equals a reference computed in wide integers. |
| Feature | With `legacy-derive`: derived Bitcoin addresses equal the test vectors published in BIP-84; derived Ethereum and Solana addresses equal those a second implementation gives for the same phrase; a derived key's signature passes `verify_legacy_signature`. |

Features and targets

- Native and wasm32.
- Feature `legacy-derive` (not default) compiles module `legacy`. Only `niscoa-cli` enables it. `niscoa-wasm` MUST NOT enable it, and the module carries a compile error for `target_arch = "wasm32"`.

### 3.4 niscoa-ledger

Purpose: the ledger as a pure state machine. Genesis, transaction validation and effects, pending-block admission, block production and validation, the state root, the link registry, and the byte framing of the block log.

MUST NOT

- change state by any path other than applying a `SignedTx`; there are no helper functions that move a balance;
- hold order reservations, open orders, sessions or budgets; those live in the node;
- read a clock: every time comparison reads the block time it is given;
- open a file or a socket.

Public API

```rust
pub fn merkle_root(items: &[&[u8]]) -> Hash32;                 // PROTOCOL 8.7
pub fn tx_root(txs: &[SignedTx]) -> Result<Hash32, NceError>;

pub struct State { /* accounts by address, live links by NCE(legacy_id), used link nonces; ordered maps */ }
impl State {
    pub fn genesis(chain: &Chain) -> Self;                                         // PROTOCOL 8.1
    pub fn account(&self, address: &Address) -> Option<&AccountState>;
    pub fn balance(&self, address: &Address, asset: &AssetId) -> BalanceEntry;     // zeros when there is no entry
    pub fn link(&self, legacy_id: &LegacyId) -> Option<&LinkRecord>;
    pub fn links_of(&self, account: &Address) -> Vec<&LinkRecord>;                 // in NCE(legacy_id) order
    pub fn accounts(&self) -> impl Iterator<Item = &AccountState> + '_;            // in address order
    pub fn root(&self) -> Hash32;                                                  // state_root
}

pub enum Effect {
    Registered { account: Address },
    BalanceChanged { account: Address, asset: AssetId },
    KeysRotated { account: Address },
    LinkAdded { legacy_id: LegacyId, account: Address },
    LinkRemoved { legacy_id: LegacyId, account: Address },
}

// PROTOCOL 8.5 and 9.5: every check in order, then the effects. On Err the state is unchanged.
pub fn apply_tx(chain: &Chain, state: &mut State, tx: &SignedTx, block_time_ms: u64, block_height: u64) -> Result<Vec<Effect>, Reason>;

pub fn genesis_block(chain: &Chain, sequencer: &AccountSecret, rng: &mut dyn Entropy) -> Result<SignedBlock, LedgerError>;
// PROTOCOL 8.8: every rule. Returns the state after the block. The parent state is not modified.
pub fn apply_block(chain: &Chain, parent: &BlockHeader, parent_state: &State, block: &SignedBlock) -> Result<(State, Vec<Effect>), BlockError>;

pub struct Ledger { /* chain, head header, head state, pending block */ }
impl Ledger {
    // blocks starts with the genesis block. Every block is validated with apply_block.
    pub fn open(chain: Chain, blocks: impl IntoIterator<Item = SignedBlock>) -> Result<Self, LedgerError>;
    pub fn chain(&self) -> &Chain;
    pub fn head(&self) -> &BlockHeader;
    pub fn head_hash(&self) -> BlockHash;
    pub fn head_state(&self) -> &State;
    pub fn pending_state(&self) -> &State;
    pub fn pending_txs(&self) -> &[SignedTx];
    pub fn pending_time_ms(&self) -> Option<u64>;          // None while the pending list is empty
    // PROTOCOL 8.9, steps 2 to 6 and 8. node_rule runs after the ledger rules pass and before the effects are applied.
    pub fn admit(&mut self, tx: SignedTx, now_ms: u64,
                 node_rule: &mut dyn FnMut(&State, &SignedTx) -> Result<(), Reason>) -> Result<Admitted, AdmitError>;
    // Builds and signs the block of the pending list. None when the list is empty. The head does not move.
    pub fn seal(&mut self, sequencer: &AccountSecret, rng: &mut dyn Entropy) -> Result<Option<SignedBlock>, LedgerError>;
    // Makes the sealed block the head and clears the pending block. Called after the block is durable.
    pub fn commit(&mut self, block: &SignedBlock) -> Result<(), LedgerError>;
}
pub struct Admitted { pub txid: TxId, pub index: u32, pub effects: Vec<Effect> }
pub enum AdmitError { Refused(Reason), BlockFull, Sealed }
pub enum BlockError { Malformed, UnsupportedVersion, WrongChain, WrongHeight, WrongParent, TimeNotIncreasing, WrongTxCount,
                      InvalidSignature, WrongTxRoot, InvalidTx { index: u32, reason: Reason }, WrongStateRoot }
pub enum LedgerError { Block { height: u64, error: BlockError }, NotGenesis, NothingSealed, Crypto(CryptoError), Nce(NceError) }

pub mod log {
    pub const RECORD_TAG: &[u8] = b"NISCOA-LOG-V1";
    pub fn encode_record(block: &SignedBlock) -> Result<Vec<u8>, NceError>;
    pub enum LogTail { Clean, Torn, Corrupt }
    pub struct DecodedLog { pub blocks: Vec<SignedBlock>, pub valid_len: usize, pub tail: LogTail }
    pub fn decode_log(bytes: &[u8]) -> DecodedLog;
}

pub trait BlockStore {
    fn load(&mut self) -> Result<Vec<SignedBlock>, StoreError>;
    fn append(&mut self, block: &SignedBlock) -> Result<(), StoreError>;   // durable when it returns Ok
}
pub struct MemoryBlockStore { /* a Vec<SignedBlock> */ }                   // for tests and for wasm32
pub enum StoreError { Io(String), Corrupt(String) }
```

Behaviour

- `apply_tx` reports the reason of the first failing check of PROTOCOL 8.5, then of the payload rules, in the order PROTOCOL gives. It validates fully before it changes anything.
- `admit` fixes the pending `time_ms` as PROTOCOL 8.9 step 2 says, rejects a user transaction that is already expired by `now_ms` (step 6), applies the transaction to the pending state, and returns `BlockFull` when the block limits would be exceeded. On `BlockFull` the caller seals and commits, then calls `admit` again.
- `admit` returns `Sealed` between `seal` and `commit`.
- A block with an empty transaction list is never produced. Only the genesis block is empty.
- `State::root` recomputes the Merkle tree over every leaf. The cost grows with the number of accounts. That is accepted for a devnet.
- The file-backed block store and every other durable store live in `niscoa-node` (section 3.8). This crate defines the record bytes only.

Block log record. The log is a sequence of records. The first record holds the genesis block.

| Offset | Length | Content |
|---|---|---|
| 0 | 4 | `len`: `u32`, big-endian, the length of the block bytes; at most `MAX_BLOCK_BYTES` |
| 4 | `len` | `NCE(SignedBlock)` |
| 4 + `len` | 32 | checksum: SHA3-256 of the 13 ASCII bytes `NISCOA-LOG-V1` followed by the block bytes |

- The checksum guards storage. It is not a protocol hash and nothing signs it.
- `decode_log` reads records in order and stops at the first record that is incomplete, has a `len` above the maximum, fails its checksum or does not decode. `valid_len` is the offset where it stopped. Bytes from there on are not part of the log.
- `tail` says what lies beyond `valid_len`. `Clean`: nothing. `Torn`: at most one record that was not written completely, that is, fewer than 4 bytes, or a `len` within the maximum whose record would end at or beyond the end of the input. `Corrupt`: anything else, namely a `len` above the maximum, or a failed record that is followed by more bytes.
- A damaged `len` field can make a record in the middle of the log look like a torn tail. The framing cannot tell the two apart. The node guards against it with the head height it stores (section 3.8).

Required tests

| Kind | Content |
|---|---|
| Vectors owned | `merkle/shapes`, `state/root`, `block/genesis`, `ledger/validation`, `ledger/replay` |
| Unit | One test per rule of PROTOCOL 8.5, 8.8 and 9.5, each with the exact reason. Several transactions of one account in one block, in nonce order. Register and a first transfer in one block. A rejected transaction leaves the state root unchanged. A `RecoveryRotate` takes effect for the next transaction in the same block. `Settle` is all or nothing. Zero balances leave the account leaf. |
| Property | A random sequence of valid and invalid transactions: the pending state after `admit` equals the state after `apply_block` of the sealed block. The sum of every asset over all balances changes only by `Faucet`. `decode_log` of concatenated `encode_record` output returns the blocks with tail `Clean`; any truncation returns a prefix with tail `Torn` or `Clean`; a changed byte in the block bytes or the checksum of a record that is not the last gives `Corrupt`. |
| Replay | A log replayed twice gives the same state root at every height (`ledger/replay`). |

Features and targets: native and wasm32. No features.

### 3.5 niscoa-book

Purpose: one L3 (order by order) book used in two places. In the browser it mirrors a Bitfinex raw book. In the node it is the matching book of a devnet market.

MUST NOT: know accounts, addresses, signatures or venues; do I/O; read a clock; use a float.

Public API: the book

```rust
pub struct Book { /* order slab, price levels per side, id index */ }

pub enum BookChange {
    Added(L3Order),
    Reduced { order: L3Order, by: Qty },         // order is the state after the change
    Increased { order: L3Order, by: Qty },
    Moved { from: L3Order, to: L3Order },        // price or side changed
    Removed(L3Order),                            // the order as it was
}
pub struct LevelView { pub price: Price, pub qty: Amount, pub orders: u32 }
pub struct DepthLevel { pub price: Price, pub qty: Amount, pub cumulative: Amount, pub orders: u32 }
pub struct QueuePosition { pub orders_ahead: u32, pub qty_ahead: Amount }
pub enum BookError { ZeroQty, InvalidPrice }

impl Book {
    pub fn new() -> Self;
    pub fn clear(&mut self);
    pub fn apply_snapshot(&mut self, orders: &[L3Order]) -> Result<(), BookError>;     // replaces the whole book
    pub fn apply_delta(&mut self, delta: &L3Delta, out: &mut Vec<BookChange>) -> Result<(), BookError>;
    pub fn apply_batch(&mut self, deltas: &[L3Delta], out: &mut Vec<BookChange>) -> Result<(), BookError>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn order_count(&self, side: Side) -> usize;
    pub fn order(&self, id: OrderId) -> Option<L3Order>;
    pub fn best(&self, side: Side) -> Option<LevelView>;
    pub fn worst(&self, side: Side) -> Option<LevelView>;
    pub fn level(&self, side: Side, price: Price) -> Option<LevelView>;
    pub fn levels(&self, side: Side) -> impl Iterator<Item = LevelView> + '_;                  // best price first
    pub fn orders_at(&self, side: Side, price: Price) -> impl Iterator<Item = L3Order> + '_;   // queue order
    pub fn queue_position(&self, id: OrderId) -> Option<QueuePosition>;
    pub fn depth(&self, side: Side, max_levels: usize, group: Option<Price>) -> Vec<DepthLevel>;
    pub fn top_by_price_then_id(&self, side: Side, n: usize) -> Vec<L3Order>;                  // for the Bitfinex checksum
    pub fn state_hash(&self) -> u64;
}
```

Behaviour of the book

- Layout. Orders sit in a slab. Each price level is a first-in, first-out list threaded through the slab and keeps its total quantity and its order count. Levels of one side are in an ordered map keyed by price. An id index maps `OrderId` to a slab slot. Add, reduce, move and remove cost O(log L) in the number of levels and do not depend on the size of a level. The id index is never iterated.
- `L3Delta::Set` of an unknown id is `Added`: the order joins the tail of its level.
- `L3Delta::Set` of a known id at the same side and price: a smaller quantity is `Reduced` and keeps its place; a larger quantity is `Increased` and keeps its place; an equal quantity changes nothing and emits nothing.
- `L3Delta::Set` of a known id at another price or side is `Moved`: the order leaves its level and joins the tail of the new one.
- `L3Delta::Remove` of a known id is `Removed`. For an unknown id it changes nothing and emits nothing.
- A `Set` with quantity 0 is `ZeroQty`. A `Set` whose price is not positive is `InvalidPrice`.
- `apply_batch` is atomic. It validates every delta first. On an error nothing is applied.
- `apply_snapshot` empties the book and adds the orders in the order given. Orders of one price therefore queue in snapshot order.
- `queue_position` counts the orders ahead of `id` in its level and their total quantity.
- `depth` aggregates levels from the best price. With `group = Some(step)` a bid price is rounded down and an ask price up to a multiple of `step`. An ask whose rounded-up bucket would pass `i64::MAX` goes to the bucket below. Grouping conserves total quantity. `cumulative` runs from the best level outward.
- `top_by_price_then_id` returns the best `n` orders of a side ordered by price (best first) and, at one price, by ascending order id. That is the order of the Bitfinex checksum, which differs from queue order.
- `state_hash` covers every resting order in price and queue order. Equal books give equal hashes. It is a test aid and never leaves the process.

Public API: matching

```rust
pub struct NewOrder { pub id: OrderId, pub owner: u64, pub side: Side, pub price: Price, pub qty: Qty, pub tif: Tif, pub post_only: bool }

pub struct MatchFill { pub maker_order: OrderId, pub taker_order: OrderId, pub maker_owner: u64, pub taker_owner: u64,
                       pub taker_side: Side, pub price: Price, pub qty: Qty, pub maker_remaining: Qty, pub taker_remaining: Qty }
pub enum CancelReason { Requested, IocRemainder, SelfTrade, OrderExpired, GrantExpired, GrantRevoked }
pub enum RejectReason { ZeroQty, InvalidPrice, UnsupportedTif, PostOnlyNeedsGtc, PostOnlyWouldCross, DuplicateId }
pub enum CancelError { NotFound, ReasonNotAllowed }
pub enum MatchEvent {
    Rejected { id: OrderId, reason: RejectReason },
    Fill(MatchFill),
    Rested { id: OrderId, remaining: Qty },
    Cancelled { id: OrderId, remaining: Qty, reason: CancelReason },
}

pub struct MatchingBook { /* a Book and the owner of each resting order */ }
impl MatchingBook {
    pub fn new() -> Self;
    pub fn book(&self) -> &Book;
    pub fn owner(&self, id: OrderId) -> Option<u64>;
    pub fn remaining(&self, id: OrderId) -> Option<Qty>;
    pub fn orders_of(&self, owner: u64) -> Vec<OrderId>;                    // ascending order id
    pub fn would_cross(&self, side: Side, price: Price) -> bool;            // step 19 of PROTOCOL 10.6
    pub fn submit(&mut self, order: NewOrder, events: &mut Vec<MatchEvent>, changes: &mut Vec<BookChange>);
    pub fn cancel_owned(&mut self, id: OrderId, owner: u64, reason: CancelReason, events: &mut Vec<MatchEvent>,
                        changes: &mut Vec<BookChange>) -> Result<(), CancelError>;
    pub fn state_hash(&self) -> u64;                                        // Book::state_hash continued with each resting order's owner
}
```

Behaviour of matching (PROTOCOL 10.7)

- Price-time priority. An incoming buy matches the lowest-priced resting sell whose price is at most its limit. An incoming sell matches the highest-priced resting buy whose price is at least its limit. At one price the oldest order matches first.
- A fill is at the resting order's price for the smaller of the two remaining quantities.
- Self-trade prevention is cancel-taker. If the resting order that would match next has the same `owner`, the incoming remainder is cancelled with `SelfTrade` and the resting order is untouched.
- `Tif::Gtc`: the remainder rests (`Rested`). `Tif::Ioc`: the remainder is cancelled with `IocRemainder`. `Tif::Fok` is rejected with `UnsupportedTif`.
- `post_only` with `Ioc` is rejected with `PostOnlyNeedsGtc`. A post-only order that would cross is rejected with `PostOnlyWouldCross` and nothing matches.
- `submit` checks in this order and reports the first failure: `ZeroQty`, `InvalidPrice`, `UnsupportedTif`, `PostOnlyNeedsGtc`, `DuplicateId`, `PostOnlyWouldCross`. A rejected order gives one `Rejected` event and changes nothing.
- The matching engine never refuses an order that passed PROTOCOL 10.6. If it does, the node has a fault and MUST stop (PROTOCOL 10.7).
- `owner` is an opaque number chosen by the caller. The node maps each account to one number.
- Events are appended in the order things happen: for each match one `Fill`, then exactly one final event for the incoming order (`Rested`, `Cancelled`, or nothing when it filled completely). `changes` receives the book changes in the same order. The same sequence of calls always gives the same events, changes and `MatchingBook::state_hash`.
- `cancel_owned` cancels a resting order of `owner` and passes `reason` through to the event. It takes `Requested` (PROTOCOL 10.9), `OrderExpired`, `GrantExpired` or `GrantRevoked` (PROTOCOL 10.10). A `RecoveryRotate` cancels every order of `orders_of(owner)` with `GrantRevoked`.
- `IocRemainder` and `SelfTrade` come only from `submit`. `cancel_owned` refuses them with `ReasonNotAllowed` in every build, before it looks at the id.
- `cancel_owned` returns `NotFound` when no order with `id` rests for `owner`: the id is unknown, another owner's, or an order of `owner` that already filled or was cancelled. Another owner's order gets the same answer as an unknown id. A refused cancel emits nothing and changes nothing.
- The book keeps resting orders only, so `NotFound` cannot tell PROTOCOL 10.9 step 8 (`order_not_found`) from step 9 (`order_not_open`). The node answers both steps from its own order record before it calls `cancel_owned` (section 3.8).
- `MatchingBook::state_hash` is the `Book` hash continued with the owner of each resting order, in the same price and queue order. Two books with equal orders but different owners can match differently, so the owners are part of the hash. It is a test aid like `Book::state_hash`.

Required tests

| Kind | Content |
|---|---|
| Property | Random sequences of deltas against a naive `Vec` model: same orders, same queue order, same level totals, same `depth`. `apply_batch` equals applying the deltas one by one. Add then remove restores `state_hash`. A snapshot of a book's orders loaded into a new book gives the same `state_hash`. |
| Property, matching | The book is never crossed after `submit`. Filled plus rested plus cancelled quantity equals submitted quantity. No fill is worse than the taker's limit. No fill has equal maker and taker owner. Fills respect price, then time. A post-only order never appears as taker. |
| Determinism | The same input sequence run twice gives identical events, changes, `Book::state_hash` and `MatchingBook::state_hash`. |
| Unit | Every row of the `Set` and `Remove` rules above. Grouped depth on both sides. `top_by_price_then_id` against a hand-built book in which queue order and id order differ. `cancel_owned` with each caller reason. `ReasonNotAllowed` for `IocRemainder` and `SelfTrade`, also for an unknown id. `NotFound` for an unknown id and for another owner's order. A refused cancel leaves the events, the changes and `state_hash` as they were. |

Benchmarks with `criterion` MAY be added under `benches/`. They are not required.

Features and targets: native and wasm32. No features.

### 3.6 niscoa-feed

Purpose: the Bitfinex WebSocket v2 protocol as a sans-IO state machine. The caller owns the socket. Text frames and the time go in. Text frames to send and `MarketEvent`s come out.

MUST NOT

- open a socket, spawn a task or read a clock in the default build;
- parse a price, an amount or a volume through `f64`;
- round a book or trade token that does not fit the scale;
- depend on `niscoa-book`.

Public API

```rust
pub const BITFINEX_WS_URL: &str = "wss://api-pub.bitfinex.com/ws/2";
pub const CONF_FLAGS: u32 = 537_100_288;         // TIMESTAMP 32768 + SEQ_ALL 65536 + OB_CHECKSUM 131072 + BULK_UPDATES 536870912
pub const MAX_SUBSCRIPTIONS: usize = 25;
pub const MAX_FRAME_BYTES: usize = 2 << 20;      // 2 MiB: on_text drops a longer frame unread (rule 5)

pub struct SessionConfig {
    pub book_len: u16,           // 1, 25, 100 or 250 orders per side; default 250
    pub ping_ms: u64,            // default 20 000
    pub stall_ms: u64,           // default 30 000
    pub backoff_min_ms: u64,     // default 1 000
    pub backoff_max_ms: u64,     // default 30 000
}
pub enum Channel { Book, Trades, Ticker, Candles(Timeframe) }
pub struct Subscription { pub market: MarketId, pub symbol: String, pub channel: Channel }   // symbol as Bitfinex writes it: tBTCUSD, tDOGE:USD
pub struct Output { pub send: Vec<String>, pub events: Vec<MarketEvent> }
pub enum FeedError { SubscriptionLimit, AlreadySubscribed, NotSubscribed, InvalidSymbol }

pub struct BitfinexSession { /* connection state, subscriptions, one raw-book mirror per book channel */ }
impl BitfinexSession {
    pub fn new(config: SessionConfig) -> Self;
    pub fn subscribe(&mut self, sub: Subscription, now_ms: u64, out: &mut Output) -> Result<(), FeedError>;
    pub fn unsubscribe(&mut self, market: &MarketId, channel: Channel, now_ms: u64, out: &mut Output) -> Result<(), FeedError>;
    pub fn subscription_count(&self) -> usize;
    pub fn on_open(&mut self, now_ms: u64, out: &mut Output);                  // the socket is open
    pub fn on_text(&mut self, frame: &str, now_ms: u64, out: &mut Output);     // one text frame from the socket
    pub fn on_close(&mut self, now_ms: u64, out: &mut Output);                 // the socket closed or failed
    pub fn on_tick(&mut self, now_ms: u64, out: &mut Output);                  // call at least once per second
    pub fn reconnect_delay_ms(&self) -> Option<u64>;                           // Some(d): close the socket and open a new one after d
    pub fn state(&self, market: &MarketId) -> Option<FeedState>;
}

// CRC-32 (IEEE) of the checksum string, as a signed 32-bit value. Tokens are the amounts exactly as the venue wrote them.
pub fn raw_book_checksum(bids: &[(OrderId, &str)], asks: &[(OrderId, &str)]) -> i32;

#[cfg(feature = "native")]
pub mod native {
    // Runs one connection with tokio-tungstenite and rustls until the sink closes. Reconnects as the session asks.
    pub async fn run(config: SessionConfig, subscriptions: Vec<Subscription>,
                     sink: tokio::sync::mpsc::Sender<MarketEvent>) -> Result<(), NativeError>;
    // The same against another URL, such as a local test server. Rules under "Features and targets".
    pub async fn run_with_url(url: &str, config: SessionConfig, subscriptions: Vec<Subscription>,
                              sink: tokio::sync::mpsc::Sender<MarketEvent>) -> Result<(), NativeError>;
    pub enum NativeError { Connect(String), Subscribe(FeedError) }
}
```

Time. Every call takes the caller's `now_ms`, which MUST NOT decrease from one call to the next. Use a monotonic clock anchored to the wall clock, as the native runner does, or `performance.timeOrigin + performance.now()` in a browser (section 5.6). If the time does step back, the ping and stall checks of rule 12 pause until it catches up, and a book resubscribe held by rule 10 waits at most `backoff_max_ms` from the current time.

Protocol rules

1. Handshake. After `on_open` the session waits for the `info` event with `version` 2 and `platform.status` 1. It then sends `{"event":"conf","flags":537100288}`, waits for the `conf` reply with status `OK`, and then sends the pending subscribe frames.
2. Subscribe frames. Book: `{"event":"subscribe","channel":"book","symbol":"<symbol>","prec":"R0","len":"<book_len>"}`. Trades and ticker: `{"event":"subscribe","channel":"trades" or "ticker","symbol":"<symbol>"}`. Candles: `{"event":"subscribe","channel":"candles","key":"trade:<tf>:<symbol>"}` with `<tf>` from `Timeframe::bitfinex_key`.
3. Limit. One session holds at most 25 subscriptions. `subscribe` beyond that returns `SubscriptionLimit` and sends nothing.
4. Routing. Frames are routed by the `chanId` of the `subscribed` reply. A frame for an unknown `chanId` is ignored. An `error` event is matched to its request by the echoed channel, symbol and key. A `subscribed` reply whose `chanId` is already in use on the connection, by a routed channel or by one being unsubscribed, is refused and `reconnect_delay_ms` returns `Some`. Such a reply would take over another stream's frames, so the connection can no longer be trusted to route.
5. Frame shape. `on_text` drops a frame longer than `MAX_FRAME_BYTES` unread, as it drops any frame it cannot parse. A dropped data frame leaves a hole in the sequence numbers, which the next frame shows (rule 11). A transport SHOULD refuse a longer message before it copies it. If element 1 of a data frame is a string it is `hb`, `cs`, `te` or `tu`. Otherwise it is data. The sequence number and the timestamp are read relative to that element. Array lengths are never assumed. Extra trailing fields are ignored.
6. Numbers. Frames are parsed with raw JSON tokens. Prices use `Price::parse`. Book and trade amounts use `Qty::parse_signed`. Volumes use `Amount::parse_rounded` with `Rounding::HalfEven`. Basis points come from the relative change token through `parse_fixed_rounded` at scale 4. A time token (the `MTS` of a trade or a candle, and the frame timestamp) is valid when it is written in digits only and its value is at most 2^53 - 1 (`niscoa_types::wire::MAX_SAFE_INTEGER`). A larger time has no JSON form (section 3.1). Any other time token is malformed: a trade or a candle that carries one is dropped, and a frame timestamp that is one becomes `None` in `BookMeta.venue_time_ms`. The rest of that frame is handled as usual.
7. Unrepresentable tokens. If a book or trade price or amount does not parse exactly, the market is unsupported: the session unsubscribes its channels and emits `Status` with state `Closed` and reason `unsupported_precision`. A book price or amount token longer than 64 bytes (`MAX_TOKEN_BYTES` inside the crate) is not read. It is malformed: the book goes to `Resyncing` with reason `malformed_frame` and is resubscribed (rule 10). The venue writes at most about 24 bytes, so the mirror keeps at most 64 bytes per token and the checksum string stays small.
8. Raw book. An entry is `[ORDER_ID, PRICE, AMOUNT]`. A positive amount is a bid and a negative amount an ask. Price 0 is a removal; the sign of the amount gives the side. The first array of entries after `subscribed` is the snapshot. Every later frame is a batch and becomes one `BookBatch`, even when it holds one entry. Snapshot orders keep the venue's order: bids by descending price, asks by ascending price, equal prices by ascending id.
9. Mirror. For each book channel the session keeps a mirror: order id to side, price and the amount token as received. The mirror exists for the checksum only.
10. Checksum. On every `cs` frame the session computes `raw_book_checksum` over the best 25 bids and best 25 asks of the mirror, in price priority and then by ascending id. The string interleaves bid id, bid amount, ask id, ask amount, joined by `:`, and skips a missing side. The next `BookBatch` carries `meta.verified = Some(true)` after a match. A `cs` value that is not a 32-bit integer cannot match, so it is a mismatch. On a mismatch the session emits `Status` `Resyncing` with reason `checksum_mismatch`, unsubscribes and resubscribes that book, and discards the mirror. The new snapshot is followed by `Status` `Live`. Resubscribe backoff: a book resubscribe counts toward the backoff when one of these caused it: a checksum mismatch, a malformed entry (rule 7), the venue ending the channel (an `unsubscribed` event, or an `error` event with its `chanId` and no channel), or info code 20061. The first resubscribe in a row goes out at once. Each later one waits `backoff_min_ms`, doubling up to `backoff_max_ms`, and `on_tick` sends it when the wait is over. A matching checksum ends the run. The count and a wait in progress last across a reconnect. The subscribe after a reconnect (rule 14) does not count, but a wait in progress still holds it. A wait never ends later than `backoff_max_ms` after the current time, even when the clock steps back. Trades, ticker and candle channels carry no checksum and are never held.
11. Sequence. With `SEQ_ALL` one counter runs across all channels of a connection, heartbeats and checksums included. After the handshake every data frame carries a number. A frame whose number is missing or unreadable could hide a lost frame, so it is a gap too. A gap makes the whole connection suspect: every book goes to `Resyncing` with reason `sequence_gap` and `reconnect_delay_ms` returns `Some`.
12. Liveness. When nothing was sent for `ping_ms` the session sends `{"event":"ping","cid":<n>}`. When no frame arrived for `stall_ms` every market goes to `Stale` and `reconnect_delay_ms` returns `Some`.
13. Info codes. They act only after the handshake is complete. Before that they are ignored. 20051: reconnect. 20060: every market goes to `Stale` and no data event is emitted until 20061. 20061: unsubscribe and resubscribe everything, books with the backoff of rule 10.
14. Reconnect. The delay starts at `backoff_min_ms`, doubles after each failed attempt and is capped at `backoff_max_ms`. It returns to the minimum after 60 000 ms in which every book was `Live`. The delay has no random part. The caller MAY add one, and the native runner does. After `on_open` the session subscribes everything again, and every stream starts again with its snapshot.
15. Trades. Only `te` frames produce `Trade`. `tu` frames are ignored. Trades are deduplicated by id against the snapshot and against each other. The venue's snapshot is newest first. `TradeSnapshot` is oldest first. A positive amount means the taker bought: `taker_side` is `Side::Bid`. A snapshot of more than 1024 entries is ignored: no event, no change of state, and the stream goes on waiting for its snapshot. An element of a snapshot that is not an array is skipped.
16. Ticker. The eleven fields are `[BID, BID_SIZE, ASK, ASK_SIZE, DAILY_CHANGE, DAILY_CHANGE_RELATIVE, LAST_PRICE, VOLUME, HIGH, LOW, FIRST_TRADE_MTS]`. They map to `Ticker`. A field that does not parse becomes `None`. A volume that does not parse becomes zero.
17. Candles. A candle is `[MTS, OPEN, CLOSE, HIGH, LOW, VOLUME]`. The snapshot holds about 240 candles, newest first. `CandleSnapshot` is oldest first. An update re-sends the current candle and sometimes the one before it. Each becomes a `Candle` event that replaces the candle with the same `open_time_ms`. A snapshot of more than 1024 candles, or an update of more than 16, is ignored: no event, no change of state, and a stream that waits for its snapshot goes on waiting. An element that is not an array is skipped.
18. Four-hour candles. `Timeframe::H4` has no Bitfinex key. The session subscribes `1h` and aggregates four candles into one whose `open_time_ms` is a multiple of 14 400 000. A leading bucket that is not complete in the snapshot is dropped. The session emits `H4` events only.
19. A market without a book channel is `Subscribing` until its first data arrives and `Live` after that. It is never `Resyncing`.
20. Status reasons. `Status.reason` is a short `snake_case` code for people: a log line or a tooltip. Programs act on the state, never on the reason. The session uses these codes and no others. Every other `Status` it emits has reason `None`.

| Reason | State | When |
|---|---|---|
| `disconnected` | `Connecting` | `on_close`: the socket closed or failed, or a connection attempt failed (rule 14) |
| `reconnecting` | `Connecting` | `on_open` without an `on_close` since the previous `on_open`: the streams of the old socket end (rule 14) |
| `unsupported_precision` | `Closed` | rule 7 |
| `checksum_mismatch` | `Resyncing` | rule 10 |
| `malformed_frame` | `Resyncing` | a book entry that does not parse, or a book token over 64 bytes (rule 7). The book is resubscribed (rule 10). |
| `sequence_gap` | `Resyncing` for a market with a book, `Stale` otherwise | rule 11 |
| `stalled` | `Stale` | rule 12 |
| `maintenance` | `Stale` | info code 20060 (rule 13) |
| `venue_unsubscribed` | `Resyncing` for a book, `Subscribing` for a market without one | the venue ended a channel. The session subscribes it again, a book with the backoff of rule 10. |
| `unsubscribed` | `Closed` | the caller removed the last subscription of the market |
| `subscribe_failed`, or `subscribe_failed` and the venue's error code after one space | `Closed` | the venue refused a subscription and the market has no other |

Required tests

| Kind | Content |
|---|---|
| Fixtures | Synthetic frames in the venue's wire format, written by hand or by a generator in the test code, with checksums computed by `raw_book_checksum`. They live in `crates/niscoa-feed/tests/fixtures/`. Recorded Bitfinex frames MUST NOT be committed. A developer MAY keep captures in a git-ignored folder and run an ignored test against them. |
| Unit | Handshake order. Each subscribe frame. The 25-subscription limit. Snapshot, batch, removal, price move. Exponent-form tokens such as `7e-8`. An unrepresentable token closes the market. A trade or a candle whose time is 2^53 is dropped and one at 2^53 - 1 is kept; a frame timestamp of 2^53 gives `venue_time_ms` `None`. `te` and `tu` handling and deduplication. Ticker and candle mapping. H4 aggregation and the dropped partial bucket. Each info code. |
| State machine | Checksum match and mismatch with resubscribe. Sequence gap. Stall. Backoff sequence and its reset. A heartbeat for a `chanId` that arrives before its `subscribed` reply. Extra trailing fields. |
| Property | Random text never panics `on_text`. For a generated order flow, applying the emitted events to a `niscoa_book::Book` (a dev-dependency of the test only) gives a `top_by_price_then_id` equal to the mirror's best 25 per side. |
| Hardening | In `crates/niscoa-feed/tests/hardening.rs`. A frame of `MAX_FRAME_BYTES` is read and one byte more is dropped, and the widest snapshot the session accepts fits under the cap. A book token of 64 bytes is kept as written and one of 65 is `malformed_frame`. A missing or unreadable sequence number is a gap. An unreadable `cs` is a mismatch. A `subscribed` reply with a `chanId` in use is refused. The resubscribe backoff of rule 10 for each cause, its reset, a wait across a reconnect and under a clock that steps back, and no wait for trades, ticker or candles. Info codes before the handshake. Candle and trade frames over their caps. |
| Native | In `crates/niscoa-feed/tests/native.rs`, against a local socket: a session runs and reconnects, failed reconnects wait longer each time, a refused `ws://` URL, and a message longer than `MAX_FRAME_BYTES` ends the connection. |

Features and targets

- Default build: native and wasm32, no I/O.
- Feature `native` (not default): module `native`, with `tokio`, `tokio-tungstenite` and `rustls`. Only `niscoa-cli` enables it. `niscoa-node` and `niscoa-wasm` MUST NOT.
- `run` connects to `BITFINEX_WS_URL`. `run_with_url` refuses a `ws://` URL unless its host is a loopback IP address written as an address, such as `127.0.0.1` or `[::1]`. A name such as `localhost` is never trusted to resolve to one. Every other host needs `wss://`.
- The socket refuses a message or a frame longer than `MAX_FRAME_BYTES` before it buffers it whole. The connection then ends and the runner reconnects.
- The runner adds a random part of 0 to 25% to each reconnect delay of the session (rule 14), so that many clients cut off together do not reconnect in step.
- The runner gives the session a clock that moves with a monotonic clock. It starts at the wall clock, and at each connect it moves forward to the wall clock if that is ahead. It never goes back, and a step of the wall clock can neither fake a stall nor hide one.
- A connect times out after 15 s. A socket write or close times out after 10 s, so a peer that stops reading cannot hold the runner.

### 3.7 niscoa-paper

Purpose: a simulated trading account against a live L3 book. Order handling, the fill model, fees, positions, P&L, journal, statistics, equity curve, snapshot and restore.

MUST NOT: touch a ledger, a key or a network; alter the book it reads; use a float; support a quote asset other than its configured one, short positions or simulated latency.

Public API

```rust
pub struct PaperConfig { pub quote: AssetId, pub starting_cash: Amount, pub maker_fee_bps: u32, pub taker_fee_bps: u32 }
// Defaults: quote USD, starting_cash 100 000, maker 10 bps, taker 20 bps. They are settings, not a venue's fee schedule.
impl PaperConfig {
    pub const MAX_FEE_BPS: u32 = 10_000;       // the whole quote amount of a fill. Reading a larger rate is an error.
}

pub struct PaperMarket { pub market: MarketId, pub min_qty: Qty, pub price_sig_digits: u32, pub book_len: u32 }
pub struct PaperOrderRequest { pub market: MarketId, pub side: Side, pub kind: OrderKind, pub qty: Qty, pub tif: Tif, pub post_only: bool }

pub enum PaperOrderStatus { Open, Filled, Cancelled }
pub struct PaperOrder { pub id: OrderId, pub request: PaperOrderRequest, pub price: Option<Price>, pub filled: Qty, pub remaining: Qty,
                        pub status: PaperOrderStatus, pub estimated: bool, pub queue: Option<QueuePosition>, pub created_at_ms: u64 }
pub enum Liquidity { Maker, Taker }   // niscoa-node declares an enum with the same JSON for devnet fills (section 3.8)
pub struct PaperFill { pub order_id: OrderId, pub market: MarketId, pub side: Side, pub price: Price, pub qty: Qty, pub fee: Amount,
                       pub liquidity: Liquidity, pub trade_through: bool, pub estimated: bool, pub time_ms: u64 }
pub enum PaperCancelReason { Requested, IocRemainder, InsufficientVisibleDepth, MarketClosed, Restored }
pub enum PaperReject { UnknownMarket, QuoteNotSupported, UnsupportedTif, PostOnlyNeedsGtc, PostOnlyWouldCross, BelowMinQty,
                       InvalidPrice, InsufficientCash, InsufficientPosition, MarketNotLive, UnknownOrder, OrderNotOpen }
pub enum PaperEvent {
    Accepted { order: PaperOrder },
    Filled { fill: PaperFill, order: PaperOrder },
    Cancelled { order: PaperOrder, reason: PaperCancelReason },
    EstimatedChanged { order_id: OrderId, estimated: bool },
}
pub struct Position { pub market: MarketId, pub qty: Qty, pub avg_cost: Price, pub realized_pnl: Notional, pub fees: Amount }
pub struct PaperStats { pub orders_placed: u64, pub fills: u64, pub volume_quote: Amount, pub fees_paid: Amount, pub realized_pnl: Notional,
                        pub closing_fills: u64, pub winning_fills: u64, pub max_drawdown: Amount }
pub struct EquityPoint { pub time_ms: u64, pub equity: Amount }
pub struct JournalEntry { pub seq: u64, pub time_ms: u64, pub event: PaperEvent }
pub struct PaperSnapshot { pub version: u32, pub config: PaperConfig, pub cash: Amount, pub positions: Vec<Position>,
                          pub orders: Vec<PaperOrder>, pub next_order_id: OrderId, pub journal: Vec<JournalEntry>,
                          pub journal_dropped: u64, pub equity_curve: Vec<EquityPoint>, pub equity_curve_dropped: u64,
                          pub stats: PaperStats }
// version is 1. cash includes the reservations of open orders. orders are the open orders by ascending id.
// journal and equity_curve hold the newest entries, oldest first. The two counts say how many older ones were dropped.
pub enum PaperError { UnsupportedVersion, Inconsistent }

pub struct PaperAccount { /* state of one account */ }
impl PaperAccount {
    pub fn new(config: PaperConfig, now_ms: u64) -> Self;     // holds out-of-range settings at their bound (account rules)
    pub fn set_market(&mut self, market: PaperMarket);
    pub fn place(&mut self, request: PaperOrderRequest, book: &Book, state: FeedState, now_ms: u64, out: &mut Vec<PaperEvent>) -> Result<OrderId, PaperReject>;
    pub fn cancel(&mut self, id: OrderId, now_ms: u64, out: &mut Vec<PaperEvent>) -> Result<(), PaperReject>;
    pub fn on_book_changes(&mut self, market: &MarketId, changes: &[BookChange], book: &Book, now_ms: u64, out: &mut Vec<PaperEvent>);
    pub fn on_book_reset(&mut self, market: &MarketId, book: &Book, now_ms: u64, out: &mut Vec<PaperEvent>);
    pub fn on_trade(&mut self, market: &MarketId, trade: &Trade, book: &Book, state: FeedState, now_ms: u64, out: &mut Vec<PaperEvent>);
    pub fn on_state(&mut self, market: &MarketId, state: FeedState, now_ms: u64, out: &mut Vec<PaperEvent>);
    pub fn on_time(&mut self, now_ms: u64, out: &mut Vec<PaperEvent>);
    pub fn cash(&self) -> Amount;
    pub fn reserved_cash(&self) -> Amount;
    pub fn positions(&self) -> Vec<Position>;                 // in market order
    pub fn orders(&self) -> Vec<PaperOrder>;                  // ascending order id
    pub fn equity(&self) -> Amount;
    pub fn mark_price(&self, market: &MarketId) -> Option<Price>;
    pub fn unrealized_pnl(&self, market: &MarketId) -> Option<Notional>;
    pub fn stats(&self) -> PaperStats;
    pub fn equity_curve(&self) -> &[EquityPoint];
    pub fn journal(&self) -> &[JournalEntry];
    pub fn snapshot(&self) -> PaperSnapshot;
    pub fn restore(snapshot: PaperSnapshot, now_ms: u64, out: &mut Vec<PaperEvent>) -> Result<Self, PaperError>;
    pub fn state_hash(&self) -> u64;
}
```

Account rules

- An account has one quote asset, `USD` in v1. `place` returns `QuoteNotSupported` for a market with another quote. Such markets are view-only.
- Positions are long only. A sell larger than the position minus the quantity of open sells is `InsufficientPosition`.
- A buy reserves `n = ceil(price * qty / 10^8)` plus `ceil(n * bps / 10 000)` from cash, where `bps` is the larger of the maker and the taker rate, so that any mix of maker and taker fills stays inside the reservation. A limit buy reserves at its rounded limit price. A market buy reserves its whole quantity at the worst price it would take from the visible book, even when the book cannot fill all of it, and nothing when it would take nothing. A reservation above cash minus the reservations of open buys is `InsufficientCash`. Each buy fill pays out of the reservation, and the rest of it is released when the order ends.
- Fee rates are at most 10 000 bps (`PaperConfig::MAX_FEE_BPS`), so a fee is never more than the quote amount of its fill. Reading a larger rate from JSON is an error. `new` takes a larger rate as 10 000 and a starting cash above `i128::MAX` raw units as `i128::MAX` raw units, the ranges that `restore` accepts. It does not tell the caller.
- A sum of money stops at `i128::MAX` raw units instead of overflowing, so every amount is also a `Notional`.
- Arithmetic is exact on integers. `product = price raw * qty raw` is the exact quote value in units of 10^-16. Rounding is as follows.

| Amount | Rule |
|---|---|
| fee of a sell fill | `ceil(product * bps / 10^12)`, that is `ceil(notional * bps / 10 000)` on the unrounded notional, at the maker or taker rate of the fill. It is never more than the quote amount of the fill. |
| cash received by a sell fill | `floor(product / 10^8)` minus its fee |
| cash paid by a buy fill, and its fee | Cumulative per order: after each fill the order has paid `ceil(sum of product / 10^8)` as quote amount and `ceil(sum of product * bps / 10^12)` as fees, where each fill counts with its own rate. A fill pays the rise of those two totals, and its fee is the rise of the second. The first fill of an order therefore pays exactly `ceil(product / 10^8)` and `ceil(product * bps / 10^12)` of that fill. A later fill may pay one raw unit less. |
| exact cost basis of a position | in units of 10^-16: the sum over its buy fills of `product` plus the fee of the fill (`fee raw * 10^8`). A sell scales it to the quantity left, rounded up. A restored position starts from `avg_cost * qty`. |
| `avg_cost` | the exact cost basis divided by the quantity, rounded up. It includes the buy fees. A sell leaves it unchanged. It is 0 when the quantity is 0. |
| realised P&L of a sell | `(price - avg_cost) * qty / 10^8` rounded toward negative infinity, minus the fee of that sell. The buy fees are in `avg_cost`, so realised P&L is after all fees. |
| mark price | the middle of the best bid and the best ask of the last book seen, rounded down, when both exist. Otherwise the price of the last trade seen. Otherwise none. |
| unrealised P&L | `(mark - avg_cost) * qty / 10^8` rounded toward negative infinity. None without a mark. |
| marked value of a position | `mark * qty / 10^8` rounded down. A position whose market has no mark is valued at its `avg_cost`. |

- A fill whose arithmetic would overflow does not apply. Cash, the position, the order and the statistics do not change, and no `Filled` event is emitted. A buy fill does not apply when its new `avg_cost`, buy fees included, would pass the largest price, `i64::MAX` raw units (about 92 billion), or when the position's quantity would pass the largest quantity, `u64::MAX` raw units (about 184 billion units). The quantity case can happen with real Bitfinex prices. On a pair priced near 0.00001 USD the largest quantity costs about 1.8 million USD, so a large starting cash can reach it. A taking order still uses up the visible liquidity of fill rule 2 for a fill that does not apply. A market or `Ioc` remainder is then cancelled with its usual reason (fill rule 1), and a `Gtc` order keeps the quantity unfilled.
- Equity is cash plus the marked value of every position. `new` adds a first point to the equity curve at `now_ms` with the starting cash. A point is then added on every fill and once every 60 000 ms in `on_time`. `max_drawdown` is the largest fall of equity from an earlier peak, over the points of the equity curve.
- The account sees a market's book and trades only. A market that is subscribed with a ticker alone (priority 3 of section 3.9) keeps the mark of the last book or trade the account saw there, and a position restored from a snapshot has no mark until its market delivers a book or a trade. Such a position is valued at its `avg_cost` meanwhile.
- A position stays listed after its quantity returns to 0.
- A closing fill is a sell fill. It is winning when its realised P&L is positive.
- Paper order ids count up from 1 within the account. They are never reused, across restore included. The counter stops below 2^53 - 1: when it has reached that value, `place` returns `UnknownOrder`, so the largest id given out is 2^53 - 2.
- Every `now_ms` above 2^53 - 1 is taken as 2^53 - 1, and every count stops at 2^53 - 1: `orders_placed`, `fills`, `closing_fills`, `winning_fills`, `journal_dropped` and `equity_curve_dropped`. So the snapshot stays valid JSON. Once `journal_dropped` has stopped, the first kept entry has a seq of `journal_dropped + 1` or later.
- Journal `seq` starts at 1 and rises by one with each entry, up to 2^63 - 1 (`MAX_SEQ` inside the crate). Past it the account still emits every event but journals none, so no seq is written twice and every snapshot stays one that `restore` accepts. An account needs about 2^63 entries to get there, so only a crafted snapshot comes near it.
- Limit prices follow the venue's precision. A limit price that is not positive is `InvalidPrice`. A positive limit price with more than `price_sig_digits` significant digits is then rounded to that many digits toward the passive side, down for a buy and up for a sell. `price_sig_digits` 0 leaves prices as they are. A sell price whose rounding would pass the largest price is `InvalidPrice`. `PaperOrder.price` holds the rounded price. A quantity of zero or below `min_qty` is `BelowMinQty`.
- `place` checks in this order and returns the first failure: `UnknownMarket`, `QuoteNotSupported`, `UnsupportedTif`, `PostOnlyNeedsGtc`, `InvalidPrice`, `BelowMinQty`, `MarketNotLive`, `PostOnlyWouldCross`, then `InsufficientPosition` for a sell or `InsufficientCash` for a buy, then `UnknownOrder` when the id counter has stopped. `MarketNotLive` covers a market order, a post-only order and a limit order that would take, while the market's state is not `Live`, and any order in a `Closed` market.
- After `UnknownMarket` and before its other checks, `place` records `state` as `on_state` does and, in a `Live` market, joins the deferred orders of that market (fill rule 10). It can therefore emit events for other orders even when it refuses. A refused order emits nothing of its own and uses no id.

Fill model. These rules are normative. "Our order" is a resting paper order at price `P` on side `S`. "The window" is the part of the book the feed delivers: the best `book_len` orders of each side.

1. **Taking.** A market order, and a limit order whose price crosses the book, takes visible liquidity first. It walks the opposite side from the best price in queue order, skips what paper orders already took (rule 2), and fills at each resting order's price as taker, with one fill for each price. A limit order stops at its limit price. A market order is `Ioc`: what the visible book cannot fill is cancelled with `InsufficientVisibleDepth`. An `Ioc` limit remainder is cancelled with `IocRemainder`. A `Gtc` limit remainder rests.
2. **Consumed liquidity.** Quantity that a paper order took from a venue order id is remembered for that id and is not available to later paper orders. The memory is dropped when the venue changes or removes that id.
3. **Post-only.** A post-only order is checked against the visible book: when its price is at or beyond the best visible price of the other side it is refused with `PostOnlyWouldCross`, even when paper orders already took that liquidity. Post-only with `Ioc` is `PostOnlyNeedsGtc`. `Tif::Fok` is `UnsupportedTif`.
4. **Joining.** When our order starts to rest, the engine records the venue orders at `P` on side `S` at that moment, each with its quantity, and `ahead`: their total quantity minus the trade credit at `P` (rule 9), never below 0. Quantity that paper orders took from them (rule 2) still counts. The trade credit is subtracted because the book change of that traded quantity has not arrived yet, and rule 6 nets it against the credit without moving the queue. Venue orders that arrive later at `P` are behind and are ignored. Several paper orders at one price queue in the order they joined.
5. **In window.** Our order is in the window when side `S` holds fewer than `book_len` orders, or when `P` is strictly better than the worst visible price of side `S`. Otherwise it is outside. An order outside the window has `estimated = true`. Rules 6 and 7 do not apply to it; only rule 8 fills it. The engine checks the window after each book update and each book reset. When an order enters the window it joins again by rule 4, and `estimated` becomes false. Each change emits `EstimatedChanged`.
6. **Removal ahead.** A `Removed` or `Reduced` change of a tracked id by quantity `q` nets against the trade credit first: `n = min(q, trade_credit)`, `trade_credit -= n`. The rest, `r = q - n`, is added once to `removal_credit` and leaves the queue. Each paper order that tracks the id lowers its tracked quantity for that id to at most what the venue order keeps at `P`, and `ahead -= min(r, d)`, where `d` is how much its tracked quantity fell. An `Increased` change of a tracked id adds to its tracked quantity and to `ahead`. A `Moved` change of a tracked id away from `P` is a `Removed` of the order as it was.
7. **Trade at our price.** A trade at price `P` whose taker side is opposite to `S`, of quantity `t`, nets against the removal credit first: `n = min(t, removal_credit)`, `removal_credit -= n`. The rest, `r = t - n`, consumes the queue: `c = min(r, ahead)`, `ahead -= c`, `trade_credit += c`. What is left, `r - c`, fills our order as maker at `P`, up to its remaining quantity. Paper orders at one price share the trade in the order they joined: each one's `ahead` falls by all the venue quantity the trade has consumed up to and including its turn, and quantity that filled an earlier paper order does not move a later one forward.
8. **Trade through.** A trade at a price strictly beyond `P` (below `P` for our bid, above `P` for our ask) whose taker side is opposite to `S` fills our whole remaining quantity as maker at `P`. The fill has `trade_through = true`. Such a print whose taker is on side `S` fills nothing: it means that our order rests across liquidity a paper order took, and no one traded against our order.
9. **Credits.** `trade_credit` and `removal_credit` are kept per market, side and price. A credit expires 500 ms after it was last increased. `on_time` drops expired credits. The two credits stop one venue fill from advancing the queue twice, once as a trade print and once as a book change.
10. **Feed state.** While the market's `FeedState` is not `Live`, rules 6 and 7 are suspended and only rule 8 fills. `place` refuses with `MarketNotLive` what would act on a book that may be stale (account rules above). A `Gtc` limit order that would not take is accepted and rests deferred: estimated, without a queue and never filled, rule 8 included. An `Ioc` one is cancelled with `IocRemainder`. A deferred order joins at the next book reset if it does not cross that book, or else at the first `place`, `on_trade`, `on_book_changes` or `on_book_reset` call that finds the market `Live`. There it first takes what it crosses by rule 1: it emits `EstimatedChanged` to false, and its taker fills have `estimated = false`. Then the rest joins by rules 4 and 5. Deferred orders join in id order. In `place` and `on_trade` they join before the new order or the trade acts. `place` and `on_trade` record the state they are given as `on_state` does. On `Closed` every open order of the market is cancelled with `MarketClosed`.
11. **Book reset.** After a new snapshot the engine keeps each tracked id that is still at `P`, at the smaller of its old and new quantity, and drops the others. `ahead` becomes the smaller of its old value and the sum of the kept quantities. The engine clears the credits of that market, and keeps the memory of rule 2 only for venue orders that are exactly as they were.
12. **Snapshot trades.** The engine never acts on `TradeSnapshot`. Only `Trade` events reach `on_trade`.
13. **Restore.** `restore` cancels every open order of the snapshot with `Restored`. Positions, cash, journal, statistics, the equity curve and the order id counter are kept.

What the model does not know: the venue's true time priority inside a level (snapshot order is by order id), hidden orders, and anything outside the window. Fills are estimates. Every paper fill is labelled as simulated in the interface (section 5.4).

`PaperSnapshot` is versioned JSON (`version: 1`). It is the persistence format in the browser and the export and import format. The journal holds at most 10 000 entries and the equity curve at most 10 000 points. The oldest are dropped first and the snapshot counts what was dropped. The snapshot holds no drawdown peak. After a restore the peak is the highest point of the kept equity curve, so a fall from an older, dropped peak no longer counts in `max_drawdown`. Market settings, books, queues and credits are not part of the snapshot. After a restore the caller sets the markets again, and each starts `Connecting`.

Reading a snapshot. A journal or an equity curve of more than 10 000 items is refused while it is read: the reader stops at the item after the 10 000th. `restore` returns `UnsupportedVersion` for a version other than 1. It returns `Inconsistent` for a snapshot the account could not have written. These are the checks.

| Part | Refused when |
|---|---|
| ranges | a fee rate above 10 000 bps. A starting cash, cash, `volume_quote`, `max_drawdown` or equity point above `i128::MAX` raw units. A realised P&L, of the statistics or of a position, equal to `i128::MIN`. A count, or a time in an order, a journal entry, an event or an equity point, above 2^53 - 1. |
| statistics | `fees_paid` above `volume_quote`. `orders_placed` at or above `next_order_id`. `closing_fills` above `fills`, or `winning_fills` above `closing_fills`. |
| ids | `next_order_id` 0 or above 2^53 - 1. An order with id 0. An order or a journal event whose order id is not below `next_order_id`. |
| positions | not in market order, in another quote asset, a negative `avg_cost`, an `avg_cost` other than 0 at quantity 0, or `fees` above `fees_paid`. |
| orders | not in ascending id order, not open, nothing remaining, `filled` plus `remaining` not equal to the requested quantity, or another quote asset. |
| journal | a first seq other than `journal_dropped + 1`, except a first seq above 2^53 - 1 once `journal_dropped` has stopped at 2^53 - 1. A seq that does not rise by one. A last seq above 2^63 - 1. |

Accepted residual. `positions` and `orders` are read with no limit on their count, and `restore` emits one `Cancelled` event into `out` for each open order. A crafted file therefore costs memory and time in proportion to its size, for the user who imports it and nobody else. A real limit needs caps on open orders and on markets per account, which would add a `PaperReject` variant. Until then the web app MUST cap the size of an imported file before it parses it (section 5.9). This residual stays open until the web app ships that cap.

Required tests

| Kind | Content |
|---|---|
| Replay | A synthetic tape of `MarketEvent`s with scripted orders, run twice: identical events and `state_hash`. Tapes are synthetic; no recorded venue data is committed. |
| Unit | Each fill rule. Rule 6 then 7 and rule 7 then 6 for one venue fill advance the queue once. A pure cancel ahead followed 600 ms later by a trade fills as if no credit existed. Window entry and exit. Reuse of consumed liquidity is refused. Fees, average cost, realised P&L and drawdown against hand-computed values. Limit prices round toward the passive side. Restore cancels open orders. |
| Property | `ahead` increases only by rule 6 `Increased` or by window entry. Cumulative fill never exceeds order quantity. With no trades and no crossing there is no fill. Outside rule 8, maker fills at one price never exceed trade volume at that price. Cash and reserved cash never go negative. The engine never changes the book's `state_hash`. Snapshot then restore then snapshot is stable apart from the cancelled orders. |
| Bounds | In `crates/niscoa-paper/tests/audit_run1.rs`. Counts restored at 2^53 - 1 still encode after more events. A journal near the top of `u64` never leads to a snapshot that `restore` refuses, and the journal stops at 2^63 - 1 without repeating a seq. A fee rate above 10 000 bps is refused on read, `new` holds rates and starting cash at their bounds, and at 10 000 bps a sell fee takes the proceeds and no more. Each refusal of the ranges and statistics rows above, with no event emitted. A journal or an equity curve over 10 000 items is refused while it is read. A buy fill that cannot apply creates no position. |

Features and targets: native and wasm32. No features.

### 3.8 niscoa-node

Purpose: the devnet node. An axum server, the sequencer loop, devnet matching per market, the session store, the faucet, the labelled bot, persistence, and static serving of the web app.

MUST NOT

- connect to Bitfinex or relay any third-party market data;
- depend on `niscoa-feed` or `niscoa-paper`;
- contain a built-in sequencer key;
- accept a read token on a route that changes state;
- change a balance except by admitting a transaction to the pending block;
- acknowledge a session, order, cancel or revoke request before its durable write returned.

Structure

```
async shell (tokio, axum)                         sequencer loop (one task, single writer)
  HTTP handlers, WebSocket connections  --cmd-->    Ledger (head, pending block)
  static files                          <-reply--   session store, budgets, reservations
  timers                                            one MatchingBook per market
                                                    faucet limits, bot, market data builders
                                    <--snapshots--  published read view and event streams
```

- The sequencer loop owns every piece of mutable state. Handlers send it commands over a channel and wait for the reply. Commands are processed strictly in arrival order, one at a time.
- The loop's logic is a deterministic core: `Sequencer::handle(command, now_ms)`. The shell supplies randomness from `OsEntropy` and `now_ms`: the larger of the system clock and the largest `now_ms` used before, by the loop or by a read. `now_ms` never decreases (PROTOCOL 10). The loop writes the largest `now_ms` used to `meta.now_ms` in every `node.redb` transaction, and at start it takes that value as the lower bound, so the rule holds across a restart.
- Reads are served from an immutable view that the loop publishes after each command and after each timer pass that changed state (sequencer rule 7). A read never blocks the loop. A read can therefore show an order or a grant that reached its `expires_at_ms` after the last publication as open, until the next command or timer pass publishes a new view.
- The read token is checked at the time of the read, not against the view alone. The read path and the loop share one clock. Both take `now_ms` as the larger of the system clock and one shared maximum, and raise that maximum to the value they take, for example with an atomic `fetch_max`. The largest `now_ms` used, which the loop writes to `meta.now_ms`, is that shared maximum. A read refuses a token with `unauthorized` when its grant is revoked in the view or has `expires_at_ms` at most the read's `now_ms` (PROTOCOL 10.3). This applies to the REST routes, to a WebSocket `auth` frame, and to every WebSocket `subscribe` to `orders` or `fills`. A refused subscribe gets `error` with `unauthorized` and no snapshot.
- The crate is a binary and a library. The library exposes the router and the sequencer so that integration tests drive them without a socket.
- The library declares the node records and frames of API 6.5 with the JSON of `docs/API.md`, and keeps a golden file of each in `crates/niscoa-node/tests/golden/` (section 3). Among them are `Liquidity` and `OrderStatus` of devnet orders and fills. They have the same JSON as the `niscoa-paper` enums but are declared here, because the node does not depend on `niscoa-paper`. The client types it shares with the wallet and the CLI come from `niscoa-wallet` (section 3.3).

Sequencer rules

1. Transactions. `POST /v1/txs` decodes the JSON, refuses payload tags 32 and 33 with `sender_not_allowed`, and calls `Ledger::admit`. The node rule passed to `admit` is the `TradingWithdraw` check of PROTOCOL 10.8 (`reserved_by_orders`). The reply says `pending`. It is not final (PROTOCOL 8.9, step 11).
2. Blocks. The loop seals no later than `block_interval_ms` after the pending time was fixed, and at once on `BlockFull`. Sealing is: `Ledger::seal`, append the block to the block log and flush it to disk, `Ledger::commit`, store the new height as `meta.head_height`, then publish. Nothing about the block is visible to a client before the flush returned. If the append fails the node stops. A seal inside a command, on `BlockFull` while that command's `Settle` transactions are admitted, first commits the `node.redb` changes of that command so far, `last_order_id` included (PROTOCOL 10.11).
3. Rotation. When an admitted transaction has the effect `KeysRotated`, the loop revokes every grant of that account at once (PROTOCOL 10.10).
4. Sessions. Open, revoke, order evaluation and cancel follow PROTOCOL 10.2 to 10.10 step by step, with the reasons given there. Spend arithmetic comes from `niscoa_wallet::{spend, spend_asset, check_order_shape}`. A cancel checks PROTOCOL 10.9 steps 8 and 9 against the node's own order record and only then calls `MatchingBook::cancel_owned` with the account's owner number (section 3.5).
5. Orders. An accepted order gets the next `order_id` and goes to the market's `MatchingBook`. For an order that produced fills the loop builds `Settle` transactions with `niscoa_wallet::sign_sequencer_payload`, at most `MAX_FILLS` fills each, in match order, and admits them before it handles the next command. If one is refused, or if `submit` rejects an accepted order, the node has a fault and stops (PROTOCOL 10.7).
6. Reservations are derived from the open orders after every change. They are never stored.
7. Expiry and timers. Before the loop handles any command at `now_ms`, it cancels every order and ends every grant whose `expires_at_ms` is at most `now_ms` (PROTOCOL 10.10). Due items are handled in ascending order of time, then of order id or grant id. The loop also wakes at least every 50 ms for a timer pass: it applies the same expiry, deletes the `node.redb` rows that are due, seals a due block and steps the bot. When the expiry or the deletions of a timer pass changed anything, the loop commits those `node.redb` changes in one transaction and then publishes a new view.
8. Fills are published twice: first with `settled: false` when matched, then with `settled: true`, the block height and the `txid` once the block that carries the `Settle` is durable.

Devnet market data

- For each market the loop turns `BookChange`s into `L3Delta`s and publishes `MarketEvent`s from `niscoa_types::md`. Book updates are batched for at most 50 ms into one `BookBatch`. `verified` is `None`.
- `BookMeta.seq` is the number of `BookBatch` events the node has produced for the market since it started. Each batch carries a `seq` one above the batch or snapshot before it. A snapshot carries the `seq` of the last batch it includes, 0 when there is none. Trades, tickers, candles and status events do not change it (API 2.3).
- A devnet trade is one fill. Its `time_ms` is the `time_ms` of the block that carries its `Settle`, which is fixed when the `Settle` is admitted. Its `id` is the count of fills settled on the chain so far, from 1. The trade, and the ticker and candle changes it causes, are published when that block is durable, never before.
- Candles are built from trades for all eight `Timeframe`s, `H4` included. The ticker is built from the book and the trades of the last 24 hours.
- Trade and candle history is rebuilt from the `Settle` transactions of the block log at start. It is therefore the same before and after a restart.

Faucet (node policy)

- `POST /v1/faucet` with an address builds one `Faucet` transaction for each asset whose `faucet_amount` is not 0.
- One address is served at most once per `--faucet-cooldown-ms`. One client IP address is served at most 20 times per hour. A refusal has the error type `faucet_limited`.
- The counters are in memory and are lost on restart.

The bot

- The bot gives devnet markets liquidity. It is simulated activity and is always labelled: `NetworkInfo.botAccounts` lists its addresses, `MarketInfo.liquidity` is `"bot"`, and the interface shows that label on every devnet book (section 5.4).
- It consists of two ordinary accounts, a maker and a taker, so that trades happen. Their keys are created from the operating-system generator when the network is created and are kept in `<data-dir>/bot.key`.
- The bot uses the public path: it registers, receives faucet transactions (exempt from the faucet limits), deposits to its trading balance, opens a session with a signed grant, and places signed order intents. Every rule applies to it.
- Its decisions are a pure function of its seed, its step number, the book and its balances. The seed is `--bot-seed`; without the flag it is the first 8 bytes of the `chain_id` as a big-endian integer. The generator is SplitMix64, implemented in the crate.
- Each step (every 1 000 ms): the reference price moves by a random whole number of ticks between -2 and +2, starting from `--bot-mid`. The maker keeps five post-only orders per side at one to five ticks from the reference price, with random quantities between one and twenty times `min_qty`, and cancels its orders that are no longer at a target price. With probability one in four the taker sends one `Ioc` order of one to five times `min_qty` that crosses the best opposite price.
- `--no-bot` disables it.

Persistence. Everything is under `--data-dir`.

| File | Content | Written |
|---|---|---|
| `genesis.nce` | `NCE(GenesisConfig)` | once, when the network is created |
| `blocks.log` | the block log of section 3.4; first record is the genesis block | appended and flushed at every seal |
| `sequencer.key` | 160 bytes: account seed [64], then recovery seed [96]; owner-only permissions | once, unless `--sequencer-key-file` points elsewhere |
| `bot.key` | 320 bytes: two accounts, each as account seed [64] then recovery seed [96]; owner-only permissions | once |
| `node.redb` | session state (below) | in committed transactions: before the acknowledgement of each request that changes it; before a seal inside a command (sequencer rule 2); after each seal, for `meta.head_height` (rule 2); and after each timer pass whose expiry or deletions changed it (rule 7) |

`node.redb` tables. Values are JSON as `docs/API.md` shapes them, unless stated.

| Table | Key | Value |
|---|---|---|
| `grants` | `grant_id` [32] | the opened `SignedGrant`, the read token, the revoked flag, and per budget asset `charged` and `open` |
| `session_keys` | `session_pk` [1984] | `grant_id` [32] |
| `read_tokens` | token [32] | `grant_id` [32] |
| `client_ids` | `grant_id` [32] then `client_id` [16] | empty |
| `floors` | address payload [33] | the revocation floor, `u64` big-endian |
| `revokes` | `NCE(GrantRevoke)` of an accepted request | the `revoked` list of its first answer |
| `meta` | `last_order_id`, `head_height`, `chain_id`, `now_ms` | `u64` big-endian, `u64` big-endian, 32 bytes, `u64` big-endian |

- These are the items PROTOCOL 10.11 requires, and two values that guard the start: `chain_id` and `head_height`.
- A grant's rows are deleted after its `expires_at_ms`. A floor is deleted when `now_ms` reaches the floor plus `MAX_GRANT_MS`. A `revokes` row is deleted when `now_ms` is greater than its `issued_at_ms` plus `CLOCK_SKEW_MS`.
- Order records, open and closed, are kept in memory with no limit in v1 and are lost on restart (API 3.6).
- The session store sits behind a trait with an in-memory implementation for tests and the `redb` implementation for the binary.

Start

1. If `genesis.nce` is absent the node creates a network: sequencer keys (from the key file, or fresh), bot keys, a `GenesisConfig` with a fresh `salt` and `created_at_ms`, and the genesis block as the first log record.
2. It builds `Chain` from `genesis.nce`. A config whose `network_kind` has the reserved tag 1 does not decode, and the node refuses to start.
3. It reads `blocks.log` with `decode_log`. With tail `Torn` it truncates the file to `valid_len`: the last record was not written completely, so its block was never acknowledged and is not part of the log (PROTOCOL 8.8). With tail `Corrupt` it refuses to start and reports `valid_len`. It MUST NOT truncate then, because sealed blocks may lie beyond the damage.
4. It replays every block through `Ledger::open`, with every rule of PROTOCOL 8.8. It refuses to start when a block fails, when the genesis block carries another `chain_id` than `genesis.nce`, when `meta.chain_id` differs, or when the replayed head is below `meta.head_height`. In the last case sealed blocks are missing from the log.
5. It takes `meta.now_ms` as the lower bound of `now_ms`. It applies the restart rule of PROTOCOL 10.11 to the session store: expired grants are deleted, and for every grant and asset `charged` is reduced by `open` and `open` becomes 0.
6. It rebuilds the derived indexes from the log: transactions by `txid`, transactions by account, trades and candles.
7. Order books start empty. The next `order_id` is `last_order_id + 1`. The bot starts.

A devnet reset is: stop the node, delete the data directory, start again. The sequencer key file MAY be kept (PROTOCOL 8.10).

What a restart loses

| Lost | Kept |
|---|---|
| The pending block: transactions that were admitted but not sealed | Every sealed block and the state it implies |
| Every resting order in every book | Opened grants, revoked flags, read tokens, seen `client_id`s |
| Fills whose `Settle` was not in a durable block (their budget charge is not given back) | Budget counters, after the restart rule |
| WebSocket connections and subscriptions | Revocation floors, the last `order_id` |
| Faucet and rate-limit counters | Trade and candle history (rebuilt from the log) |
| Order records (API 3.6) | Accepted `GrantRevoke` requests and their answers, the largest `now_ms` used |

Configuration

| Flag | Default | Meaning |
|---|---|---|
| `--listen <addr:port>` | `127.0.0.1:8787` | address of the HTTP server |
| `--data-dir <dir>` | `./data` | all persistent state |
| `--sequencer-key-file <path>` | `<data-dir>/sequencer.key` | the sequencer seeds; created when absent |
| `--web-dir <dir>` | none | serve a built web app (`web/dist`) on the same origin |
| `--cors-origin <origin>` | none; repeatable | allow a web app hosted on another origin to call `/v1` |
| `--network-name <name>` | `niscoa-devnet` | used only when a network is created |
| `--link-origin <origin>` | the three devnet defaults of PROTOCOL 8.2; repeatable | `ChainParams.link_origins`; used only when a network is created |
| `--no-bot` | bot on | do not run the bot |
| `--bot-seed <u64>` | from the `chain_id` | seed of the bot |
| `--bot-mid <price>` | `1` | starting reference price of every market |
| `--faucet-cooldown-ms <ms>` | `60000` | per-address faucet interval |
| `--log-format <text or json>` | `text` | log output |

- The node logs no secret, no read token and no request body that holds a signature.
- Mutating routes are rate-limited per client IP address: 20 requests per second with a burst of 40. A refusal is HTTP 429 with the error type `rate_limited`.
- An origin that serves the web app has to be in `link_origins`, or link statements signed there are refused by the ledger.

Static serving (`--web-dir`)

- `/` serves `index.html`. A request under `/app/` that names no file serves `app/index.html`. Other paths serve files.
- Every response carries the Content-Security-Policy of section 5.10, `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`.
- Routes under `/v1` are never shadowed by a file.

The route list and the WebSocket topics are in section 4.

Required tests

| Kind | Content |
|---|---|
| Vectors owned | `session/open-table`, `order/evaluation-table`, `order/budget-lifecycle`, `session/restart` |
| Sequencer | Driven through `Sequencer::handle` with scripted times: several transactions of one account in one block; seal timing; `BlockFull`; a rotation revokes grants and cancels orders; order and grant expiry, including an order whose `expires_at_ms` passed before the timer ran and which a later command would otherwise match; partial fill, cancel and the budget and reservation after each step; the withdraw node rule; an invalid `Settle` stops the node; a repeated revoke-all does not revoke a grant opened after the first; a system clock that steps back does not move `now_ms` back. |
| Restart | Stop after a seal and after an unsealed admit; reopen; state root, budgets, revocations and seen `client_id`s are as PROTOCOL 10.11 says. A torn last record is dropped. A damaged record before the last one stops the start. A log that ends below the stored head height is refused. A log of another chain is refused. An order with more than `MAX_FILLS` fills whose command seals a block in its middle: after a stop right after that seal, `last_order_id` and the budgets include the order. A restart with a clock behind `meta.now_ms` does not reopen an expired grant. |
| HTTP | Each route of section 4 through the router: success shape and each error type. A read token is refused on every mutating route. A read token is refused on a read, on a WebSocket `auth` frame, and on a WebSocket `subscribe` to `orders` or `fills` of a connection that authenticated earlier, from its grant's `expires_at_ms` on, before any timer pass has processed the expiry. The refused subscribe sends no snapshot. After a read refused a token for its grant's `expires_at_ms`, a system clock that steps back does not make the token work again. |
| Bot | The same seed and inputs give the same actions. Every bot order passes evaluation. |
| Market data | The published events for a scripted order flow meet the producer duties of section 3.1. Trades and candles are equal before and after a restart. |

Targets: native only.

### 3.9 niscoa-wasm

Purpose: the WebAssembly package of the web app. It is built once and holds two groups of exports. The web app creates two instances of the same module: one in the wallet worker, one on the page.

| Group | Runs in | Holds | Uses |
|---|---|---|---|
| wallet | the wallet worker only | phrase entropy, account keys, session keys | `niscoa-crypto`, `niscoa-wallet` |
| terminal | the page | feed session, books, paper account, view model; never a key | `niscoa-feed`, `niscoa-book`, `niscoa-paper` |

Rules

- The page MUST NOT call a wallet export. The worker MUST NOT call a terminal export. The two instances have separate memories, so a key in the worker's instance is not in the page's instance.
- `Session` export and import do not exist. A session key never leaves the worker. A page reload ends every session.
- Values cross the boundary as plain JavaScript objects with exactly the JSON shapes of `docs/API.md`. An absent optional is `null`. Order ids, trade ids and sequence numbers cross as decimal strings.
- Times cross as JavaScript numbers. The facade converts them to `u64` and refuses a value that is negative, fractional or above 2^53 - 1. This conversion is the only place in the workspace where a float type appears, and no arithmetic is done on it.
- A function that fails throws an object `{ errorType, errorMessage }` with the error types of `docs/API.md`. Refusal reasons use the PROTOCOL spelling. The package adds these error types of its own: `wrong_password`, `invalid_phrase`, `invalid_keystore`, `out_of_memory`, `key_mismatch`, `unknown_session`, `invalid_request` and `entropy_failed`. A paper refusal is the `snake_case` name of a `PaperReject` variant, or `subscription_limit`: `placePaper` returns it in its result and `cancelPaper` throws it.
- A panic is a defect. `console_error_panic_hook` is installed in debug builds only.
- The package is built with `wasm-pack --target bundler` and `wasm-opt` disabled. If a supported browser cannot load that package inside a module worker, the build uses `--target web` and both instances call the package's `init()` first. Nothing else changes.

Wallet group. Type names are the TypeScript types of `docs/API.md`. `Wallet` is a class; the other items are functions.

| Export | Arguments | Returns | Notes |
|---|---|---|---|
| `Wallet.create` | `password: string, nowMs: number` | `Wallet` | new phrase from 32 fresh bytes; account index 0 |
| `Wallet.restore` | `phrase: string, password: string, accountIndex: number, nowMs: number` | `Wallet` | 24 English BIP-39 words with a valid checksum. A phrase of another wallet passes this check too, so the page shows the notice of section 5.4. |
| `Wallet.unlock` | `keystore: KeystoreFile, password: string` | `Wallet` | Argon2id with the browser reader limits |
| `wallet.address` | | `string` | generation-0 address |
| `wallet.keystore` | | `KeystoreFile` | to store; holds no plaintext secret |
| `wallet.revealPhrase` | `password: string` | `string` | the 24 words; opens the keystore again to check the password |
| `wallet.setNetwork` | `info: NetworkInfo` | `string` | validates the `GenesisConfig`, computes and returns the `chainId`; when the chain id changed, drops the sessions and clears the account record and the key check |
| `wallet.setAccountRecord` | `record: AccountRecord \| null` | `KeyCheck` | PROTOCOL 6.2: derives the keys at the record's generations and compares. `null`, or a record whose `keys` is `null`, means unregistered. |
| `wallet.signRegister` | `tx: TxParams` | `SignedTx` | |
| `wallet.signTransfer` | `tx: TxParams, to: string, asset: string, amount: string, memo: string` | `SignedTx` | |
| `wallet.signTradingDeposit` | `tx: TxParams, asset: string, amount: string` | `SignedTx` | |
| `wallet.signTradingWithdraw` | `tx: TxParams, asset: string, amount: string` | `SignedTx` | |
| `wallet.signRecoveryRotate` | `tx: TxParams` | `SignedTx` | `tx.nonce` is the recovery nonce; about 1 s. The page shows the notice of PROTOCOL 8.10 before it calls this export (section 5.4). |
| `wallet.linkDraft` | `scheme: LegacyScheme, legacyId: string, origin: string, nowMs: number, validityMs: number` | `LinkDraft` | includes the statement to sign |
| `wallet.signLink` | `tx: TxParams, draft: LinkDraft, signature: string` | `SignedTx` | normalises and verifies the legacy signature first |
| `wallet.demoLink` | `tx: TxParams, scheme: LegacyScheme, origin: string, nowMs: number` | `DemoLink` | throwaway legacy key, created, used once and dropped |
| `wallet.signUnlink` | `tx: TxParams, legacyId: string` | `SignedTx` | |
| `wallet.newSession` | `request: GrantRequest, nowMs: number` | `SessionOpenRequest` | new session key kept in the worker |
| `wallet.sessions` | | `SessionInfo[]` | grant ids, markets, budgets, expiry |
| `wallet.previewOrder` | `grantId: string, order: OrderRequest, usage: BudgetUsage[], nowMs: number` | `Decision` | local steps of PROTOCOL 10.6 |
| `wallet.signOrder` | `grantId: string, order: OrderRequest, nowMs: number` | `SignedOrder` | |
| `wallet.signCancel` | `grantId: string, orderId: string, nowMs: number` | `SignedCancel` | |
| `wallet.signGrantRevoke` | `grantId: string \| null, nowMs: number` | `SignedGrantRevoke` | `null` revokes all |
| `wallet.dropSession` | `grantId: string` | nothing | zeroizes that session key |
| `wallet.lock` | | nothing | zeroizes everything; the object is unusable afterwards |
| `legacyIdFromText` | `text: string` | `string` | the user text of PROTOCOL 9.2 to the normalised identity. Text that does not convert, and an address of a kind that cannot be linked, is `invalid_request`, and the message says which. |
| `chainIdOf` | `genesis: GenesisConfig` | `string` | no key involved |

- Every export that uses the account key or the recovery key refuses with `key_mismatch` until `setAccountRecord` returned `matches: true` for the current chain. These are `signTransfer`, `signTradingDeposit`, `signTradingWithdraw`, `signRecoveryRotate`, `signLink`, `demoLink`, `signUnlink`, `newSession` and `signGrantRevoke`. `signRegister` requires that the last `setAccountRecord` for the current chain was given `null` or a record whose `keys` is `null`. Otherwise it refuses with `key_mismatch` when no `setAccountRecord` returned for the current chain, and with `already_registered` when the record has keys (API 5.3). A `setNetwork` with another chain id clears the account record as well as the key check. `signOrder` and `signCancel` use a session key and need no record.
- After a `RecoveryRotate` is included the page reads the account record again and calls `setAccountRecord`.
- No export takes or returns a phrase or a key of another wallet. `legacy-derive` is not compiled in.
- No export signs caller-chosen bytes.

Types of the wallet group. `KeystoreFile`, `NetworkInfo`, `AccountRecord`, `SessionOpenRequest`, `SessionInfo`, `SignedCancel` and `SignedGrantRevoke` are the `niscoa-wallet` types of section 3.3, and `GrantRequest`, `OrderRequest`, `BudgetUsage` and `Decision` come from there as well. The facade does not redefine them. It declares only these:

| Type | Fields |
|---|---|
| `KeyCheck` | `matches`, `accountGeneration`, `recoveryGeneration` |
| `TxParams` | `nonce`, `nowMs`, `ttlMs` (1 to 600 000) |
| `LinkDraft` | `scheme`, `legacyId`, `origin`, `nonce`, `issuedAtMs`, `expiresAtMs`, `statement` |
| `DemoLink` | `tx: SignedTx`, `legacyId`, `statement`, `label` (the fixed demo label) |

Terminal group. `Terminal` is a class. The page creates one `Terminal` per venue, so a Paper market and a Devnet market with the same name never meet. The `nowMs` that the page passes to one `Terminal` MUST NOT decrease from one call to the next (section 3.6, "Time"). The page takes it from `performance.timeOrigin + performance.now()`, rounded down to a whole number (section 5.6).

| Export | Arguments | Returns | Notes |
|---|---|---|---|
| `new Terminal` | `config: TerminalConfig` | `Terminal` | `venue` is `"paper"` or `"devnet"` |
| `terminal.setMarkets` | `markets: BitfinexMarket[]` | nothing | paper: the entries of `markets.bitfinex.json` |
| `terminal.setActive` | `market: string, timeframe: Timeframe, nowMs: number` | `TerminalOutput` | paper: adjusts subscriptions within the budget. A market that `setMarkets` did not list is `invalid_request`. |
| `terminal.setWatchlist` | `markets: string[], nowMs: number` | `TerminalOutput` | paper: ticker subscriptions for visible rows |
| `terminal.onOpen` | `nowMs: number` | `TerminalOutput` | paper: the Bitfinex socket opened |
| `terminal.onFrame` | `text: string, nowMs: number` | `TerminalOutput` | paper: one text frame from Bitfinex. The page drops a frame whose `text.length` is above `MAX_FRAME_BYTES` before it calls this (section 5.6). |
| `terminal.onClose` | `nowMs: number` | `TerminalOutput` | paper: the socket closed |
| `terminal.ingest` | `event: MarketEvent, nowMs: number` | `TerminalOutput` | devnet: one event from the node WebSocket |
| `terminal.tick` | `nowMs: number` | `TerminalOutput` | timers. Call every 250 ms. `nowMs` never below the last one given. |
| `terminal.reconnectDelayMs` | | `number \| null` | paper: when not null, reconnect after that delay |
| `terminal.setOwnOrders` | `market: string, orders: OwnOrder[]` | nothing | devnet: marks the user's orders in the book view |
| `terminal.placePaper` | `request: PaperOrderRequest, nowMs: number` | `PaperPlaceResult` | paper only |
| `terminal.cancelPaper` | `orderId: string, nowMs: number` | `PaperEvent[]` | paper only |
| `terminal.paperSnapshot` | | `PaperSnapshot` | paper only |
| `terminal.restorePaper` | `snapshot: PaperSnapshot, nowMs: number` | `PaperEvent[]` | paper only; open orders are cancelled |
| `terminal.resetPaper` | `config: PaperConfig, nowMs: number` | nothing | paper only; a new empty account |
| `terminal.view` | `options: ViewOptions` | `TerminalView` | the view model for one frame |

Types the terminal group needs from `docs/API.md`

| Type | Fields |
|---|---|
| `TerminalConfig` | `venue`, `bookLen`, `paper: PaperConfig \| null` |
| `BitfinexMarket` | `market`, `symbol`, `base`, `quote`, `minQty`, `priceSigDigits` |
| `TerminalOutput` | `send: string[]` (frames to write to the Bitfinex socket), `events: PaperEvent[]` |
| `PaperPlaceResult` | `orderId` (null when refused), `reason` (null when accepted), `events: PaperEvent[]` |
| `OwnOrder` | `orderId`, `remaining` |
| `ViewOptions` | `market`, `timeframe`, `depthLevels`, `group` (price step or null), `tapeLimit`, `since: ViewVersions \| null` |
| `ViewVersions` | one counter per pane: `status`, `book`, `trades`, `candles`, `ticker`, `watchlist`, `paper` |
| `TerminalView` | `versions: ViewVersions`, and one field per pane (below), each `null` when unchanged since `options.since` |

View model rules

- Each pane has a version counter that increases when its content changes. `view` returns a pane only when its counter differs from `options.since`. With `since: null` every pane is returned.
- `status`: the `FeedState` of the market, the reason, and whether the last checksum matched.
- `book`: `depthLevels` levels per side from `Book::depth`, each with price, quantity, cumulative quantity, order count and the quantity of the user's own orders at that level; best bid, best ask and spread. The v1 terminal shows price levels only and has no per-order rows. Per-order L3 rows for one level are a web app scope question, decided when the web app is built.
- `trades`: the trades added since the version in `since`, newest last, at most `tapeLimit`.
- `candles`: the candles that changed since the version in `since`. After a snapshot or a timeframe change the pane says `reset: true` and carries the whole series.
- `ticker`: the active market's `Ticker`. `watchlist`: the `Ticker` of each watchlist market that has one.
- `paper`: cash, reserved cash, equity, positions with mark price and unrealised P&L, and open orders with queue position and the `estimated` flag. Paper venue only.
- `view` does no work when nothing changed: it returns the same versions and every pane `null`.

Subscription budget of the paper `Terminal`. One Bitfinex connection, at most 25 subscriptions.

| Priority | Subscriptions | Count |
|---|---|---|
| 1 | active market: book, trades, ticker, candles of the shown timeframe | 4 |
| 2 | every other market with an open paper order: book and trades | 2 each |
| 3 | every other market with a paper position: ticker | 1 each |
| 4 | visible watchlist rows: ticker | 1 each, while room remains |

- Priority 4 subscriptions are dropped first when room is needed.
- `placePaper` in a market that would need subscriptions beyond the limit is refused with the reason `subscription_limit`.
- `placePaper` checks in this order and returns the first failure: `unknown_market` when `setMarkets` did not list the market, then `subscription_limit`, then it calls `PaperAccount::place`, which runs its own checks in the order of section 3.7. A request that breaks both the subscription limit and a check of `place` therefore gets `subscription_limit`. The facade makes the first two checks itself, before it calls `place`, because `place` records the feed state and joins deferred orders before its own checks, so it can emit events for other orders even when it refuses. The facade returns those events in `PaperPlaceResult.events`.
- Changing the timeframe replaces the candle subscription only. The book is not resubscribed.

Required tests

| Kind | Content |
|---|---|
| Native (`rlib`) | The wallet group and the terminal group as Rust functions: create; keystore interchange through `crates/niscoa-wasm/tests/fixtures/keystore-browser.json`, which this test writes once, and `crates/niscoa-cli/tests/fixtures/keystore-native.json`, which it opens (section 3.10); `setAccountRecord` gating, including `signRegister` refused with `key_mismatch` after a `setNetwork` with another chain id; the order of `placePaper` refusals, with `subscription_limit` before every check of `PaperAccount::place`; every `sign*` output verifies with `niscoa_crypto::proto`, a synthetic tape through `onFrame` gives the expected panes and versions. |
| wasm (`wasm-bindgen-test`) | JSON shapes of every return type against the golden files of section 3; error objects; a time above 2^53 - 1 is refused. |
| Build | `cargo check --target wasm32-unknown-unknown -p niscoa-wasm` passes. The release build prints the size of the `.wasm` file, raw and gzip. |

Size. The signature stack alone was measured at about 1.22 MB (358 kB gzip) without `wasm-opt`, on one build. The budget for the whole package is 3 MiB raw and 1 MiB gzip. A build above the budget is a defect.

Features and targets: the `cdylib` is for `wasm32-unknown-unknown` only. The `rlib` builds natively for tests. `getrandom`'s `wasm_js` feature is enabled here, by a dependency that is gated on `target_arch = "wasm32"`.

### 3.10 niscoa-cli

Purpose: the binary `niscoa`. It is the reference signer and a full client of the node. It uses the same wallet code as the browser, natively.

MUST NOT: take a password, a phrase or a key as a command-line argument or an environment variable; print a secret unless the command exists to show it; sign caller-chosen bytes.

Global options

| Option | Environment | Default |
|---|---|---|
| `--node <url>` | `NISCOA_NODE` | `http://127.0.0.1:8787` |
| `--keystore <path>` | `NISCOA_KEYSTORE` | `<config dir>/niscoa/keystore.json` |
| `--json` | | off: human-readable output |
| `--password-stdin` | | off: the password is read from the terminal without echo |

Commands

| Command | Does |
|---|---|
| `niscoa wallet new` | creates a phrase, shows it once with the notice of PROTOCOL 6.1, writes the keystore |
| `niscoa wallet restore` | prints the notice of PROTOCOL 6.1, reads 24 English BIP-39 words with a valid checksum from standard input, writes the keystore |
| `niscoa wallet address` | prints the address from the keystore file, without a password |
| `niscoa wallet phrase` | shows the 24 words after the password |
| `niscoa account [address]` | account record, balances (main, trading, reserved) and links |
| `niscoa faucet [address]` | asks the node's faucet |
| `niscoa tx register` | signs and submits `Register` |
| `niscoa tx transfer --to <address> --asset <id> --amount <n> [--memo <text>]` | `Transfer` |
| `niscoa tx deposit --asset <id> --amount <n>` | `TradingDeposit` |
| `niscoa tx withdraw --asset <id> --amount <n>` | `TradingWithdraw` |
| `niscoa tx recovery-rotate` | `RecoveryRotate` to the next generation of both keys. Before it signs, it MUST print the notice of PROTOCOL 8.10: the rotation holds on this chain only, and an account whose key leaked has to move to a new phrase. |
| `niscoa tx status <txid>` | pending, included with height, or unknown |
| `niscoa link statement --scheme <scheme> --legacy-id <text> [--validity <duration>]` | writes a draft file and prints the statement to sign |
| `niscoa link submit --draft <file> --signature <text>` | verifies the legacy signature, signs and submits `Link` |
| `niscoa link derive --scheme <scheme> --index <n>` | reads another wallet's phrase from standard input, derives the legacy key, signs the statement and submits `Link`; prints a warning first |
| `niscoa link show <legacy-id>` | the live link of a legacy identity |
| `niscoa link remove <legacy-id>` | `Unlink` |
| `niscoa session new --market <id>... --budget <asset>:<limit>:<per-order-max>... [--ttl <duration>]` | signs a grant, opens the session, writes a session file |
| `niscoa session list` | session files and their state on the node |
| `niscoa session revoke [<grant-id> or --all]` | signs and submits `GrantRevoke` |
| `niscoa order place --market <id> --side <buy or sell> --price <n> --qty <n> [--tif <gtc or ioc>] [--post-only] [--ttl <duration>]` | previews locally, signs and submits an order |
| `niscoa order cancel <order-id>` | signs and submits a `CancelIntent` |
| `niscoa order list [--market <id>] [--open]`, `niscoa order show <order-id>`, `niscoa fills [--market <id>]` | reads with the read token |
| `niscoa chain head`, `chain params`, `chain block <height>`, `chain tx <txid>` | chain queries |
| `niscoa chain verify --genesis <file> --log <file>` | replays a block log offline with every rule of PROTOCOL 8.8 and prints the head and state root |
| `niscoa markets`, `niscoa book <market> [--depth <n>]` | devnet market data |
| `niscoa feed bitfinex --symbol <symbol> [--book] [--trades] [--ticker] [--candles <tf>]` | reads Bitfinex over the native transport and prints `MarketEvent`s as JSON lines, for the user's own use |

Behaviour

- Before any signature the CLI fetches the `GenesisConfig`, computes the `chain_id` itself, reads the account record and checks `AccountKeys::matches` (PROTOCOL 6.2). On a mismatch it refuses and says that this phrase does not control the account at its current generation.
- When the node's `chain_id` differs from the one stored with a session file, the CLI discards that session file (PROTOCOL 8.10).
- The keystore file is the `KeystoreFile` JSON of section 3.3. A file written by the browser opens in the CLI and the other way round. The CLI writes with the native Argon2id parameters and reads with the native limits.
- A session file is `<config dir>/niscoa/sessions/<grant id>.json` with owner-only permissions. It holds the session seed, the `SignedGrant`, the read token, the node URL and the `chain_id`.
- `link derive` exists for tests and for users who accept the risk on their own machine. The origin of a CLI link is the first entry of `ChainParams.link_origins`.
- Output with `--json` uses the JSON shapes of `docs/API.md`.

Required tests: snapshot tests of command output with `insta` against an in-process node; keystore interchange through two checked-in fixtures, read by path because neither crate depends on the other: the CLI test opens `crates/niscoa-wasm/tests/fixtures/keystore-browser.json`, which the `niscoa-wasm` `rlib` test wrote with the browser parameters (section 3.9), and the CLI test writes `crates/niscoa-cli/tests/fixtures/keystore-native.json` with the native parameters for the `niscoa-wasm` test to open. Each fixture is written once with a fixed test password stated in the test, then frozen like a vector. Also: `chain verify` on a log written by the node tests; refusal when the account record does not match.

Features and targets: native only. It enables `niscoa-wallet/legacy-derive` and `niscoa-feed/native`.

## 4. Node interface

This section lists the routes and topics by name. `docs/API.md` defines every request, response, frame and error as TypeScript types and is authoritative for them.

Conventions

- Every route is under `/v1`. Bodies are JSON with the shapes of section 3.
- An error is an object with `errorType` and `errorMessage`. A protocol refusal uses the PROTOCOL spelling of its reason as `errorType`. The node adds `not_found`, `unauthorized`, `rate_limited`, `faucet_limited`, `unavailable` and `internal`.
- A request body, a parameter or a client frame that does not decode is `malformed`. A WebSocket `subscribe` beyond the subscription limit of a connection, and a client frame beyond the frame rate, get an `error` frame with `rate_limited` (API 4.7).
- A request that changes state carries its authorisation inside the body, as one of the signed objects of PROTOCOL sections 8 and 10. There are no signature headers.
- Private reads carry the read token: `Authorization: Bearer <token as hex>`. The token is read-only (PROTOCOL 10.3).
- Lists are paged with `pageSize` and `pageToken`.

REST routes

| Route | Authorisation | Purpose |
|---|---|---|
| `GET /v1/health` | none | status, software version, network name, chain id, head height, server time |
| `GET /v1/chain/genesis` | none | `NetworkInfo`: the `GenesisConfig`, the chain id, server time, bot accounts |
| `GET /v1/chain/params` | none | `ChainParams` |
| `GET /v1/chain/head` | none | summary of the head block |
| `GET /v1/chain/blocks` | none | block summaries, newest first, paged |
| `GET /v1/chain/blocks/{height}` | none | one block with its transactions |
| `GET /v1/chain/txs/{txid}` | none | a transaction and its status: `pending`, or `included` with height and index |
| `POST /v1/txs` | signature inside | submit a `SignedTx` |
| `GET /v1/accounts/{address}` | none | `AccountRecord`: keys and generations, nonce in the pending state, recovery nonce, balances (main, trading, reserved by orders), links |
| `GET /v1/accounts/{address}/txs` | none | transactions of the account, newest first, paged |
| `GET /v1/accounts/{address}/sessions` | none | the open grants of the account: grant id, markets, budgets, validity and revoked flag; never a read token |
| `POST /v1/faucet` | none; limited | fund an address with test assets |
| `GET /v1/links/{legacyId}` | none | the live `LinkRecord` of a normalised legacy identity |
| `POST /v1/sessions` | signatures inside | open a session: `SignedGrant`, `SessionOpen` and `openSig`; returns the grant state, the read token and the budget counters |
| `POST /v1/sessions/revoke` | signature inside | `GrantRevoke` signed by the account key |
| `GET /v1/sessions/{grantId}` | read token | state of the grant: revoked flag, expiry, `BudgetUsage` per asset |
| `GET /v1/markets` | none | `MarketInfo` of every devnet market |
| `GET /v1/markets/{market}/book` | none | L3 snapshot; `depth` counts orders per side |
| `GET /v1/markets/{market}/trades` | none | recent trades, paged |
| `GET /v1/markets/{market}/candles` | none | candles of one timeframe; `before` pages backwards |
| `POST /v1/orders` | signature inside | place an order: `SignedOrder` |
| `POST /v1/orders/cancel` | signature inside | cancel: `CancelIntent` and its signature |
| `GET /v1/orders` | read token | orders of the account; filters `market` and `status`; paged |
| `GET /v1/orders/{orderId}` | read token | one order |
| `GET /v1/fills` | read token | fills of the account; filter `market`; paged |
| `GET /v1/ws` | none; private topics need the read token | WebSocket |

A `txid` that the node does not know gives `not_found`. That is also the answer for a transaction that was pending when the node stopped (PROTOCOL 8.9, step 11). The client submits it again.

There is no route that closes a session with the session key (PROTOCOL 10.4). A session ends when its grant expires. A client ends it earlier by cancelling its orders and dropping the key, or with `POST /v1/sessions/revoke`.

WebSocket topics

| Topic | Key | Authorisation | Content |
|---|---|---|---|
| `book` | market | none | `MarketEvent`: `book_snapshot`, then `book_batch` and `status` |
| `trades` | market | none | `trade_snapshot`, then `trade` |
| `ticker` | market | none | `ticker` |
| `candles` | market and timeframe | none | `candle_snapshot`, then `candle` |
| `blocks` | none | none | a summary of each new head |
| `account` | address | none | balance changes and transaction inclusion for that address |
| `orders` | the account of the token | read token | a snapshot of open orders, then every order state change |
| `fills` | the account of the token | read token | each fill, first with `settled: false`, then with `settled: true`, height and `txid` |

- The client subscribes, unsubscribes, authenticates with the read token and pings with JSON frames. The node answers a subscription with a `subscribed` frame and then the topic's snapshot, so a client needs no REST call to start a topic.
- Every server frame carries a sequence number that counts the frames of that connection from 1. A client that sees a gap reconnects.
- Market frames are `niscoa_types::md::MarketEvent` objects as that crate serialises them, with the frame's `seq` added beside the event's keys (API 4.3). The terminal engine reads Paper and Devnet data through the same type and ignores that `seq`.
- An error is a frame with `errorType` and `errorMessage`.
- When a connection cannot keep up the node closes it. The client reconnects and subscribes again.

## 5. Web application

`web/` is one Vite project that builds two pages: a static landing page at `/` and a React app at `/app/`.

### 5.1 Structure on disk

```
web/
  index.html                landing page: static HTML
  app/index.html            shell of the React app; also served for deep links under /app/
  site.config.ts            REPO_URL, NODE_URL ('' means same origin), NETWORK_NAME, DOCS_URL
  vite.config.ts            two HTML entries, /v1 proxy, worker format, build targets, landing check
  package.json              scripts: dev, build, preview, typecheck, test, lint:landing, shots, theme:build, build:wasm
  pnpm-workspace.yaml       which dependency install scripts may run
  tsconfig.json, tsconfig.node.json
  README.md                 how to run, build, test and lint the web project
  public/                   favicon and icon set, site.webmanifest, symbol.svg, img/
  scripts/                  developer scripts: landing lint and checks, screenshots
  dev/                      a component gallery for development; not part of the build
  src/
    styles/tokens.css       brand tokens: colours, typefaces
    styles/figures.css      the .num class: fixed-width digits for columns of numbers
    landing/                landing page styles and script, and its canvas islands
    vendor/react-bits/      vendored canvas components with their own licence file
    app/
      main.tsx, routes.tsx, app.css
      shell/                app frame, status bar, account slot, error and not-found pages
      theme/                Astryx theme, palette mirror of tokens.css and its test
      terminal/             terminal page
      wallet/               wallet pages and their route list
      port/                 wallet link page
      explorer/             devnet explorer page
    lib/
      format.ts             decimal-string helpers; no JavaScript number ever holds money
    wasm/pkg/               wasm-pack output of crates/niscoa-wasm (git-ignored)
```

Stack: Vite, React with react-router (basename `/app`), zustand, the Astryx component library for shell, forms, dialogs and menus, lightweight-charts for the chart, TypeScript, vitest, pnpm. Versions are pinned in `web/package.json`.

### 5.2 Modules the app adds

These paths are part of this contract. The work that implements a feature creates them.

| Path | Content |
|---|---|
| `src/lib/api/types.ts` | the TypeScript types of `docs/API.md`, copied without change; the only TypeScript source of wire types |
| `src/lib/api/client.ts` | REST client of the node |
| `src/lib/api/ws.ts` | WebSocket client of the node: subscriptions, sequence check, reconnect |
| `src/lib/wallet/protocol.ts` | request and response types of the worker protocol |
| `src/lib/wallet/wallet.worker.ts` | the wallet worker: loads `niscoa-wasm`, holds the `Wallet` |
| `src/lib/wallet/client.ts` | `WalletClient`: the page-side asynchronous interface to the worker |
| `src/lib/engine/engine.ts` | loads `niscoa-wasm` on the page and creates the two `Terminal`s |
| `src/lib/engine/bitfinex.ts` | owns the Bitfinex WebSocket and drives the paper `Terminal` |
| `src/lib/engine/devnet.ts` | feeds node WebSocket frames to the devnet `Terminal` |
| `src/lib/markets.bitfinex.json` | market names and precision metadata (section 5.7) |
| `src/lib/appearance/` | the `Appearance` model, presets, validation and `applyAppearance` (section 5.8) |
| `src/lib/storage/` | guarded `localStorage` access and the IndexedDB store (section 5.9) |
| `scripts/update-markets.mjs` | developer script that rewrites `markets.bitfinex.json` |

### 5.3 Landing page

- Static HTML and CSS with a small script. It loads no React, no component library, no wasm and no wallet code on first load. The build fails if it does.
- Its few canvases are islands: placeholders that load their code on demand. `web/README.md` describes them.
- It links to the app, the repository and the documents. It states that Niscoa is an unaudited devnet draft whose test assets have no value.

### 5.4 App routes and venue labels

| Path | Page | Content |
|---|---|---|
| `/app/` | | redirects to `/app/trade` |
| `/app/trade` | terminal | market selector, chart, book as price levels with order count and own quantity (section 3.9), tape, order ticket, orders, positions; venue switch between Paper and Devnet |
| `/app/wallet` | wallet | address, balances (main and trading), faucet, transfer, deposit and withdraw, keys and recovery rotation, sessions. Before it calls `signRecoveryRotate`, the page MUST tell the user that the rotation holds on this chain only and that an account whose key leaked has to move to a new phrase (PROTOCOL 8.10). |
| `/app/wallet/create` | account entry | choose between a new account and restoring one |
| `/app/wallet/new` | new account | sets the password, shows the 24 words, confirms them, registers. The page MUST tell the user that this phrase is created here for Niscoa, and that the phrase of another wallet must never be typed in as a Niscoa phrase (PROTOCOL 6.1). |
| `/app/wallet/restore` | restore | takes 24 words and a password. Before the words are typed, the page MUST tell the user to enter only a phrase that a Niscoa wallet created and never the phrase of another wallet. A wallet cannot tell the two apart (PROTOCOL 6.1). |
| `/app/port` | wallet links | link an existing Bitcoin, Ethereum or Solana wallet, or try the demo wallet; list and remove links |
| `/app/explorer` | explorer | devnet blocks, transactions, accounts and links |
| any other path under `/app/` | not found | |

Venue labels

- The terminal shows a permanent badge, `PAPER` or `DEVNET`, beside the market name and on the order ticket. The submit button names the venue.
- Every paper order, fill, position and P&L figure carries the word "simulated". An order whose queue is estimated says so.
- Every devnet book and tape carries the caption that its liquidity comes from a bot. Devnet balances are labelled as test assets without value.
- A Bitfinex pair whose quote is not `USD` is view-only. The ticket is replaced by one line that says paper trading is available on USD-quoted pairs.
- The app shows the network name and, after a reset, a notice that the devnet was reset and that accounts have to register again.

### 5.5 Wallet worker

- The wallet runs in one dedicated Web Worker, `wallet.worker.ts`. The worker loads its own instance of `niscoa-wasm` and calls the wallet group only. The page reaches it through `WalletClient`. Every call is asynchronous.
- The phrase, the entropy and every account, recovery and session key stay inside the worker. The worker opens no network connection: the page does all requests to the node and hands the results in.
- The terminal works before the worker exists. The worker is created at the first wallet action.

Message protocol

| Direction | Message |
|---|---|
| page to worker | `{ id, method, params }`: `id` is a number unique per request; `method` is the name of a wallet group export without its `Wallet.` or `wallet.` prefix; `params` is the argument list |
| worker to page | `{ id, ok: true, result }` or `{ id, ok: false, error: { errorType, errorMessage } }` |

- The worker handles one request at a time, in arrival order. Slow calls (unlock with Argon2id, a recovery signature) do not block the page.
- The worker holds at most one unlocked `Wallet`. `create`, `restore` and `unlock` replace it. `lock` zeroizes it; the page then terminates the worker.
- Secrets that cross the boundary, and only these: the password (page to worker); a phrase being restored (page to worker); the result of `revealPhrase` (worker to page, to display). `revealPhrase` is the only export that returns a phrase. `create` does not return it: the new-account page calls `revealPhrase` with the password just set to show the 24 words. These are JavaScript strings and cannot be erased from memory. The page keeps no reference to them after use.
- Phrase fields have autocomplete and spell checking switched off. The app never writes a phrase to the clipboard, to storage or to a log.
- The page checks the node's chain id through `setNetwork` on start and after every reconnect. When it changed, the page discards cached nonces, grants and read tokens, and the worker drops its sessions.

Legacy signatures for links come from the user's own wallet: EIP-1193 `personal_sign`, a Solana wallet's `signMessage`, or a signature the user pastes. The app never asks for the phrase or private key of an existing wallet, and the link page MUST say so: the Niscoa web app never asks for the phrase or private key of another wallet (PROTOCOL 9.6). The link page shows the statement exactly as it will be signed and the warnings of PROTOCOL 9.6. The demo wallet path is labelled `demo wallet: generated here, holds nothing`.

### 5.6 Terminal data flow

```
Paper venue
  WebSocket to Bitfinex (page) --text frame--> terminal.onFrame(text, now)
                                                 feed core -> MarketEvent -> Book -> BookChange -> paper engine
                               <--send[]------- TerminalOutput
                                                 events[] -> store: orders, fills, notices
Devnet venue
  WebSocket /v1/ws (page) -----JSON frame----> terminal.ingest(event, now)
  REST /v1 (page) <--> WalletClient signs; orders, cancels and reads go over REST

Both
  timer, every 250 ms ---------> terminal.tick(now)
  requestAnimationFrame -------> terminal.view(options) -> TerminalView -> canvas (book, depth, tape), chart, DOM
```

- The page owns both sockets. The wasm engine does no I/O.
- The browser WebSocket has no limit on message size. So the driver drops a Bitfinex frame whose `text.length` is above `MAX_FRAME_BYTES` (2 097 152, section 3.6) before it calls `onFrame`, and the frame is never copied into wasm. `text.length` counts UTF-16 units, which is never more than the frame's UTF-8 bytes, so this check drops nothing the session would read. The session's own check of rule 5 catches the rest.
- The `now` of every terminal call is `Math.floor(performance.timeOrigin + performance.now())`, a whole number that never decreases. `Date.now()` can step back with the system clock. The session needs a time that does not (section 3.6, "Time").
- Frames are processed as they arrive, also while the tab is hidden, so paper orders keep filling.
- Rendering runs at most once per animation frame. It calls `view` with the versions of the previous frame and redraws only the panes that came back.
- The book ladder, the depth view and the tape are drawn on canvas. The chart is lightweight-charts, fed from the `candles` pane; its attribution stays visible. Low-rate parts are DOM.
- Discrete events (`PaperEvent`s, devnet order and fill frames) go to the zustand store. High-rate data never passes through React state.
- After every call that returns a `TerminalOutput` the driver writes `send` to the socket and reads `reconnectDelayMs()`. When it is not null the driver closes the socket and opens a new one after that delay.
- The Paper venue works when no node is reachable.
- Numbers reach the interface as decimal strings and are formatted with `src/lib/format.ts`. The chart library needs JavaScript numbers; the conversion happens at the chart boundary only and never feeds back.

### 5.7 Market metadata

The browser cannot call Bitfinex REST: it sends no CORS headers. The app therefore ships a static file.

- `web/src/lib/markets.bitfinex.json` holds names and precision metadata only. It holds no price, no volume and no other market data.
- `web/scripts/update-markets.mjs` rewrites it. A developer runs it on their own machine. It reads the venue's public configuration endpoint (`/v2/conf/pub:list:pair:exchange,pub:info:pair`), drops test pairs and pairs whose base or quote is not a valid `AssetId`, and sorts by market.

```json
{
  "venue": "bitfinex",
  "markets": [
    { "market": "BTC-USD", "symbol": "tBTCUSD", "base": "BTC", "quote": "USD", "minQty": "0.00004", "priceSigDigits": 5 }
  ]
}
```

| Field | Meaning |
|---|---|
| `market` | the `MarketId` used inside Niscoa |
| `symbol` | the venue's symbol, used in subscribe frames; never computed from `market` |
| `base`, `quote` | the two `AssetId`s |
| `minQty` | smallest order quantity, as a decimal string: the minimum order size of the pair's `pub:info:pair` entry |
| `priceSigDigits` | number of significant digits of a price on the venue. The script writes 5 for every pair: Bitfinex prices follow five significant digits, and `pub:info:pair` has no tick-size field. |

The `minQty` in the example is a placeholder that shows the format. Real values come from the script.

Rules

- Paper orders are available where `quote` is `USD`. Other pairs are view-only.
- Chart history is the WebSocket candle snapshot: about 240 bars per timeframe. The chart cannot scroll further back and says so. The four-hour timeframe is aggregated from one-hour candles and therefore shows about 60 bars.
- The venue sends no candle for an interval without trades. The chart draws such an interval as a flat bar at the previous close with no volume. That bar is made by the chart layer. It is not a `Candle` event and the engine does not store it.
- 24-hour figures in the market selector come from ticker subscriptions for the rows that are visible, within the subscription budget of section 3.9. Rows without a subscription show the name only.

### 5.8 Appearance

The site has one fixed dark brand theme. Brand tokens live in `src/styles/tokens.css`; `src/app/theme/palette.ts` mirrors them for the Astryx theme and a unit test keeps the two equal.

```
--c-ground:#050508  --c-surface:#14151b  --c-line:#2c3038  --c-line-strong:#4b4b4f
--c-muted:#707684   --c-dim:#b9b9bb      --c-soft:#d0d0d2  --c-text:#f5f5f7
text: Albert Sans Variable    addresses, hashes, code: JetBrains Mono Variable    wordmark: Space Grotesk Medium
```

Albert Sans has no tabular figures. Columns of numbers use the `.num` class of `src/styles/figures.css`.

Inside the terminal the user can recolour their own workspace. That is the `Appearance` object:

```ts
interface Appearance {
  v: 1;
  preset: 'graphite' | 'classic' | 'vivid' | 'blue-orange' | 'red-up' | 'amber' | 'ice' | 'high-contrast' | 'custom';
  candle: { upBody: string; upWick: string; upBorder: string; downBody: string; downWick: string; downBorder: string; hollowUp: boolean };
  book: { bid: string; ask: string; depthOpacity: number; flash: boolean };          // depthOpacity 0 to 0.20
  chart: { bg: string; grid: string; gridVisible: boolean; crosshair: string; text: string; volumeOpacity: number };   // volumeOpacity 0.1 to 0.8
  accent: string;
  density: 'compact' | 'regular' | 'comfortable';                                    // rows of 20, 24 or 28 px
  numbers: { locale: 'auto' | 'en-US' | 'de-DE' | 'fr-FR'; compactVolume: boolean; dimTrailingZeros: boolean; clock: '24h' | '12h'; tz: 'local' | 'utc' };
}
```

Presets. Unless a row says otherwise: chart background `#050508`, grid `#14151b`, crosshair `#707684`, chart text `#b9b9bb`, wick and border equal to the body, depth opacity 0.16, volume opacity 0.5.

| Preset | Up and bid | Down and ask | Accent |
|---|---|---|---|
| `graphite` (default) | `#f5f5f7` | candle `#707684`, ask `#b9b9bb` | `#d0d0d2` |
| `classic` | `#26a69a` | `#ef5350` | `#5b8cff` |
| `vivid` | `#0ecb81` | `#f6465d` | `#f0b90b` |
| `blue-orange` | `#56b4e9` | `#e69f00` | `#f0e442` |
| `red-up` | `#f6465d` | `#0ecb81` | `#d0d0d2` |
| `amber` | `#ffb000` | candle `#707684`, ask `#9498a5` | `#ffb000` |
| `ice` | `#67e8f9` | `#f472b6` | `#67e8f9` |
| `high-contrast` | `#00e676` | `#ff5252` | `#ffffff` |

`high-contrast` also sets grid `#2c3038`, crosshair `#b9b9bb`, chart text `#f5f5f7` and volume opacity 0.8.

Rules

- Custom colours: the user can change any colour field. The first change sets `preset` to `custom`. Choosing a preset replaces every colour field.
- `applyAppearance` writes the values as CSS custom properties on the element marked `[data-terminal]`: `--t-up`, `--t-up-wick`, `--t-up-border`, `--t-down`, `--t-down-wick`, `--t-down-border`, `--t-bid`, `--t-ask`, `--t-accent`, `--t-chart-bg`, `--t-chart-grid`, `--t-crosshair`, `--t-chart-text`, `--t-volume-opacity`, `--t-depth-opacity`, `--t-row-h`, `--t-num-size`. It also passes resolved hex values to the chart, which does not read custom properties.
- Appearance never changes the brand tokens outside the terminal.
- Colour is never the only cue. The book separates sides by position, and the tape and P&L carry signs.
- On load the object is validated: colours match a six-digit hex pattern, numbers are clamped to their range, an unknown preset becomes `graphite`.
- Import and export of this object as a file, and contrast badges, are not in v1.

### 5.9 Persistence

| Data | Store | Key | Notes |
|---|---|---|---|
| `KeystoreFile` | `localStorage` | `niscoa.keystore.v1` | every script of the origin can read it (PROTOCOL 6.4); the same JSON is the CLI's keystore file |
| last chain id seen | `localStorage` | `niscoa.chain.v1` | to notice a devnet reset |
| `Appearance` | `localStorage` | `niscoa.appearance.v1:<address or anon>` | written at most every 250 ms; other tabs follow through the `storage` event |
| layout: venue, active market, timeframe, watchlist, pane sizes | `localStorage` | `niscoa.layout.v1` | |
| `PaperSnapshot` | IndexedDB, database `niscoa`, object store `paper` | `default` | written at most every 5 s while it changes, and when the page is hidden or closed |

- Never stored in the browser: the phrase, the entropy outside the keystore, any account, recovery or session key, the password, a read token.
- Storage access is guarded. When the browser refuses storage the app keeps working in memory and says that nothing will be kept.
- On start the paper `Terminal` restores the stored `PaperSnapshot`. Open paper orders of the last visit are cancelled by the restore rule of section 3.7.
- Paper export writes the `PaperSnapshot` JSON to a file. Import MUST refuse a file larger than 16 MiB before it parses it. It then validates the version and restores it. A full journal and equity curve with every value at its longest take about 9 MB as compact JSON. The cap bounds the cost of the positions and orders that a snapshot reads with no count limit (section 3.7, accepted residual).

### 5.10 Content-Security-Policy

The node sends this policy with every page and asset it serves from `--web-dir`. A separate static host MUST send the same policy.

```
default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:;
font-src 'self'; connect-src 'self' wss://api-pub.bitfinex.com; worker-src 'self'; object-src 'none';
base-uri 'none'; form-action 'none'; frame-ancestors 'none'
```

- No script, style, font or image is loaded from another origin. Pages that create, unlock or use the wallet load nothing from another origin (PROTOCOL 6.5).
- `'wasm-unsafe-eval'` allows WebAssembly compilation and nothing else. There is no `'unsafe-eval'` and no inline script.
- `connect-src` names the only two destinations: the app's own origin, for `/v1`, and Bitfinex's public WebSocket.
- When the web app is hosted apart from the node, `connect-src` also names the node's origin (both `https` and `wss`), `NODE_URL` in `site.config.ts` is set to it, and the node is started with `--cors-origin`.
- The Vite development server sends no policy.

The policy limits what a faulty dependency can reach. It does not protect against the host itself: whoever serves the app can serve different code (PROTOCOL 11).

### 5.11 Below 1024 px

Below a viewport width of 1024 px the terminal uses a stacked fallback: one column, in this order: market header with venue badge, chart, order ticket, book, tape, orders and positions. Panes cannot be resized or rearranged there. The wallet, link and explorer pages are single-column at every width. There is no designed mobile interface in v1.

### 5.12 Build settings

These settings are in `web/vite.config.ts` and `web/src/app/routes.tsx`. The app does not work without them.

| Setting | Value | Why |
|---|---|---|
| HTML entries | `index.html` and `app/index.html` | two pages from one project |
| app fallback | a request under `/app/` that names no file gets `app/index.html`, in development and preview | deep links and reloads |
| proxy | `/v1` to `http://127.0.0.1:8787`, WebSocket included | same-origin API in development |
| `worker.format` | `'es'` | the worker imports the wasm package as an ES module |
| build target | `es2022` | |
| CSS target | Chrome 125, Edge 125, Safari 26, Firefox 147 | the component library's baseline; also the supported browsers |
| router | `createBrowserRouter(routes, { basename: '/app' })` | |
| landing check | the build fails if the landing page's first load contains React, the component library or app code | section 5.3 |

## 6. Build, test and run

Requirements: Rust 1.100.1 with the `wasm32-unknown-unknown` target, rustfmt and clippy. `rust-toolchain.toml` pins them and rustup installs them. Also Node 22.22 or newer, pnpm 12, `wasm-pack` for the wasm package, and the `wasm-bindgen` command-line tool at the version of `wasm-bindgen` in `Cargo.lock`, 0.2.130: `cargo install wasm-bindgen-cli --version 0.2.130 --locked`.

The toolchain is an exact release, not a moving channel, so every build and every CI run uses the same compiler. It is raised on purpose, in its own change, after reading the release notes. The workspace's `rust-version` of 1.95 stays at or below it.

Rust, from the repository root

```
cargo build --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --locked --target wasm32-unknown-unknown -p niscoa-types -p niscoa-book -p niscoa-feed -p niscoa-paper
cargo check --locked --target wasm32-unknown-unknown -p niscoa-crypto --features wasm-js
cargo check --locked --target wasm32-unknown-unknown -p niscoa-wallet -p niscoa-ledger --features niscoa-crypto/wasm-js
cargo check --locked --target wasm32-unknown-unknown -p niscoa-wasm
```

`--locked` makes a command fail when `Cargo.lock` would have to change, so a build never picks up a dependency version nobody reviewed.

Continuous integration. `.github/workflows/ci.yml` runs two jobs on every push and pull request, on `ubuntu-24.04`.

| Job | Steps |
|---|---|
| Rust | Installs the toolchain that `rust-toolchain.toml` names. Fails unless that file pins an exact release, the active `rustc` is that release, and every workspace member has `publish = false`. Then the Rust commands above except `cargo build`. |
| Web | Node 26.14.0 and the pnpm release that `web/package.json` names. `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test`, `pnpm build`. |

- Every action is pinned to a full commit SHA, with its release tag in a comment.
- The token can only read the repository. No step uses a secret. Nothing is cached between runs, so no run can plant files that a later run trusts.
- `.github/dependabot.yml` proposes updates of the crates and of the actions once a week, never a release in its first week. Each one is a pull request that a person reviews. It does not raise the toolchain pin, which stays a manual change (above). It does not cover the web app's npm packages yet.

Web, from `web/`

```
pnpm install
pnpm build:wasm      # wasm-pack build of crates/niscoa-wasm into web/src/wasm/pkg
pnpm dev             # http://localhost:5173/ and http://localhost:5173/app/ ; proxies /v1 to 127.0.0.1:8787
pnpm test            # vitest
pnpm typecheck
pnpm build           # type-check, then write web/dist
pnpm preview         # serve web/dist locally
```

`pnpm build:wasm` passes `--mode no-install` to `wasm-pack`, which then downloads nothing and uses the `wasm-bindgen` command-line tool that is already installed. That tool's version MUST equal the `wasm-bindgen` version in `Cargo.lock`.

Devnet node

```
cargo run -p niscoa-node -- --listen 127.0.0.1:8787 --data-dir ./data                 # API only; use with pnpm dev
cargo run -p niscoa-node -- --listen 127.0.0.1:8787 --data-dir ./data --web-dir web/dist   # API and the built web app on one origin
```

- The first start with an empty data directory creates a new network (section 3.8). Deleting the data directory resets the devnet.
- `./data` is git-ignored.
- The paper terminal needs no node: `pnpm dev` alone is enough for it.

CLI

```
cargo run -p niscoa-cli -- --help
```

The flags and commands in this file are the contract of each binary. A binary whose crate is not implemented yet prints its name and version and does nothing else.

## 7. What is real and what is simulated

| Thing | Status |
|---|---|
| Signatures, key derivation, addresses, keystore, canonical encoding | Real implementations of published standards, composed as PROTOCOL.md says. Nothing has been independently audited. The `ml-dsa` and `slh-dsa` crates are unaudited; they are tested against a second implementation. |
| Browser wallet | Real keys and real signatures. It is delivered by a web server, so it is only as honest as its host. It is for devnet keys. The CLI is the reference signer. |
| Devnet ledger | Real code: validation, blocks, state root, replay from the log. One sequencer and no consensus. A reset erases every account, balance, link and session. |
| Devnet assets (`NIS`, `USD`) | Test tokens without value. `USD` on the devnet is a ledger entry and has no relation to any currency. The faucet creates them from nothing. |
| Devnet matching and settlement | A real matching engine and real ledger transactions. Matching is trusted to the sequencer: blocks do not carry the traders' signatures, and whoever controls the node can move every trading balance. |
| Devnet liquidity and prices | Simulated. A labelled bot run by the node quotes and trades from a seeded random walk. Devnet prices mean nothing. |
| Session grants and budgets | Real signatures. The limits are enforced by the node and are not checked when the log is replayed. |
| Bitfinex book, trades, ticker, candles | Live public data, read by each user's own browser or CLI directly from the venue. Niscoa servers neither relay nor store it. The book shows the best 250 orders per side; chart history is the last 240 or so bars. |
| Paper orders, fills, positions, P&L, equity | Simulated in the browser. No order reaches any venue and no money is involved. Fills are estimates from queue position in the visible book; the model ignores latency, hidden orders and everything outside the visible window. |
| Paper fees | Settings of the paper account. They do not reproduce a venue's fee schedule. |
| Wallet links | Real legacy signatures, verified by the ledger. A link binds two accounts and moves nothing. On the devnet a link is erased by a reset and is evidence of nothing. Signing a link statement publishes the legacy account's public key for good, and a reset does not undo that. |
| Demo wallet | A throwaway key made in the browser that never held anything. Its link shows the flow and proves nothing. |
| Timings and sizes quoted in the documents | Measured on one arm64 machine and one build. Other hardware and browsers were not measured. |

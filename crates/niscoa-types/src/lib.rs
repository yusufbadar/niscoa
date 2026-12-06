//! Fixed-point numbers, identifiers, shared enums and market-data types for Niscoa.
//!
//! Everything here is plain data: no cryptography, no I/O, no clock, no floating point. The crate
//! builds for `wasm32-unknown-unknown`.
//!
//! # Numbers
//!
//! Prices, quantities, notionals and ledger amounts are integers that count units of 10^-8
//! ([`SCALE`]). The four types differ only in range and sign:
//!
//! | Type | Raw | Meaning |
//! |---|---|---|
//! | [`Price`] | `i64` | quote units per base unit |
//! | [`Qty`] | `u64` | quantity of the base asset |
//! | [`Notional`] | `i128` | price times quantity, in quote units |
//! | [`Amount`] | `u128` | ledger balance in base units |
//!
//! Text input is exact: [`parse_fixed`] and the `parse` methods accept a sign, a fraction and an
//! exponent, and fail instead of rounding. Text output is a plain decimal with trailing zeros removed.
//!
//! Two readers serve numbers as a venue writes them. [`Qty::parse_signed`] reads an amount whose sign
//! carries the side, exactly. [`parse_fixed_rounded`] and the `parse_rounded` methods round away
//! digits below the scale; they are for totals a venue computed in floating point, such as a candle
//! volume, and for nothing that is matched or settled.
//!
//! ```
//! use niscoa_types::{notional, Price, Qty, Rounding};
//!
//! let price = Price::parse("43782.5")?;
//! let qty = Qty::parse("7e-8")?; // exponent form, as Bitfinex sends small amounts
//! assert_eq!(qty.raw(), 7);
//! assert_eq!(notional(price, qty, Rounding::Up).to_string(), "0.00306478");
//! assert!(Price::parse("0.123456789").is_err()); // nine decimals: refused, never rounded
//! # Ok::<(), niscoa_types::FixedError>(())
//! ```
//!
//! # Market data
//!
//! Module [`md`] holds what a feed produces and a book, a paper engine and a web client consume:
//! [`md::L3Order`], [`md::L3Delta`], [`md::BookMeta`], [`md::Trade`], [`md::Ticker`], [`md::Candle`],
//! [`md::FeedState`] and the stream type [`md::MarketEvent`]. Its documentation fixes their JSON.
//!
//! # Wire formats
//!
//! With a human-readable serde format (JSON, JavaScript objects) numbers, [`OrderId`] and [`TsNanos`]
//! are decimal strings, and enums are lower-case words (`"buy"`, `"gtc"`, `"1h"`). With a binary
//! format (postcard) numbers are their raw integers and enums their variant index. Neither is the
//! canonical encoding used for signatures and hashes; that lives in `niscoa-crypto`.
//!
//! The two tagged enums in [`md`] are the exception: they are for self-describing formats only.
//!
//! Module [`wire`] lends the same rules to plain `u64` fields of other crates: decimal text for a
//! sequence number or id, and a JSON number no larger than 2^53 - 1 for a count or a time.
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::arithmetic_side_effects)]

mod fixed;
mod ids;
mod market;
pub mod md;
pub mod wire;

pub use fixed::{
    Amount, DECIMALS, FixedError, Notional, Price, Qty, Rounding, SCALE, notional, parse_fixed,
    parse_fixed_rounded,
};
pub use ids::{AssetId, AssetIdError, MarketId, MarketIdError, OrderId, ParseU64Error, TsNanos};
pub use market::{OrderKind, ParseEnumError, Side, Tif, Timeframe};

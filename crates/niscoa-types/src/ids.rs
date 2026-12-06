//! Identifiers: order ids, timestamps, asset ids and market ids.

use core::borrow::Borrow;
use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Serde for a validated `String` newtype: a plain string on the wire, validated when read.
macro_rules! validated_string_serde {
    ($name:ident) => {
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                Self::try_from(text).map_err(serde::de::Error::custom)
            }
        }
    };
}

/// Text that is not an unsigned 64-bit integer in canonical decimal form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
#[error("expected an unsigned 64-bit integer in plain decimal digits")]
pub struct ParseU64Error;

/// Digits only, no sign, no leading zeros: each number has exactly one accepted spelling.
pub(crate) fn parse_canonical_u64(text: &str) -> Result<u64, ParseU64Error> {
    let canonical = match text.as_bytes() {
        [] => false,
        [b'0'] => true,
        [b'0', ..] => false,
        digits => digits.iter().all(u8::is_ascii_digit),
    };
    if !canonical {
        return Err(ParseU64Error);
    }
    text.parse().map_err(|_| ParseU64Error)
}

/// An order identifier, unique within one book.
///
/// Its text form (and its JSON form) is the decimal number as a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OrderId(pub u64);

impl fmt::Display for OrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl FromStr for OrderId {
    type Err = ParseU64Error;

    fn from_str(text: &str) -> Result<Self, ParseU64Error> {
        parse_canonical_u64(text).map(Self)
    }
}

crate::wire::text_or_raw_serde!(OrderId(u64), expecting = "an order id as a decimal string");

/// A point in time as nanoseconds since the Unix epoch. Cores never read a clock; time is an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TsNanos(pub u64);

impl TsNanos {
    const NANOS_PER_MILLI: u64 = 1_000_000;

    /// From milliseconds since the Unix epoch. Saturates at the largest representable instant
    /// (year 2554) instead of wrapping.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis.saturating_mul(Self::NANOS_PER_MILLI))
    }

    /// Whole milliseconds since the Unix epoch, truncating the sub-millisecond part.
    #[must_use]
    pub const fn as_millis(self) -> u64 {
        self.0 / Self::NANOS_PER_MILLI
    }
}

impl fmt::Display for TsNanos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl FromStr for TsNanos {
    type Err = ParseU64Error;

    fn from_str(text: &str) -> Result<Self, ParseU64Error> {
        parse_canonical_u64(text).map(Self)
    }
}

crate::wire::text_or_raw_serde!(
    TsNanos(u64),
    expecting = "nanoseconds since the Unix epoch as a decimal string"
);

/// Why a string is not an [`AssetId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum AssetIdError {
    /// The string is empty.
    #[error("asset id is empty")]
    Empty,
    /// More than [`AssetId::MAX_LEN`] characters.
    #[error("asset id is longer than 16 characters")]
    TooLong,
    /// A character outside `A-Z` and `0-9`.
    #[error("asset id may only contain A-Z and 0-9")]
    InvalidChar,
}

fn validate_asset(text: &str) -> Result<(), AssetIdError> {
    if text.is_empty() {
        return Err(AssetIdError::Empty);
    }
    if !text.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        return Err(AssetIdError::InvalidChar);
    }
    // All bytes are ASCII here, so bytes and characters are the same count.
    if text.len() > AssetId::MAX_LEN {
        return Err(AssetIdError::TooLong);
    }
    Ok(())
}

/// An asset ticker: 1 to 16 characters of `A-Z` and `0-9`, for example `BTC` or `USD`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AssetId(String);

impl AssetId {
    /// Longest accepted id, in characters.
    pub const MAX_LEN: usize = 16;

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for AssetId {
    type Err = AssetIdError;

    fn from_str(text: &str) -> Result<Self, AssetIdError> {
        validate_asset(text).map(|()| Self(text.to_owned()))
    }
}

impl TryFrom<&str> for AssetId {
    type Error = AssetIdError;

    fn try_from(text: &str) -> Result<Self, AssetIdError> {
        text.parse()
    }
}

impl TryFrom<String> for AssetId {
    type Error = AssetIdError;

    fn try_from(text: String) -> Result<Self, AssetIdError> {
        validate_asset(&text).map(|()| Self(text))
    }
}

impl From<AssetId> for String {
    fn from(id: AssetId) -> Self {
        id.0
    }
}

impl fmt::Display for AssetId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl AsRef<str> for AssetId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Lets maps keyed by `AssetId` be queried with a plain `&str`.
impl Borrow<str> for AssetId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

validated_string_serde!(AssetId);

/// Why a string is not a [`MarketId`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum MarketIdError {
    /// There is no `-` between a base and a quote asset.
    #[error("market id must be written BASE-QUOTE")]
    MissingSeparator,
    /// The part before the first `-` is not an asset id.
    #[error("invalid base asset: {0}")]
    Base(AssetIdError),
    /// The part after the first `-` is not an asset id.
    #[error("invalid quote asset: {0}")]
    Quote(AssetIdError),
    /// Base and quote are the same asset.
    #[error("a market needs two different assets")]
    SameAsset,
}

fn validate_market(text: &str) -> Result<(), MarketIdError> {
    let (base, quote) = text.split_once('-').ok_or(MarketIdError::MissingSeparator)?;
    validate_asset(base).map_err(MarketIdError::Base)?;
    validate_asset(quote).map_err(MarketIdError::Quote)?;
    if base == quote {
        return Err(MarketIdError::SameAsset);
    }
    Ok(())
}

/// A market: two different asset ids written `BASE-QUOTE`, for example `BTC-USD`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MarketId(String);

impl MarketId {
    /// The market trading `base` against `quote`.
    ///
    /// # Errors
    ///
    /// [`MarketIdError::SameAsset`] when both sides are the same asset.
    pub fn new(base: &AssetId, quote: &AssetId) -> Result<Self, MarketIdError> {
        if base == quote {
            return Err(MarketIdError::SameAsset);
        }
        Ok(Self(format!("{base}-{quote}")))
    }

    /// The id as text, `BASE-QUOTE`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The base asset ticker: what is bought and sold.
    #[must_use]
    pub fn base(&self) -> &str {
        self.parts().0
    }

    /// The quote asset ticker: what prices are expressed in.
    #[must_use]
    pub fn quote(&self) -> &str {
        self.parts().1
    }

    /// The base asset as an owned [`AssetId`].
    #[must_use]
    pub fn base_asset(&self) -> AssetId {
        AssetId(self.base().to_owned())
    }

    /// The quote asset as an owned [`AssetId`].
    #[must_use]
    pub fn quote_asset(&self) -> AssetId {
        AssetId(self.quote().to_owned())
    }

    fn parts(&self) -> (&str, &str) {
        // Every constructor validates, so the separator is always present.
        self.0.split_once('-').unwrap_or((&self.0, ""))
    }
}

impl FromStr for MarketId {
    type Err = MarketIdError;

    fn from_str(text: &str) -> Result<Self, MarketIdError> {
        validate_market(text).map(|()| Self(text.to_owned()))
    }
}

impl TryFrom<&str> for MarketId {
    type Error = MarketIdError;

    fn try_from(text: &str) -> Result<Self, MarketIdError> {
        text.parse()
    }
}

impl TryFrom<String> for MarketId {
    type Error = MarketIdError;

    fn try_from(text: String) -> Result<Self, MarketIdError> {
        validate_market(&text).map(|()| Self(text))
    }
}

impl From<MarketId> for String {
    fn from(id: MarketId) -> Self {
        id.0
    }
}

impl fmt::Display for MarketId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&self.0)
    }
}

impl AsRef<str> for MarketId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Lets maps keyed by `MarketId` be queried with a plain `&str`.
impl Borrow<str> for MarketId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

validated_string_serde!(MarketId);

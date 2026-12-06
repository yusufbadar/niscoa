//! Serde helpers for plain `u64` fields, shared by this crate and by the crates that use its types.
//!
//! Human-readable formats (JSON, JS objects) carry numbers and ids as decimal strings, because a JSON
//! number loses digits beyond 2^53 and says nothing about scale. Binary formats (postcard) carry the
//! raw integer.
//!
//! Use one of these modules with `#[serde(with = "...")]` on a `u64` or `Option<u64>` field:
//!
//! | Module | Human-readable formats | Binary formats |
//! |---|---|---|
//! | [`u64_text`], [`option_u64_text`] | canonical decimal digits in a string, any `u64` | the raw integer |
//! | [`u64_number`], [`option_u64_number`] | a number from 0 to [`MAX_SAFE_INTEGER`]; a larger value is an error both ways | the raw integer, any `u64` |
//!
//! Give an `Option` field `#[serde(default)]` as well, so that an absent field reads as `None`.
//!
//! ```
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Frame {
//!     #[serde(with = "niscoa_types::wire::u64_text")]
//!     seq: u64,
//!     #[serde(with = "niscoa_types::wire::u64_number")]
//!     time_ms: u64,
//! }
//!
//! let frame = Frame { seq: 7, time_ms: 1_796_509_872_157 };
//! assert_eq!(serde_json::to_string(&frame).unwrap(), r#"{"seq":"7","time_ms":1796509872157}"#);
//! assert!(serde_json::from_str::<Frame>(r#"{"seq":"7","time_ms":9007199254740992}"#).is_err());
//! ```

use core::fmt;
use core::marker::PhantomData;
use core::str::FromStr;

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer, ser};

use crate::ids::{ParseU64Error, parse_canonical_u64};

struct TextVisitor<T> {
    expecting: &'static str,
    marker: PhantomData<T>,
}

impl<T> Visitor<'_> for TextVisitor<T>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.expecting)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        text.parse().map_err(E::custom)
    }
}

/// Reads a string and parses it with `FromStr`. Any other input type is an error.
pub(crate) fn deserialize_text<'de, D, T>(deserializer: D, expecting: &'static str) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr,
    T::Err: fmt::Display,
{
    deserializer.deserialize_str(TextVisitor {
        expecting,
        marker: PhantomData,
    })
}

/// Implements serde for a newtype over an integer: its `Display` / `FromStr` text in human-readable
/// formats, the raw integer otherwise.
macro_rules! text_or_raw_serde {
    ($name:ident($raw:ty), expecting = $expecting:literal) => {
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                if serializer.is_human_readable() {
                    serializer.collect_str(self)
                } else {
                    serde::Serialize::serialize(&self.0, serializer)
                }
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                if deserializer.is_human_readable() {
                    crate::wire::deserialize_text(deserializer, $expecting)
                } else {
                    <$raw as serde::Deserialize>::deserialize(deserializer).map(Self)
                }
            }
        }
    };
}

pub(crate) use text_or_raw_serde;

/// A bare `u64` that follows the id convention: canonical decimal text in human-readable formats, the
/// raw integer otherwise. It exists only to carry that serde behaviour to plain `u64` fields.
struct DecimalU64(u64);

impl fmt::Display for DecimalU64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl FromStr for DecimalU64 {
    type Err = ParseU64Error;

    fn from_str(text: &str) -> Result<Self, ParseU64Error> {
        parse_canonical_u64(text).map(Self)
    }
}

text_or_raw_serde!(
    DecimalU64(u64),
    expecting = "an unsigned integer as a decimal string"
);

/// For `#[serde(with = ...)]` on a `u64` field that may exceed 2^53: a decimal string in
/// human-readable formats, the raw integer otherwise.
///
/// The reader takes digits only, without sign and without leading zeros, and refuses a JSON number.
pub mod u64_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::DecimalU64;

    /// Writes `value` as decimal text, or as the raw integer in a binary format.
    ///
    /// # Errors
    ///
    /// Only those of the serializer.
    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        DecimalU64(*value).serialize(serializer)
    }

    /// Reads canonical decimal text, or the raw integer in a binary format.
    ///
    /// # Errors
    ///
    /// When the input is not canonical decimal text of a `u64`.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        DecimalU64::deserialize(deserializer).map(|value| value.0)
    }
}

/// [`u64_text`] for an `Option<u64>` field: `None` is `null`. Pair it with `#[serde(default)]` so
/// that an absent field reads as `None`, as it does for an ordinary `Option`.
pub mod option_u64_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::DecimalU64;

    /// Writes `null` or the value as [`u64_text`](super::u64_text) does.
    ///
    /// # Errors
    ///
    /// Only those of the serializer.
    pub fn serialize<S: Serializer>(value: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error> {
        value.map(DecimalU64).serialize(serializer)
    }

    /// Reads `null` or a value as [`u64_text`](super::u64_text) does.
    ///
    /// # Errors
    ///
    /// When a value is present and is not canonical decimal text of a `u64`.
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
        Ok(Option::<DecimalU64>::deserialize(deserializer)?.map(|value| value.0))
    }
}

/// The largest integer a JSON number carries without loss: 2^53 - 1.
pub const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// A `u64` count or time that a human-readable format carries as a number. Above
/// [`MAX_SAFE_INTEGER`] it is an error there, in both directions.
struct SafeU64(u64);

const ABOVE_SAFE: &str = "integer above 2^53 - 1";

impl Serialize for SafeU64 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() && self.0 > MAX_SAFE_INTEGER {
            return Err(ser::Error::custom(ABOVE_SAFE));
        }
        serializer.serialize_u64(self.0)
    }
}

impl<'de> Deserialize<'de> for SafeU64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let human = deserializer.is_human_readable();
        let value = u64::deserialize(deserializer)?;
        if human && value > MAX_SAFE_INTEGER {
            return Err(de::Error::custom(ABOVE_SAFE));
        }
        Ok(Self(value))
    }
}

/// For `#[serde(with = ...)]` on a `u64` count or time: a number from 0 to [`MAX_SAFE_INTEGER`] in
/// human-readable formats, the raw integer otherwise.
///
/// The writer refuses a larger value. The reader refuses a larger value, a fraction, a negative
/// value and a string.
pub mod u64_number {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::SafeU64;

    /// Writes `value` as a number.
    ///
    /// # Errors
    ///
    /// When the format is human-readable and `value` is above
    /// [`MAX_SAFE_INTEGER`](super::MAX_SAFE_INTEGER), and those of the serializer.
    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        SafeU64(*value).serialize(serializer)
    }

    /// Reads a number.
    ///
    /// # Errors
    ///
    /// When the input is not a whole number from 0 to `u64::MAX`, and in a human-readable format
    /// when it is above [`MAX_SAFE_INTEGER`](super::MAX_SAFE_INTEGER).
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        SafeU64::deserialize(deserializer).map(|value| value.0)
    }
}

/// [`u64_number`] for an `Option<u64>` field: `None` is `null`. Pair it with `#[serde(default)]` so
/// that an absent field reads as `None`.
pub mod option_u64_number {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::SafeU64;

    /// Writes `null` or the value as [`u64_number`](super::u64_number) does.
    ///
    /// # Errors
    ///
    /// As [`u64_number::serialize`](super::u64_number::serialize).
    pub fn serialize<S: Serializer>(value: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error> {
        value.map(SafeU64).serialize(serializer)
    }

    /// Reads `null` or a value as [`u64_number`](super::u64_number) does.
    ///
    /// # Errors
    ///
    /// As [`u64_number::deserialize`](super::u64_number::deserialize).
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
        Ok(Option::<SafeU64>::deserialize(deserializer)?.map(|value| value.0))
    }
}

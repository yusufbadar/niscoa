//! Serde plumbing shared by the value types.
//!
//! Human-readable formats (JSON, JS objects) carry numbers and ids as decimal strings, because a JSON
//! number loses digits beyond 2^53 and says nothing about scale. Binary formats (postcard) carry the
//! raw integer.

use core::fmt;
use core::marker::PhantomData;
use core::str::FromStr;

use serde::de::{self, Deserializer, Visitor};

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
pub(crate) mod u64_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::DecimalU64;

    pub(crate) fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        DecimalU64(*value).serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        DecimalU64::deserialize(deserializer).map(|value| value.0)
    }
}

/// [`u64_text`] for an `Option<u64>` field. Pair it with `#[serde(default)]` so that an absent field
/// reads as `None`, as it does for an ordinary `Option`.
pub(crate) mod option_u64_text {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::DecimalU64;

    pub(crate) fn serialize<S: Serializer>(value: &Option<u64>, serializer: S) -> Result<S::Ok, S::Error> {
        value.map(DecimalU64).serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
        Ok(Option::<DecimalU64>::deserialize(deserializer)?.map(|value| value.0))
    }
}

//! Serde helpers for the JSON rules of ARCHITECTURE section 3: counts and times are JSON numbers up to
//! 2^53 - 1, and 64-bit sequence numbers are decimal strings.

/// The largest integer a JSON number carries without loss.
pub(crate) const MAX_SAFE: u64 = (1 << 53) - 1;

/// A `u64` count or time: a JSON number, refused above [`MAX_SAFE`] in human-readable formats.
pub(crate) mod safe_u64 {
    use serde::{Deserialize, Deserializer, Serializer, de, ser};

    use super::MAX_SAFE;

    pub(crate) fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() && *value > MAX_SAFE {
            return Err(ser::Error::custom("integer above 2^53 - 1"));
        }
        serializer.serialize_u64(*value)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let human = deserializer.is_human_readable();
        let value = u64::deserialize(deserializer)?;
        if human && value > MAX_SAFE {
            return Err(de::Error::custom("integer above 2^53 - 1"));
        }
        Ok(value)
    }
}

/// A `u64` sequence number: canonical decimal digits in human-readable formats, the raw integer
/// otherwise.
pub(crate) mod u64_text {
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub(crate) fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.collect_str(value)
        } else {
            serializer.serialize_u64(*value)
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        if !deserializer.is_human_readable() {
            return u64::deserialize(deserializer);
        }
        let text = String::deserialize(deserializer)?;
        let canonical = match text.as_bytes() {
            [] => false,
            [b'0'] => true,
            [b'0', ..] => false,
            digits => digits.iter().all(u8::is_ascii_digit),
        };
        if !canonical {
            return Err(de::Error::custom(
                "expected an unsigned integer in decimal digits",
            ));
        }
        text.parse()
            .map_err(|_| de::Error::custom("unsigned integer out of range"))
    }
}

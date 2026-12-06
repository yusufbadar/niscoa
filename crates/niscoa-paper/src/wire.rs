//! Serde helpers for the JSON rules of ARCHITECTURE section 3: counts and times are JSON numbers up to
//! 2^53 - 1, and 64-bit sequence numbers are decimal strings.

/// The largest integer a JSON number carries without loss.
pub(crate) const MAX_SAFE: u64 = (1 << 53) - 1;

/// `count + 1`, held at [`MAX_SAFE`] so that a count kept in a snapshot always encodes.
pub(crate) fn count_up(count: u64) -> u64 {
    count.saturating_add(1).min(MAX_SAFE)
}

/// Reads a sequence of at most `capacity` items. The item after the last one allowed is skipped
/// unread and refused, so a long sequence costs no more than `capacity` items before it fails.
pub(crate) fn bounded_seq<'de, D, T>(deserializer: D, capacity: usize) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    use core::fmt;
    use core::marker::PhantomData;

    use serde::de::{self, IgnoredAny, SeqAccess, Visitor};

    struct Bounded<T> {
        capacity: usize,
        item: PhantomData<T>,
    }

    impl<'de, T: serde::Deserialize<'de>> Visitor<'de> for Bounded<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "a sequence of at most {} items", self.capacity)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let hint = seq.size_hint().unwrap_or(0).min(self.capacity);
            let mut items = Vec::with_capacity(hint);
            while items.len() < self.capacity {
                match seq.next_element()? {
                    Some(item) => items.push(item),
                    None => return Ok(items),
                }
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(de::Error::invalid_length(self.capacity.saturating_add(1), &self));
            }
            Ok(items)
        }
    }

    deserializer.deserialize_seq(Bounded {
        capacity,
        item: PhantomData,
    })
}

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

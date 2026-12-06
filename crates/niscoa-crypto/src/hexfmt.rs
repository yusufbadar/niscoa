//! Strict lower-case hex (API 1.2 "Hex strings"): two lower-case digits per byte, no prefix, no
//! separator, and exactly the length the field states.
//!
//! `hex::decode` accepts upper case, so it is not used for input. The serde helpers below are
//! shared with the `proto` module.

use core::fmt;

/// Lower-case hex of `bytes`.
pub(crate) fn encode(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

/// Writes lower-case hex of `bytes` to a formatter without allocating.
pub(crate) fn write(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    for b in bytes {
        write!(f, "{b:02x}")?;
    }
    Ok(())
}

fn digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => c.checked_sub(b'0'),
        b'a'..=b'f' => c.checked_sub(b'a').and_then(|v| v.checked_add(10)),
        _ => None,
    }
}

/// Decodes `text` into `out`. Fails unless `text` is exactly `2 * out.len()` lower-case digits.
pub(crate) fn decode_into(text: &str, out: &mut [u8]) -> bool {
    let bytes = text.as_bytes();
    if Some(bytes.len()) != out.len().checked_mul(2) {
        return false;
    }
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return false;
    }
    for (o, [hi, lo]) in out.iter_mut().zip(pairs) {
        match (digit(*hi), digit(*lo)) {
            (Some(h), Some(l)) => *o = (h << 4) | l,
            _ => return false,
        }
    }
    true
}

/// Decodes `text` as exactly `len` bytes. The length is checked before anything is allocated.
pub(crate) fn decode_exact(text: &str, len: usize) -> Option<Vec<u8>> {
    if Some(text.len()) != len.checked_mul(2) {
        return None;
    }
    let mut out = vec![0u8; len];
    decode_into(text, &mut out).then_some(out)
}

/// Decodes `text` as any whole number of bytes, at most `max`.
pub(crate) fn decode_max(text: &str, max: usize) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || text.len() / 2 > max {
        return None;
    }
    decode_exact(text, text.len() / 2)
}

/// A serde visitor that reads one string and hands it to a parser.
pub(crate) struct StrVisitor<F> {
    pub(crate) expecting: &'static str,
    pub(crate) parse: F,
}

impl<'de, T, F> serde::de::Visitor<'de> for StrVisitor<F>
where
    F: FnOnce(&str) -> Option<T>,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.expecting)
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<T, E> {
        (self.parse)(v).ok_or_else(|| E::invalid_value(serde::de::Unexpected::Str(v), &self.expecting))
    }
}

/// `#[serde(with = "crate::hexfmt::array")]` for a `[u8; N]` field: lower-case hex of exactly `N`
/// bytes.
#[allow(dead_code)] // used by the protocol objects of the encoding slice
pub(crate) mod array {
    use serde::{Deserializer, Serializer};

    use super::StrVisitor;

    pub(crate) fn serialize<S: Serializer, const N: usize>(v: &[u8; N], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode(v))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>, const N: usize>(d: D) -> Result<[u8; N], D::Error> {
        d.deserialize_str(StrVisitor {
            expecting: "a lower-case hex string of the stated length",
            parse: |text: &str| {
                let mut out = [0u8; N];
                super::decode_into(text, &mut out).then_some(out)
            },
        })
    }
}

/// `#[serde(with = "crate::hexfmt::bytes")]` for a `Vec<u8>` field: lower-case hex of any whole
/// number of bytes. The caller's NCE encoding enforces the maximum.
#[allow(dead_code)] // used by the protocol objects of the encoding slice
pub(crate) mod bytes {
    use serde::{Deserializer, Serializer};

    use super::StrVisitor;

    pub(crate) fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::encode(v))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        d.deserialize_str(StrVisitor {
            expecting: "a lower-case hex string",
            parse: |text: &str| super::decode_max(text, usize::MAX / 2),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let bytes = [0x00, 0x01, 0x7f, 0x80, 0xab, 0xff];
        let text = encode(&bytes);
        assert_eq!(text, "00017f80abff");
        assert_eq!(decode_exact(&text, 6), Some(bytes.to_vec()));
    }

    #[test]
    fn strict() {
        assert_eq!(decode_exact("AB", 1), None, "upper case");
        assert_eq!(decode_exact("aB", 1), None, "mixed case");
        assert_eq!(decode_exact("0x00", 1), None, "prefix");
        assert_eq!(decode_exact("0", 1), None, "odd length");
        assert_eq!(decode_exact("0000", 1), None, "too long");
        assert_eq!(decode_exact("00", 2), None, "too short");
        assert_eq!(decode_exact("g0", 1), None, "not a digit");
        assert_eq!(decode_exact(" 0", 1), None, "space");
        assert_eq!(decode_exact("é", 1), None, "non-ASCII");
        assert_eq!(decode_exact("", 0), Some(vec![]));
        assert_eq!(decode_max("abc", 4), None);
        assert_eq!(decode_max("aabbcc", 2), None);
        assert_eq!(decode_max("aabb", 2), Some(vec![0xaa, 0xbb]));
    }
}

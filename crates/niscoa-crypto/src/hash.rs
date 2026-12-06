//! SHA3-256, SHA-512, the 32-byte hash type and constant-time comparison.

use core::fmt;
use core::str::FromStr;

use sha2::Sha512;
use sha3::{Digest, Sha3_256};
use subtle::ConstantTimeEq;

use crate::hexfmt;
use crate::nce::{Canonical, Decoder, Encoder, NceError};

/// Hash tag of the recovery commitment (PROTOCOL 5, 7.6).
pub(crate) const TAG_RECOVERY: &[u8] = b"NISCOA-REC-V1";
/// Hash tag of the address commitment (PROTOCOL 5, 7.6).
pub(crate) const TAG_ADDRESS: &[u8] = b"NISCOA-ADDR-V1";

/// 32 bytes: a hash, an id or a commitment.
///
/// Display and FromStr use 64 lower-case hex digits. FromStr and serde refuse upper case, a prefix
/// and any other length (API 1.2). NCE is the 32 raw bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Hash32(pub [u8; 32]);

impl Hash32 {
    /// The 32 bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Hash32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        hexfmt::write(f, &self.0)
    }
}

impl fmt::Debug for Hash32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hash32(")?;
        hexfmt::write(f, &self.0)?;
        f.write_str(")")
    }
}

/// The text is not 64 lower-case hex digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("expected 64 lower-case hex digits")]
pub struct ParseHash32Error;

impl FromStr for Hash32 {
    type Err = ParseHash32Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut out = [0u8; 32];
        if hexfmt::decode_into(s, &mut out) {
            Ok(Self(out))
        } else {
            Err(ParseHash32Error)
        }
    }
}

impl serde::Serialize for Hash32 {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&hexfmt::encode(&self.0))
    }
}

impl<'de> serde::Deserialize<'de> for Hash32 {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(hexfmt::StrVisitor {
            expecting: "64 lower-case hex digits",
            parse: |text: &str| text.parse().ok(),
        })
    }
}

impl Canonical for Hash32 {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.raw(&self.0);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.raw::<32>().map(Self)
    }
}

/// SHA3-256 of the concatenation of `parts`.
pub fn sha3_256(parts: &[&[u8]]) -> Hash32 {
    let mut h = Sha3_256::new();
    for part in parts {
        h.update(part);
    }
    Hash32(h.finalize().into())
}

/// SHA-512 of the concatenation of `parts`.
pub fn sha512(parts: &[&[u8]]) -> [u8; 64] {
    let mut h = Sha512::new();
    for part in parts {
        h.update(part);
    }
    h.finalize().into()
}

/// Compares two byte strings in time that does not depend on their contents.
///
/// Strings of different lengths are unequal at once: the length is not secret.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn known_digests() {
        // Values recomputed with Python 3.9 hashlib on 2026-12-06. SHA-512("abc") is also the
        // message of RFC 8032 section 7.1, TEST SHA(abc).
        assert_eq!(
            sha3_256(&[]).to_string(),
            "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
        );
        assert_eq!(
            sha3_256(&[b"a", b"bc"]).to_string(),
            "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
        );
        assert_eq!(
            hexfmt::encode(&sha512(&[b"ab", b"c"])),
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
    }

    #[test]
    fn hash32_text() {
        let h = Hash32([0xab; 32]);
        let text = h.to_string();
        assert_eq!(text.len(), 64);
        assert_eq!(text.parse::<Hash32>(), Ok(h));
        assert!(text.to_uppercase().parse::<Hash32>().is_err());
        assert!(format!("0x{text}").parse::<Hash32>().is_err());
        assert!(text[..62].parse::<Hash32>().is_err());
    }

    #[test]
    fn constant_time_eq() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn tags_are_prefix_free() {
        assert!(!TAG_ADDRESS.starts_with(TAG_RECOVERY));
        assert!(!TAG_RECOVERY.starts_with(TAG_ADDRESS));
    }
}

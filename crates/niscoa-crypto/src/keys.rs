//! The six public key and signature types of suite S1 (PROTOCOL 2, 3.4, 4).
//!
//! Each holds exactly its bytes. `from_bytes` checks the length only. Types above 64 bytes live on
//! the heap. Signatures have no `Hash` or `Ord`: signature bytes are not identifiers (PROTOCOL 3.5).

use core::fmt;

use crate::CryptoError;
use crate::ed25519::decode_point_strict;
use crate::hexfmt;
use crate::nce::{Canonical, Decoder, Encoder, NceError};

/// Writes `Name(first 4 bytes..last 4 bytes, N bytes)`.
fn debug_short(f: &mut fmt::Formatter<'_>, name: &str, bytes: &[u8]) -> fmt::Result {
    f.write_str(name)?;
    f.write_str("(")?;
    if let (Some(head), Some(tail)) = (bytes.first_chunk::<4>(), bytes.last_chunk::<4>()) {
        hexfmt::write(f, head)?;
        f.write_str("..")?;
        hexfmt::write(f, tail)?;
        f.write_str(", ")?;
    }
    write!(f, "{} bytes)", bytes.len())
}

/// Debug, serde as lower-case hex of exactly `LEN` bytes, and NCE as `[LEN]`.
macro_rules! common_impls {
    ($name:ident) => {
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                debug_short(f, stringify!($name), self.as_bytes())
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&hexfmt::encode(self.as_bytes()))
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                d.deserialize_str(hexfmt::StrVisitor {
                    expecting: concat!("lower-case hex of a ", stringify!($name)),
                    parse: |text: &str| {
                        hexfmt::decode_exact(text, Self::LEN).and_then(|v| Self::from_bytes(&v).ok())
                    },
                })
            }
        }

        impl Canonical for $name {
            fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
                enc.raw(self.as_bytes());
                Ok(())
            }

            fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
                let bytes = dec.raw_vec(Self::LEN)?;
                Self::from_bytes(&bytes).map_err(|_| NceError::UnexpectedEnd)
            }
        }
    };
}

/// A type of exactly `$len` bytes held in a `Box<[u8; $len]>`.
macro_rules! boxed_bytes {
    ($(#[$attr:meta])* $name:ident, $len:literal) => {
        $(#[$attr])*
        #[derive(Clone, PartialEq, Eq)]
        pub struct $name(Box<[u8; $len]>);

        impl $name {
            /// The exact length in bytes.
            pub const LEN: usize = $len;

            /// Copies `bytes`. Checks the length only.
            ///
            /// # Errors
            ///
            /// [`CryptoError::InvalidLength`] unless `bytes` is exactly [`Self::LEN`] long.
            pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
                if bytes.len() != Self::LEN {
                    return Err(CryptoError::InvalidLength);
                }
                // A boxed slice becomes a boxed array in place: the bytes never sit on the stack.
                Box::<[u8]>::from(bytes)
                    .try_into()
                    .map(Self)
                    .map_err(|_| CryptoError::InvalidLength)
            }

            /// Takes a boxed array that already has the right length.
            #[allow(dead_code)] // not every type is built from an array
            pub(crate) fn from_box(bytes: Box<[u8; $len]>) -> Self {
                Self(bytes)
            }

            /// The bytes.
            pub fn as_bytes(&self) -> &[u8] {
                self.0.as_slice()
            }
        }

        common_impls!($name);
    };
}

boxed_bytes!(
    /// An account public key: ML-DSA-87 public key (2592 bytes), then Ed25519 public key (32).
    #[derive(Hash)]
    AccountPublicKey,
    2624
);
boxed_bytes!(
    /// An account signature: ML-DSA-87 signature (4627 bytes), then Ed25519 signature (64).
    AccountSignature,
    4691
);
boxed_bytes!(
    /// A session public key: ML-DSA-65 public key (1952 bytes), then Ed25519 public key (32).
    #[derive(Hash)]
    SessionPublicKey,
    1984
);
boxed_bytes!(
    /// A session signature: ML-DSA-65 signature (3309 bytes), then Ed25519 signature (64).
    SessionSignature,
    3373
);
boxed_bytes!(
    /// An SLH-DSA-SHA2-256s signature.
    RecoverySignature,
    29792
);

/// An SLH-DSA-SHA2-256s public key: `PK.seed || PK.root`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RecoveryPublicKey([u8; 64]);

impl RecoveryPublicKey {
    /// The exact length in bytes.
    pub const LEN: usize = 64;

    /// Copies `bytes`. Checks the length only.
    ///
    /// # Errors
    ///
    /// [`CryptoError::InvalidLength`] unless `bytes` is exactly 64 bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        <[u8; 64]>::try_from(bytes)
            .map(Self)
            .map_err(|_| CryptoError::InvalidLength)
    }

    /// Takes the 64 bytes.
    pub(crate) const fn from_array(bytes: [u8; 64]) -> Self {
        Self(bytes)
    }

    /// The bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

common_impls!(RecoveryPublicKey);

/// True when the last 32 bytes decode under RFC 8032 5.1.3 and are not of small order.
fn ed25519_part_well_formed(public_key: &[u8]) -> bool {
    public_key
        .last_chunk::<32>()
        .is_some_and(|ed| decode_point_strict(ed).is_some())
}

impl AccountPublicKey {
    /// PROTOCOL 3.4: the Ed25519 part decodes canonically and does not have small order. Any
    /// bytes are accepted for the ML-DSA part.
    pub fn is_well_formed(&self) -> bool {
        ed25519_part_well_formed(self.as_bytes())
    }
}

impl SessionPublicKey {
    /// PROTOCOL 3.4: the Ed25519 part decodes canonically and does not have small order. Any
    /// bytes are accepted for the ML-DSA part.
    pub fn is_well_formed(&self) -> bool {
        ed25519_part_well_formed(self.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce;

    #[test]
    fn lengths_are_checked() {
        assert_eq!(
            AccountPublicKey::from_bytes(&[0; 2623]).err(),
            Some(CryptoError::InvalidLength)
        );
        assert_eq!(
            AccountPublicKey::from_bytes(&[0; 2625]).err(),
            Some(CryptoError::InvalidLength)
        );
        assert!(AccountPublicKey::from_bytes(&[0; 2624]).is_ok());
        assert!(AccountSignature::from_bytes(&[0; 4691]).is_ok());
        assert!(SessionPublicKey::from_bytes(&[0; 1984]).is_ok());
        assert!(SessionSignature::from_bytes(&[0; 3373]).is_ok());
        assert!(RecoveryPublicKey::from_bytes(&[0; 64]).is_ok());
        assert!(RecoverySignature::from_bytes(&[0; 29792]).is_ok());
        assert!(RecoveryPublicKey::from_bytes(&[0; 63]).is_err());
        assert!(RecoverySignature::from_bytes(&[0; 29791]).is_err());
        assert!(SessionSignature::from_bytes(&[]).is_err());
    }

    #[test]
    fn hex_serde_is_exact() {
        let pk = RecoveryPublicKey::from_bytes(&[0xab; 64]).unwrap();
        let json = serde_json::to_string(&pk).unwrap();
        assert_eq!(json, format!("\"{}\"", "ab".repeat(64)));
        assert_eq!(serde_json::from_str::<RecoveryPublicKey>(&json).unwrap(), pk);
        assert!(serde_json::from_str::<RecoveryPublicKey>(&json.to_uppercase()).is_err());
        assert!(serde_json::from_str::<RecoveryPublicKey>(&format!("\"{}\"", "ab".repeat(63))).is_err());
        assert!(serde_json::from_str::<RecoveryPublicKey>("[1,2]").is_err());

        let sig = SessionSignature::from_bytes(&[0x01; 3373]).unwrap();
        let json = serde_json::to_string(&sig).unwrap();
        assert_eq!(serde_json::from_str::<SessionSignature>(&json).unwrap(), sig);
    }

    #[test]
    fn nce_is_the_raw_bytes() {
        let pk = AccountPublicKey::from_bytes(&[0x5a; 2624]).unwrap();
        let bytes = nce::to_bytes(&pk).unwrap();
        assert_eq!(bytes, vec![0x5a; 2624]);
        assert_eq!(nce::from_bytes::<AccountPublicKey>(&bytes).unwrap(), pk);
        assert_eq!(
            nce::from_bytes::<AccountPublicKey>(&bytes[1..]),
            Err(NceError::UnexpectedEnd)
        );
        let mut long = bytes.clone();
        long.push(0);
        assert_eq!(
            nce::from_bytes::<AccountPublicKey>(&long),
            Err(NceError::TrailingBytes)
        );
    }

    #[test]
    fn debug_is_short() {
        let pk = AccountPublicKey::from_bytes(&[0x11; 2624]).unwrap();
        assert_eq!(
            format!("{pk:?}"),
            "AccountPublicKey(11111111..11111111, 2624 bytes)"
        );
    }
}

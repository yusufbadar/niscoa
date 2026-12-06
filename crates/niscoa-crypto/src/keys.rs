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
            // The macro builds all five key and signature types. `from_box` is unused for the
            // three signature types, which come from `from_bytes`.
            #[allow(dead_code)]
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

/// Bytes of one polynomial of `t1`: 256 coefficients of 10 bits.
const T1_POLY_BYTES: usize = 320;
/// Bytes of `rho` before `t1`.
const RHO_BYTES: usize = 32;

/// PROTOCOL 3.4 for a composite key of `k` polynomials: the Ed25519 part (the last 32 bytes) decodes
/// canonically and has order L, and the ML-DSA part (the rest) is not degenerate.
fn composite_part_well_formed(public_key: &[u8], k: usize) -> bool {
    public_key
        .split_last_chunk::<32>()
        .is_some_and(|(ml_dsa, ed)| decode_point_strict(ed).is_some() && !mldsa_part_degenerate(ml_dsa, k))
}

/// True when some polynomial of `t1` has every coefficient equal to 0 or 1023, with `t1` read as
/// FIPS 204 pkDecode (Algorithm 23) reads it: `rho` is the first 32 bytes, then `k` polynomials of
/// 320 bytes, each 256 coefficients of 10 bits, least significant bit first.
///
/// Because 1023 * 2^13 = q - 1, a key whose whole `t1` has this form accepts `z = 0` and `h = 0`
/// for any message (FIPS 204 Algorithm 8). Honest key generation gives one such polynomial with
/// probability about 2^-2560, and a zero-filled or 0xFF-filled key buffer gives exactly this key.
fn mldsa_part_degenerate(mldsa_pk: &[u8], k: usize) -> bool {
    mldsa_pk
        .get(RHO_BYTES..)
        .unwrap_or_default()
        .as_chunks::<T1_POLY_BYTES>()
        .0
        .iter()
        .take(k)
        .any(|polynomial| {
            // Five bytes hold four coefficients.
            polynomial.as_chunks::<5>().0.iter().all(|group| {
                let mut word = [0u8; 8];
                for (w, b) in word.iter_mut().zip(group) {
                    *w = *b;
                }
                let bits = u64::from_le_bytes(word);
                [0u32, 10, 20, 30].into_iter().all(|shift| {
                    let coefficient = bits.checked_shr(shift).unwrap_or_default() & 0x3ff;
                    coefficient == 0 || coefficient == 0x3ff
                })
            })
        })
}

impl AccountPublicKey {
    /// PROTOCOL 3.4: the Ed25519 part decodes canonically and has order L (NIST SP 800-186
    /// Appendix D.1.3.2), and no polynomial of the ML-DSA-87 `t1` has only coefficients 0 and 1023.
    pub fn is_well_formed(&self) -> bool {
        composite_part_well_formed(self.as_bytes(), 8)
    }
}

impl SessionPublicKey {
    /// PROTOCOL 3.4: the Ed25519 part decodes canonically and has order L (NIST SP 800-186
    /// Appendix D.1.3.2), and no polynomial of the ML-DSA-65 `t1` has only coefficients 0 and 1023.
    pub fn is_well_formed(&self) -> bool {
        composite_part_well_formed(self.as_bytes(), 6)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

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

    /// A well-formed account key and session key from fixed seeds.
    fn honest_keys() -> (Vec<u8>, Vec<u8>) {
        let account = crate::AccountSecret::from_seed(&[0x5c; 64]).public_key();
        let session = crate::SessionSecret::from_seed(&[0x5d; 64]).public_key();
        (account.as_bytes().to_vec(), session.as_bytes().to_vec())
    }

    fn account_ok(bytes: &[u8]) -> bool {
        AccountPublicKey::from_bytes(bytes).unwrap().is_well_formed()
    }

    fn session_ok(bytes: &[u8]) -> bool {
        SessionPublicKey::from_bytes(bytes).unwrap().is_well_formed()
    }

    /// Polynomial `i` of `t1` (FIPS 204 Algorithm 23): bytes `32 + 320 i` to `32 + 320 (i + 1)`.
    fn polynomial(key: &mut [u8], i: usize) -> &mut [u8] {
        &mut key[32 + 320 * i..32 + 320 * (i + 1)]
    }

    #[test]
    fn honest_keys_are_well_formed() {
        let (account, session) = honest_keys();
        assert!(account_ok(&account));
        assert!(session_ok(&session));
    }

    #[test]
    fn a_filled_ml_dsa_part_is_refused() {
        // 1023 * 2^13 = q - 1, so a t1 of only 0 and 1023 accepts z = 0 and h = 0 for any message.
        let (account, session) = honest_keys();
        for fill in [0x00u8, 0xff] {
            let mut a = account.clone();
            a[..2592].fill(fill);
            assert!(!account_ok(&a), "account part filled with {fill:#04x}");
            let mut s = session.clone();
            s[..1952].fill(fill);
            assert!(!session_ok(&s), "session part filled with {fill:#04x}");
        }
    }

    #[test]
    fn one_polynomial_of_0_and_1023_is_refused() {
        let (account, session) = honest_keys();
        // Coefficients 0, 1023, 0, 1023 in 10 bits each, least significant bit first: 00 fc 0f c0 ff.
        let alternating = [0x00u8, 0xfc, 0x0f, 0xc0, 0xff];
        for i in [0, 7] {
            let mut a = account.clone();
            for chunk in polynomial(&mut a, i).as_chunks_mut::<5>().0 {
                chunk.copy_from_slice(&alternating);
            }
            assert!(!account_ok(&a), "account polynomial {i}");
        }
        for i in [0, 5] {
            let mut s = session.clone();
            polynomial(&mut s, i).fill(0);
            assert!(!session_ok(&s), "session polynomial {i} zeroed");
            let mut s = session.clone();
            polynomial(&mut s, i).fill(0xff);
            assert!(!session_ok(&s), "session polynomial {i} of 1023");
        }
        // rho is not part of t1: filling it changes nothing.
        let mut a = account.clone();
        a[..32].fill(0);
        assert!(account_ok(&a));
        // One coefficient that is neither 0 nor 1023 saves the polynomial.
        let mut a = account;
        polynomial(&mut a, 3).fill(0);
        a[32 + 320 * 3 + 100] = 0x01;
        assert!(account_ok(&a));
    }

    #[test]
    fn pseudo_random_ml_dsa_parts_are_accepted() {
        let (mut account, mut session) = honest_keys();
        for (i, b) in account[..2592].iter_mut().enumerate() {
            *b = crate::sha512(&[&i.to_be_bytes()])[0];
        }
        for (i, b) in session[..1952].iter_mut().enumerate() {
            *b = crate::sha512(&[&i.to_be_bytes()])[1];
        }
        assert!(account_ok(&account));
        assert!(session_ok(&session));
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

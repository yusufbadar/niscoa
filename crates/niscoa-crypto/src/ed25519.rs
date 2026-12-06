//! Strict Ed25519 (PROTOCOL 3.3), built on curve25519-dalek.
//!
//! `ed25519_dalek::VerifyingKey::from_bytes` and `CompressedEdwardsY::decompress` reduce a y
//! coordinate that is not below 2^255 - 19, so neither is used to decode `A` or `R`.

use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
use curve25519_dalek::scalar::Scalar;

use crate::sha512;

/// Decodes `bytes` under RFC 8032 section 5.1.3 and refuses a point of small order.
pub(crate) fn decode_point_strict(bytes: &[u8; 32]) -> Option<EdwardsPoint> {
    CompressedEdwardsY(*bytes)
        .decompress_rfc8032()
        .filter(|point| !point.is_small_order())
}

/// Verifies a pure Ed25519 signature under the strict rules of PROTOCOL 3.3.
///
/// `A` and `R` decode canonically and do not have small order, `S` is below the group order `L`,
/// and the cofactorless equation `[S]B = R + [k]A` holds with `k = SHA-512(R || A || M) mod L`.
/// Every input is public, so the check runs in variable time.
pub fn ed25519_verify_strict(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let (Some(r_bytes), Some(s_bytes)) = (signature.first_chunk::<32>(), signature.last_chunk::<32>()) else {
        return false;
    };
    let Some(a) = decode_point_strict(public_key) else {
        return false;
    };
    if decode_point_strict(r_bytes).is_none() {
        return false;
    }
    let Some(s) = Option::<Scalar>::from(Scalar::from_canonical_bytes(*s_bytes)) else {
        return false;
    };
    let k = Scalar::from_bytes_mod_order_wide(&sha512(&[r_bytes, public_key, message]));
    // Point negation is group arithmetic. It cannot overflow.
    #[allow(clippy::arithmetic_side_effects)]
    let minus_a = -a;
    let r_check = EdwardsPoint::vartime_double_scalar_mul_basepoint(&k, &minus_a, &s).compress();
    r_check.0 == *r_bytes
}

/// Ed25519 signing for the composite signers and the tests. Pure Ed25519 (RFC 8032 5.1.6).
pub(crate) mod sign {
    use ed25519_dalek::{Signer, SigningKey};

    /// The public key of `seed`.
    pub(crate) fn public_key(seed: &[u8; 32]) -> [u8; 32] {
        SigningKey::from_bytes(seed).verifying_key().to_bytes()
    }

    /// Signs `message` with `seed`. The expanded key is wiped when it drops.
    pub(crate) fn sign(seed: &[u8; 32], message: &[u8]) -> [u8; 64] {
        SigningKey::from_bytes(seed).sign(message).to_bytes()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;

    #[test]
    fn non_canonical_y_is_refused_but_lax_decoder_accepts_it() {
        // y = 2^255 - 16 = p + 3, sign bit 0 (PROTOCOL 13, key/well-formed).
        let mut enc = [0xffu8; 32];
        enc[0] = 0xf0;
        enc[31] = 0x7f;
        let lax = CompressedEdwardsY(enc).decompress().unwrap();
        assert!(!lax.is_small_order());
        assert!(decode_point_strict(&enc).is_none());
    }

    #[test]
    fn small_order_and_identity_are_refused() {
        let mut identity = [0u8; 32];
        identity[0] = 1;
        assert!(CompressedEdwardsY(identity).decompress_rfc8032().is_some());
        assert!(decode_point_strict(&identity).is_none());
    }

    #[test]
    fn sign_then_verify() {
        let seed = [7u8; 32];
        let pk = sign::public_key(&seed);
        let sig = sign::sign(&seed, b"message");
        assert!(ed25519_verify_strict(&pk, b"message", &sig));
        assert!(!ed25519_verify_strict(&pk, b"messagf", &sig));
    }

    #[test]
    fn s_plus_l_is_refused() {
        // L = 2^252 + 27742317777372353535851937790883648493, little endian.
        const L: [u8; 32] = [
            0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
        ];
        let seed = [9u8; 32];
        let pk = sign::public_key(&seed);
        let mut sig = sign::sign(&seed, b"m");
        let mut carry = 0u16;
        for i in 0..32 {
            let v = u16::from(sig[32 + i]) + u16::from(L[i]) + carry;
            sig[32 + i] = (v & 0xff) as u8;
            carry = v >> 8;
        }
        assert_eq!(carry, 0, "S + L fits in 256 bits because S < L < 2^253");
        assert!(!ed25519_verify_strict(&pk, b"m", &sig));
    }
}

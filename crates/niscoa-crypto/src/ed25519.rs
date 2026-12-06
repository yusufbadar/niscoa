//! Strict Ed25519 (PROTOCOL 3.3), built on curve25519-dalek.
//!
//! `ed25519_dalek::VerifyingKey::from_bytes` and `CompressedEdwardsY::decompress` reduce a y
//! coordinate that is not below 2^255 - 19, so neither is used to decode `A` or `R`.
//!
//! `A` and `R` must decode canonically and have order L. Honest RFC 8032 keys and signatures are
//! multiples of `B`, so this refuses nothing honest. It refuses small-order and mixed-order points,
//! so every implementation that follows PROTOCOL 3.3 reaches the same result for every signature,
//! whichever of the two equations of RFC 8032 section 5.1.7 it checks. ed25519-speccheck case 3 is
//! the case where verifiers disagree today.
//!
//! Cost, measured on Apple arm64 in a release build: a verification took about 36 µs with the
//! small-order check and takes about 90 µs with the order check on `A` and on `R`. Each order check
//! is one scalar multiplication by L, about 27 µs.

use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
use curve25519_dalek::scalar::Scalar;

use crate::sha512;

/// Decodes `bytes` canonically (RFC 8032 section 5.1.3) and refuses any point that does not have
/// order L: the identity, the other small-order points and every mixed-order point. This is the full
/// public-key validation of NIST SP 800-186 Appendix D.1.3.2.
pub(crate) fn decode_point_strict(bytes: &[u8; 32]) -> Option<EdwardsPoint> {
    CompressedEdwardsY(*bytes).decompress_nist_full()
}

/// Verifies a pure Ed25519 signature under the strict rules of PROTOCOL 3.3.
///
/// `A` and `R` decode canonically and have order L, `S` is below L, and the cofactorless equation
/// `[S]B = R + [k]A` holds with `k = SHA-512(R || A || M) mod L`. With `A` and `R` of order L the
/// cofactored equation accepts exactly the same signatures. Every input is public, so the check
/// runs in variable time.
pub fn ed25519_verify_strict(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let (Some(r_bytes), Some(s_bytes)) = (signature.first_chunk::<32>(), signature.last_chunk::<32>()) else {
        return false;
    };
    let Some(a) = decode_point_strict(public_key) else {
        return false;
    };
    // With `A` of order L, `[S]B - [k]A` is the identity or has order L, so the equation alone
    // refuses every `R` with a torsion part except the identity. The identity is the `R` this check
    // decides: RFC 8032 accepts `R = 01 00..00` with `S = k a mod L`, PROTOCOL 3.3 refuses it
    // (ed25519/strict). A verifier that drops this check must still refuse an `R` of small order.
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
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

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

    use curve25519_dalek::constants::EIGHT_TORSION;
    use curve25519_dalek::traits::IsIdentity;

    /// A key `a`, its prime-order point `[a]B`, and a nonce `r` for hand-made signatures.
    fn key_and_nonce() -> (Scalar, EdwardsPoint, Scalar) {
        let a = Scalar::from_bytes_mod_order_wide(&sha512(&[b"mixed-order key"]));
        let r = Scalar::from_bytes_mod_order_wide(&sha512(&[b"mixed-order nonce"]));
        (a, EdwardsPoint::mul_base(&a), r)
    }

    /// `k = SHA-512(R || A || M) mod L`.
    fn challenge(r: &[u8; 32], a: &[u8; 32], message: &[u8]) -> Scalar {
        Scalar::from_bytes_mod_order_wide(&sha512(&[r, a, message]))
    }

    fn signature(r: &[u8; 32], s: &Scalar) -> [u8; 64] {
        let mut sig = [0u8; 64];
        sig[..32].copy_from_slice(r);
        sig[32..].copy_from_slice(s.as_bytes());
        sig
    }

    /// The cofactorless equation `[S]B = R + [k]A`, with `R` and `A` decoded under RFC 8032 only.
    fn cofactorless_holds(a: &[u8; 32], message: &[u8], sig: &[u8; 64]) -> bool {
        let r: [u8; 32] = sig[..32].try_into().unwrap();
        let s = Scalar::from_canonical_bytes(sig[32..].try_into().unwrap()).unwrap();
        let point_a = CompressedEdwardsY(*a).decompress_rfc8032().unwrap();
        let point_r = CompressedEdwardsY(r).decompress_rfc8032().unwrap();
        EdwardsPoint::mul_base(&s) == point_r + challenge(&r, a, message) * point_a
    }

    /// The cofactored equation `[8][S]B = [8]R + [8][k]A`.
    fn cofactored_holds(a: &[u8; 32], message: &[u8], sig: &[u8; 64]) -> bool {
        let r: [u8; 32] = sig[..32].try_into().unwrap();
        let s = Scalar::from_canonical_bytes(sig[32..].try_into().unwrap()).unwrap();
        let point_a = CompressedEdwardsY(*a).decompress_rfc8032().unwrap();
        let point_r = CompressedEdwardsY(r).decompress_rfc8032().unwrap();
        EdwardsPoint::mul_base(&s).mul_by_cofactor()
            == (point_r + challenge(&r, a, message) * point_a).mul_by_cofactor()
    }

    /// `A = [a]B + T` with `T` of order 8, which is neither small order nor torsion-free.
    fn mixed_order_key() -> (Scalar, [u8; 32], Scalar) {
        let (a, a0, r) = key_and_nonce();
        let mixed = (a0 + EIGHT_TORSION[1]).compress().0;
        let point = CompressedEdwardsY(mixed).decompress_rfc8032().unwrap();
        assert!(!point.is_small_order() && !point.is_torsion_free());
        (a, mixed, r)
    }

    /// Signs as an honest signer would, with the secret scalar `a` and the mixed public key.
    fn sign_for_mixed_key(a: &Scalar, mixed: &[u8; 32], r: &Scalar, message: &[u8]) -> [u8; 64] {
        let big_r = EdwardsPoint::mul_base(r).compress().0;
        let k = challenge(&big_r, mixed, message);
        signature(&big_r, &(r + k * a))
    }

    #[test]
    fn mixed_order_a_is_refused_when_the_cofactorless_equation_holds() {
        // [k]T is the identity when k is a multiple of 8, which one message in eight gives.
        let (a, mixed, r) = mixed_order_key();
        let (message, sig) = (0u32..256)
            .map(|i| i.to_be_bytes())
            .map(|m| (m, sign_for_mixed_key(&a, &mixed, &r, &m)))
            .find(|(m, sig)| cofactorless_holds(&mixed, m, sig))
            .unwrap();
        assert!(!ed25519_verify_strict(&mixed, &message, &sig));
    }

    #[test]
    fn mixed_order_a_is_refused_when_only_the_cofactored_equation_holds() {
        let (a, mixed, r) = mixed_order_key();
        let (message, sig) = (0u32..256)
            .map(|i| i.to_be_bytes())
            .map(|m| (m, sign_for_mixed_key(&a, &mixed, &r, &m)))
            .find(|(m, sig)| !cofactorless_holds(&mixed, m, sig))
            .unwrap();
        assert!(cofactored_holds(&mixed, &message, &sig));
        assert!(!ed25519_verify_strict(&mixed, &message, &sig));
    }

    #[test]
    fn mixed_order_r_is_refused() {
        // R = [r]B + T, S = r + k * a: the cofactored equation holds, the cofactorless one cannot.
        let (a, a0, r) = key_and_nonce();
        let public = a0.compress().0;
        let mixed_r = (EdwardsPoint::mul_base(&r) + EIGHT_TORSION[1]).compress().0;
        let k = challenge(&mixed_r, &public, b"m");
        let sig = signature(&mixed_r, &(r + k * a));
        assert!(cofactored_holds(&public, b"m", &sig));
        assert!(!cofactorless_holds(&public, b"m", &sig));
        assert!(decode_point_strict(&mixed_r).is_none());
        assert!(!ed25519_verify_strict(&public, b"m", &sig));
    }

    #[test]
    fn identity_r_is_refused_when_the_cofactorless_equation_holds() {
        // An honest key, R the identity and S = k a mod L: [S]B = [k]A = R + [k]A. RFC 8032 decodes
        // R (section 5.1.3) and the equation holds (section 5.1.7), so an RFC 8032 verifier accepts.
        // Only the order check on R refuses it. The vector ed25519/strict holds the same case.
        let a = Scalar::from_bytes_mod_order_wide(&sha512(&[b"niscoa ed25519/strict identity R key"]));
        let public = EdwardsPoint::mul_base(&a).compress().0;
        let mut identity = [0u8; 32];
        identity[0] = 1;
        let message = b"identity R";
        let sig = signature(&identity, &(challenge(&identity, &public, message) * a));
        assert!(
            CompressedEdwardsY(identity)
                .decompress_rfc8032()
                .is_some_and(|r| r.is_identity())
        );
        assert!(cofactorless_holds(&public, message, &sig));
        assert!(cofactored_holds(&public, message, &sig));
        assert!(decode_point_strict(&public).is_some());
        assert!(!ed25519_verify_strict(&public, message, &sig));
        // Any other message under the same R and S fails the equation, as it should.
        assert!(!cofactorless_holds(&public, b"identity S", &sig));
    }

    #[test]
    fn the_identity_as_a_would_accept_any_message() {
        // With A the identity, R = [r]B and S = r satisfy [S]B = R + [k]A for every message.
        let (_, _, r) = key_and_nonce();
        let mut identity = [0u8; 32];
        identity[0] = 1;
        let big_r = EdwardsPoint::mul_base(&r).compress().0;
        let sig = signature(&big_r, &r);
        assert!(cofactorless_holds(&identity, b"any message", &sig));
        assert!(!ed25519_verify_strict(&identity, b"any message", &sig));
        assert!(CompressedEdwardsY(identity).decompress_nist_full().is_none());
    }

    #[test]
    fn decoding_is_full_public_key_validation() {
        // NIST SP 800-186 D.1.3.2: canonical, not the identity, in the prime-order subgroup.
        let (_, a0, _) = key_and_nonce();
        let honest = a0.compress().0;
        assert_eq!(decode_point_strict(&honest), Some(a0));
        for t in EIGHT_TORSION {
            let enc = (a0 + t).compress().0;
            assert_eq!(decode_point_strict(&enc).is_some(), t.is_identity());
            assert!(decode_point_strict(&t.compress().0).is_none());
        }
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

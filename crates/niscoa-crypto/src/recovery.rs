//! The recovery key: SLH-DSA-SHA2-256s, pure, hedged, ctx `niscoa/recover/v1` (PROTOCOL 4, 5).
//!
//! The parameter set stays in this file. slh-dsa's `SigningKey` derives `Debug` and would print
//! `SK.seed` and `SK.prf`, so it is never formatted, and it is dropped (and wiped) at once.

use slh_dsa::{Sha2_256s, Signature, SigningKey, VerifyingKey};

use crate::ctx::RECOVER_CTX;
use crate::entropy::draw;
use crate::hash::TAG_RECOVERY;
use crate::keys::{RecoveryPublicKey, RecoverySignature};
use crate::{CryptoError, Entropy, Hash32, sha3_256};

/// `SHA3-256("NISCOA-REC-V1" || recovery_pk)` (PROTOCOL 5).
pub fn recovery_commit(recovery_pk: &RecoveryPublicKey) -> Hash32 {
    sha3_256(&[TAG_RECOVERY, recovery_pk.as_bytes()])
}

/// `slh_keygen_internal(SK.seed, SK.prf, PK.seed)` (FIPS 205 Algorithm 18).
///
/// The library panics on a slice of the wrong length. The arguments are fixed arrays, so that
/// cannot happen.
fn signing_key(parts: &[[u8; 32]; 3]) -> SigningKey<Sha2_256s> {
    let [sk_seed, sk_prf, pk_seed] = parts;
    SigningKey::<Sha2_256s>::slh_keygen_internal(sk_seed, sk_prf, pk_seed)
}

/// The public key `PK.seed || PK.root` of a 96-byte recovery seed.
pub(crate) fn public_key(parts: &[[u8; 32]; 3]) -> RecoveryPublicKey {
    crate::scrub::scrubbed::<{ crate::scrub::RECOVERY_FROM_SEED }, _>(|| {
        let sk = signing_key(parts);
        let vk: &VerifyingKey<Sha2_256s> = sk.as_ref();
        let mut out = [0u8; 64];
        for (o, b) in out.iter_mut().zip(vk.to_bytes().iter()) {
            *o = *b;
        }
        RecoveryPublicKey::from_array(out)
    })
}

/// Verifies a recovery signature over `message` with ctx `niscoa/recover/v1`.
pub(crate) fn verify(public_key: &RecoveryPublicKey, message: &[u8], signature: &[u8]) -> bool {
    let Ok(vk) = VerifyingKey::<Sha2_256s>::try_from(public_key.as_bytes()) else {
        return false;
    };
    let Ok(sig) = Signature::<Sha2_256s>::try_from(signature) else {
        return false;
    };
    vk.try_verify_with_context(message, RECOVER_CTX, &sig).is_ok()
}

/// Signs `message` with ctx `niscoa/recover/v1` (FIPS 205 Algorithm 22, hedged).
///
/// Draws `addrnd` first. Any entropy failure is [`CryptoError::Entropy`]. `opt_rand` is always
/// `Some`: `None` would be the deterministic variant. The signature is verified against
/// `public_key` before it is returned.
pub(crate) fn sign(
    parts: &[[u8; 32]; 3],
    public_key: &RecoveryPublicKey,
    message: &[u8],
    rng: &mut dyn Entropy,
) -> Result<RecoverySignature, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::RECOVERY_SIGN }, _>(|| {
        let addrnd = draw::<32>(rng)?;
        let sk = signing_key(parts);
        let sig = sk
            .try_sign_with_context(message, RECOVER_CTX, Some(addrnd.as_slice()))
            .map_err(|_| CryptoError::SelfCheckFailed)?;
        drop(sk);
        let sig = RecoverySignature::from_bytes(&sig.to_vec()).map_err(|_| CryptoError::SelfCheckFailed)?;
        if verify(public_key, message, sig.as_bytes()) {
            Ok(sig)
        } else {
            Err(CryptoError::SelfCheckFailed)
        }
    })
}

impl RecoveryPublicKey {
    /// Verifies a recovery signature over the NCE bytes of a `TxBody` (PROTOCOL 4).
    pub(crate) fn verify_tx_body(&self, nce_body: &[u8], signature: &RecoverySignature) -> bool {
        verify(self, nce_body, signature.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::entropy::testing::{Counter, Failing, FailingOther};

    const PARTS: [[u8; 32]; 3] = [[1; 32], [2; 32], [3; 32]];

    #[test]
    fn sign_verify_and_ctx() {
        let pk = public_key(&PARTS);
        assert_eq!(&pk.as_bytes()[..32], &[3u8; 32], "PK.seed comes first");
        let sig = sign(&PARTS, &pk, b"body", &mut Counter::new(b"r")).unwrap();
        assert!(pk.verify_tx_body(b"body", &sig));
        assert!(!pk.verify_tx_body(b"bodx", &sig));
        // The same signature checked with another ctx fails.
        let vk = VerifyingKey::<Sha2_256s>::try_from(pk.as_bytes()).unwrap();
        let s = Signature::<Sha2_256s>::try_from(sig.as_bytes()).unwrap();
        assert!(vk.try_verify_with_context(b"body", b"", &s).is_err());
        assert!(
            vk.try_verify_with_context(b"body", b"niscoa/recover/v2", &s)
                .is_err()
        );
        assert!(!verify(&pk, b"body", &sig.as_bytes()[1..]));
    }

    #[test]
    fn failing_entropy_signs_nothing() {
        let pk = public_key(&PARTS);
        assert_eq!(
            sign(&PARTS, &pk, b"m", &mut Failing).err(),
            Some(CryptoError::Entropy)
        );
        assert_eq!(
            sign(&PARTS, &pk, b"m", &mut FailingOther).err(),
            Some(CryptoError::Entropy)
        );
    }

    #[test]
    fn a_wrong_public_key_fails_the_self_check() {
        let other = public_key(&[[1; 32], [2; 32], [4; 32]]);
        assert_eq!(
            sign(&PARTS, &other, b"m", &mut Counter::new(b"r")).err(),
            Some(CryptoError::SelfCheckFailed)
        );
    }
}

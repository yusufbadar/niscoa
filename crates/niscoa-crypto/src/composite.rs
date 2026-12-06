//! The RFC 10073 combiner with Ed25519 (PROTOCOL 3).
//!
//! `M' = PREFIX || label || len(ctx) || ctx || SHA-512(M)`. ML-DSA signs `M'` with the label as its
//! context string (FIPS 204 Algorithm 2, hedged). Ed25519 signs `M'` (pure). A signature is valid
//! only when both halves verify, the Ed25519 half under the strict rules of PROTOCOL 3.3.
//!
//! The parameter-set generics stay in this file. Every public function is non-generic.

use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, MlDsa44, MlDsa65, MlDsa87, MlDsaParams,
    Signature, VerifyingKey,
};

use crate::ctx::{AccountCtx, LABEL_ACCOUNT, LABEL_SESSION, PREFIX, SessionCtx};
use crate::ed25519::{self, ed25519_verify_strict};
use crate::entropy::{OneShot, draw};
use crate::keys::{AccountPublicKey, AccountSignature, SessionPublicKey, SessionSignature};
use crate::{CryptoError, Entropy, sha512};

/// The ML-DSA parameter set of a composite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MlDsaSet {
    /// ML-DSA-44 (RFC 10073 test vector only).
    MlDsa44,
    /// ML-DSA-65 (session key).
    MlDsa65,
    /// ML-DSA-87 (account key).
    MlDsa87,
}

/// Length of the Ed25519 public key half.
const ED_PK: usize = 32;
/// Length of the Ed25519 signature half.
const ED_SIG: usize = 64;

/// Builds `M'`. `None` when the label or ctx is longer than 255 bytes (FIPS 204 refuses such a
/// context string, and `len(ctx)` is one byte).
pub(crate) fn message_representative(label: &[u8], ctx: &[u8], message: &[u8]) -> Option<Vec<u8>> {
    if label.len() > 255 {
        return None;
    }
    let ctx_len = u8::try_from(ctx.len()).ok()?;
    let digest = sha512(&[message]);
    let mut out = Vec::with_capacity(
        PREFIX
            .len()
            .checked_add(label.len())?
            .checked_add(1)?
            .checked_add(ctx.len())?
            .checked_add(digest.len())?,
    );
    out.extend_from_slice(PREFIX);
    out.extend_from_slice(label);
    out.push(ctx_len);
    out.extend_from_slice(ctx);
    out.extend_from_slice(&digest);
    Some(out)
}

/// The Label of RFC 10073 for ML-DSA-44 with Ed25519.
const LABEL_RFC_MLDSA44: &[u8] = b"COMPSIG-MLDSA44-Ed25519-SHA512";
/// The Label of RFC 10073 for ML-DSA-65 with Ed25519.
const LABEL_RFC_MLDSA65: &[u8] = b"COMPSIG-MLDSA65-Ed25519-SHA512";

/// Verifies `signature` over `message` under `public_key`, with RFC 10073 `label` and `ctx`.
///
/// It accepts four (label, set) pairs only (PROTOCOL 3.2):
/// - the account label with ML-DSA-87 and a `ctx` that is an account row of the registry,
/// - the session label with ML-DSA-65 and a `ctx` that is a session row of the registry,
/// - `COMPSIG-MLDSA44-Ed25519-SHA512` with ML-DSA-44 and any `ctx` of 0 to 255 bytes,
/// - `COMPSIG-MLDSA65-Ed25519-SHA512` with ML-DSA-65 and any `ctx` of 0 to 255 bytes.
///
/// Every other input returns false, even with a valid signature. RFC 10073 section 2.2 fixes one
/// Label for each composite algorithm, so the label is never a runtime choice. The two RFC pairs
/// exist for the RFC 10073 test vectors. Lengths must be exact for `set`: ML-DSA-44 1312 + 32 and
/// 2420 + 64, ML-DSA-65 1952 + 32 and 3309 + 64, ML-DSA-87 2592 + 32 and 4627 + 64.
///
/// Ledger, node and wallet code use the typed verifiers instead. A CI check keeps this function
/// out of those crates.
///
/// Never panics. Returns false for any malformed input.
pub fn composite_verify(
    set: MlDsaSet,
    label: &[u8],
    ctx: &[u8],
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> bool {
    let listed = match set {
        MlDsaSet::MlDsa44 => label == LABEL_RFC_MLDSA44,
        MlDsaSet::MlDsa65 => {
            (label == LABEL_SESSION && SessionCtx::from_bytes(ctx).is_some()) || label == LABEL_RFC_MLDSA65
        }
        MlDsaSet::MlDsa87 => label == LABEL_ACCOUNT && AccountCtx::from_bytes(ctx).is_some(),
    };
    if !listed {
        return false;
    }
    match set {
        MlDsaSet::MlDsa44 => verify::<MlDsa44>(label, ctx, public_key, message, signature),
        MlDsaSet::MlDsa65 => verify::<MlDsa65>(label, ctx, public_key, message, signature),
        MlDsaSet::MlDsa87 => verify::<MlDsa87>(label, ctx, public_key, message, signature),
    }
}

/// PROTOCOL 3.3 steps 1 to 6 for one parameter set.
fn verify<P: MlDsaParams>(
    label: &[u8],
    ctx: &[u8],
    public_key: &[u8],
    message: &[u8],
    signature: &[u8],
) -> bool {
    // Steps 1 and 2: exact lengths, split at fixed offsets. The ML-DSA conversions check the rest.
    let Some((ml_pk, ed_pk)) = public_key.split_last_chunk::<ED_PK>() else {
        return false;
    };
    let Some((ml_sig, ed_sig)) = signature.split_last_chunk::<ED_SIG>() else {
        return false;
    };
    let Ok(ml_pk) = <&EncodedVerifyingKey<P>>::try_from(ml_pk) else {
        return false;
    };
    let Ok(ml_sig) = <&EncodedSignature<P>>::try_from(ml_sig) else {
        return false;
    };
    // Step 3.
    let Some(m_prime) = message_representative(label, ctx, message) else {
        return false;
    };
    // Step 4. `Signature::decode` refuses a malformed hint and an out-of-range `z`.
    let Some(ml_sig) = Signature::<P>::decode(ml_sig) else {
        return false;
    };
    if !VerifyingKey::<P>::decode(ml_pk).verify_with_context(&m_prime, label, &ml_sig) {
        return false;
    }
    // Step 5.
    ed25519_verify_strict(ed_pk, &m_prime, ed_sig)
}

/// The composite public key of `(xi, ed_seed)` as `N` bytes.
///
/// `N` is the ML-DSA public key length of `P` plus 32. The tests check every pair this crate uses.
fn public_key<P: MlDsaParams, const N: usize>(xi: &[u8; 32], ed_seed: &[u8; 32]) -> Box<[u8; N]> {
    let ml_pk = ExpandedSigningKey::<P>::from_seed(xi.into())
        .verifying_key()
        .encode();
    let ed_pk = ed25519::sign::public_key(ed_seed);
    let mut out = Box::new([0u8; N]);
    for (o, b) in out.iter_mut().zip(ml_pk.iter().chain(ed_pk.iter())) {
        *o = *b;
    }
    out
}

/// Signs `message` under `label` and `ctx` with the composite secret `(xi, ed_seed)`.
///
/// Draws `rnd` first. Any entropy failure is [`CryptoError::Entropy`] and nothing is signed.
/// The result is verified against `public_key` before it is returned
/// ([`CryptoError::SelfCheckFailed`] otherwise).
fn sign<P: MlDsaParams>(
    xi: &[u8; 32],
    ed_seed: &[u8; 32],
    public_key: &[u8],
    label: &[u8],
    ctx: &[u8],
    message: &[u8],
    rng: &mut dyn Entropy,
) -> Result<Vec<u8>, CryptoError> {
    // The account and session signers both end here. The larger size covers both.
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_SIGN }, _>(|| {
        let rnd = draw::<32>(rng)?;
        let m_prime = message_representative(label, ctx, message).ok_or(CryptoError::SelfCheckFailed)?;
        let ml_sig = ExpandedSigningKey::<P>::from_seed(xi.into())
            .sign_randomized(&m_prime, label, &mut OneShot::new(&rnd))
            .map_err(|_| CryptoError::SelfCheckFailed)?
            .encode();
        let ed_sig = ed25519::sign::sign(ed_seed, &m_prime);
        let mut out = Vec::with_capacity(ml_sig.len().saturating_add(ED_SIG));
        out.extend_from_slice(&ml_sig);
        out.extend_from_slice(&ed_sig);
        if verify::<P>(label, ctx, public_key, message, &out) {
            Ok(out)
        } else {
            Err(CryptoError::SelfCheckFailed)
        }
    })
}

/// The account public key of a 64-byte composite seed.
pub(crate) fn account_public_key(xi: &[u8; 32], ed_seed: &[u8; 32]) -> AccountPublicKey {
    AccountPublicKey::from_box(public_key::<MlDsa87, 2624>(xi, ed_seed))
}

/// The session public key of a 64-byte composite seed.
pub(crate) fn session_public_key(xi: &[u8; 32], ed_seed: &[u8; 32]) -> SessionPublicKey {
    SessionPublicKey::from_box(public_key::<MlDsa65, 1984>(xi, ed_seed))
}

/// Signs with an account key under a registry row.
pub(crate) fn account_sign(
    xi: &[u8; 32],
    ed_seed: &[u8; 32],
    public_key: &AccountPublicKey,
    ctx: AccountCtx,
    message: &[u8],
    rng: &mut dyn Entropy,
) -> Result<AccountSignature, CryptoError> {
    let sig = sign::<MlDsa87>(
        xi,
        ed_seed,
        public_key.as_bytes(),
        LABEL_ACCOUNT,
        ctx.bytes(),
        message,
        rng,
    )?;
    AccountSignature::from_bytes(&sig).map_err(|_| CryptoError::SelfCheckFailed)
}

/// Signs with a session key under a registry row.
pub(crate) fn session_sign(
    xi: &[u8; 32],
    ed_seed: &[u8; 32],
    public_key: &SessionPublicKey,
    ctx: SessionCtx,
    message: &[u8],
    rng: &mut dyn Entropy,
) -> Result<SessionSignature, CryptoError> {
    let sig = sign::<MlDsa65>(
        xi,
        ed_seed,
        public_key.as_bytes(),
        LABEL_SESSION,
        ctx.bytes(),
        message,
        rng,
    )?;
    SessionSignature::from_bytes(&sig).map_err(|_| CryptoError::SelfCheckFailed)
}

impl AccountPublicKey {
    /// Verifies an account signature under a registry row (PROTOCOL 3.3).
    pub(crate) fn verify(&self, ctx: AccountCtx, message: &[u8], signature: &AccountSignature) -> bool {
        verify::<MlDsa87>(
            LABEL_ACCOUNT,
            ctx.bytes(),
            self.as_bytes(),
            message,
            signature.as_bytes(),
        )
    }
}

impl SessionPublicKey {
    /// Verifies a session signature under a registry row (PROTOCOL 3.3).
    pub(crate) fn verify(&self, ctx: SessionCtx, message: &[u8], signature: &SessionSignature) -> bool {
        verify::<MlDsa65>(
            LABEL_SESSION,
            ctx.bytes(),
            self.as_bytes(),
            message,
            signature.as_bytes(),
        )
    }
}

/// Generic signing for unit tests only (RFC 10073 labels and ML-DSA-44). Never compiled into the
/// library.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// The public key of `set` for a 64-byte seed.
    pub(crate) fn public_key_of(set: MlDsaSet, xi: &[u8; 32], ed_seed: &[u8; 32]) -> Vec<u8> {
        match set {
            MlDsaSet::MlDsa44 => public_key::<MlDsa44, 1344>(xi, ed_seed).to_vec(),
            MlDsaSet::MlDsa65 => public_key::<MlDsa65, 1984>(xi, ed_seed).to_vec(),
            MlDsaSet::MlDsa87 => public_key::<MlDsa87, 2624>(xi, ed_seed).to_vec(),
        }
    }

    /// Verifies under any label and ctx, without the closed list of [`composite_verify`].
    pub(crate) fn verify_raw(
        set: MlDsaSet,
        label: &[u8],
        ctx: &[u8],
        public_key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> bool {
        match set {
            MlDsaSet::MlDsa44 => verify::<MlDsa44>(label, ctx, public_key, message, signature),
            MlDsaSet::MlDsa65 => verify::<MlDsa65>(label, ctx, public_key, message, signature),
            MlDsaSet::MlDsa87 => verify::<MlDsa87>(label, ctx, public_key, message, signature),
        }
    }

    /// Signs any message under any label and ctx.
    pub(crate) fn sign_raw(
        set: MlDsaSet,
        xi: &[u8; 32],
        ed_seed: &[u8; 32],
        label: &[u8],
        ctx: &[u8],
        message: &[u8],
        rng: &mut dyn Entropy,
    ) -> Result<Vec<u8>, CryptoError> {
        let pk = public_key_of(set, xi, ed_seed);
        match set {
            MlDsaSet::MlDsa44 => sign::<MlDsa44>(xi, ed_seed, &pk, label, ctx, message, rng),
            MlDsaSet::MlDsa65 => sign::<MlDsa65>(xi, ed_seed, &pk, label, ctx, message, rng),
            MlDsaSet::MlDsa87 => sign::<MlDsa87>(xi, ed_seed, &pk, label, ctx, message, rng),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

    use super::testing::{public_key_of, sign_raw};
    use super::*;
    use crate::entropy::testing::{Counter, Failing, FailingOther};

    fn sizes<P: MlDsaParams>() -> (usize, usize) {
        (
            EncodedVerifyingKey::<P>::default().len(),
            EncodedSignature::<P>::default().len(),
        )
    }

    #[test]
    fn library_sizes_match_protocol_2() {
        assert_eq!(sizes::<MlDsa44>(), (1312, 2420));
        assert_eq!(sizes::<MlDsa65>(), (1952, 3309));
        assert_eq!(sizes::<MlDsa87>(), (2592, 4627));
        assert_eq!(AccountPublicKey::LEN, 2592 + ED_PK);
        assert_eq!(AccountSignature::LEN, 4627 + ED_SIG);
        assert_eq!(SessionPublicKey::LEN, 1952 + ED_PK);
        assert_eq!(SessionSignature::LEN, 3309 + ED_SIG);
    }

    #[test]
    fn m_prime_layout() {
        let m = message_representative(LABEL_ACCOUNT, b"niscoa/tx/v1", b"abc").unwrap();
        assert_eq!(m.len(), 141);
        assert_eq!(&m[..32], PREFIX);
        assert_eq!(&m[32..64], LABEL_ACCOUNT);
        assert_eq!(m[64], 12);
        assert_eq!(&m[65..77], b"niscoa/tx/v1");
        assert_eq!(m[77..], sha512(&[b"abc"]));
        // Empty ctx, 30-byte RFC label: 127 bytes.
        assert_eq!(message_representative(&[0; 30], b"", b"").unwrap().len(), 127);
        assert!(message_representative(&[0; 255], &[0; 255], b"").is_some());
        assert!(message_representative(&[0; 256], b"", b"").is_none());
        assert!(message_representative(b"", &[0; 256], b"").is_none());
    }

    #[test]
    fn only_the_four_label_and_set_pairs_verify() {
        let xi = [1u8; 32];
        let ed = [2u8; 32];
        let rfc44: &[u8] = b"COMPSIG-MLDSA44-Ed25519-SHA512";
        let rfc65: &[u8] = b"COMPSIG-MLDSA65-Ed25519-SHA512";
        let sign = |set, label: &[u8], ctx: &[u8]| {
            let pk = public_key_of(set, &xi, &ed);
            let sig = sign_raw(set, &xi, &ed, label, ctx, b"msg", &mut Counter::new(b"t")).unwrap();
            (pk, sig)
        };
        let long_ctx = [7u8; 255];
        let pairs: [(&[u8], MlDsaSet, &[u8]); 5] = [
            (LABEL_ACCOUNT, MlDsaSet::MlDsa87, AccountCtx::Tx.bytes()),
            (LABEL_SESSION, MlDsaSet::MlDsa65, SessionCtx::Order.bytes()),
            (rfc44, MlDsaSet::MlDsa44, b""),
            (rfc65, MlDsaSet::MlDsa65, b""),
            (rfc65, MlDsaSet::MlDsa65, &long_ctx),
        ];
        for (label, set, ctx) in pairs {
            let (pk, sig) = sign(set, label, ctx);
            assert!(composite_verify(set, label, ctx, &pk, b"msg", &sig));
            assert!(!composite_verify(set, label, b"x", &pk, b"msg", &sig));
            assert!(!composite_verify(set, label, ctx, &pk, b"msh", &sig));
        }
        // A valid signature under a label outside the list.
        let outside: [&[u8]; 3] = [
            b"COMPSIG-MLDSA87-Ed25519-SHA512",
            b"NISCOA-V1-MLDSA87-Ed25519-SHA513",
            b"",
        ];
        for set in [MlDsaSet::MlDsa44, MlDsaSet::MlDsa65, MlDsaSet::MlDsa87] {
            for label in outside {
                let (pk, sig) = sign(set, label, b"");
                assert!(!composite_verify(set, label, b"", &pk, b"msg", &sig));
            }
        }
        // A valid signature under an RFC label or a Niscoa label with another set.
        for (label, set) in [
            (rfc44, MlDsaSet::MlDsa65),
            (rfc44, MlDsaSet::MlDsa87),
            (rfc65, MlDsaSet::MlDsa44),
            (rfc65, MlDsaSet::MlDsa87),
        ] {
            let (pk, sig) = sign(set, label, b"");
            assert!(!composite_verify(set, label, b"", &pk, b"msg", &sig));
        }
        for (label, set, ctx) in [
            (LABEL_ACCOUNT, MlDsaSet::MlDsa65, AccountCtx::Tx.bytes()),
            (LABEL_SESSION, MlDsaSet::MlDsa87, SessionCtx::Order.bytes()),
        ] {
            let (pk, sig) = sign(set, label, ctx);
            assert!(!composite_verify(set, label, ctx, &pk, b"msg", &sig));
        }
    }

    #[test]
    fn typed_rows_do_not_cross() {
        let xi = [3u8; 32];
        let ed = [4u8; 32];
        let apk = account_public_key(&xi, &ed);
        let spk = session_public_key(&xi, &ed);
        let mut rng = Counter::new(b"rows");
        for row in AccountCtx::ALL {
            let sig = account_sign(&xi, &ed, &apk, row, b"m", &mut rng).unwrap();
            for other in AccountCtx::ALL {
                assert_eq!(apk.verify(other, b"m", &sig), other == row);
                assert_eq!(
                    composite_verify(
                        MlDsaSet::MlDsa87,
                        LABEL_ACCOUNT,
                        other.bytes(),
                        apk.as_bytes(),
                        b"m",
                        sig.as_bytes()
                    ),
                    other == row
                );
            }
            for other in SessionCtx::ALL {
                assert!(!composite_verify(
                    MlDsaSet::MlDsa87,
                    LABEL_ACCOUNT,
                    other.bytes(),
                    apk.as_bytes(),
                    b"m",
                    sig.as_bytes()
                ));
            }
            assert!(!apk.verify(row, b"n", &sig));
        }
        for row in SessionCtx::ALL {
            let sig = session_sign(&xi, &ed, &spk, row, b"m", &mut rng).unwrap();
            for other in SessionCtx::ALL {
                assert_eq!(spk.verify(other, b"m", &sig), other == row);
            }
            // Under the account label (as a 65 key) the signature fails: wrong label.
            assert!(!composite_verify(
                MlDsaSet::MlDsa65,
                LABEL_ACCOUNT,
                row.bytes(),
                spk.as_bytes(),
                b"m",
                sig.as_bytes()
            ));
            for other in AccountCtx::ALL {
                assert!(!composite_verify(
                    MlDsaSet::MlDsa65,
                    LABEL_SESSION,
                    other.bytes(),
                    spk.as_bytes(),
                    b"m",
                    sig.as_bytes()
                ));
            }
        }
    }

    #[test]
    fn niscoa_labels_refuse_unlisted_ctx_even_for_a_valid_signature() {
        // A signature made outside the registry (test-only raw signer) under the account label.
        let xi = [5u8; 32];
        let ed = [6u8; 32];
        let pk = public_key_of(MlDsaSet::MlDsa87, &xi, &ed);
        for ctx in [
            &b""[..],
            b"niscoa/other/v1",
            b"niscoa/recover/v1",
            b"niscoa/order/v1",
        ] {
            let sig = sign_raw(
                MlDsaSet::MlDsa87,
                &xi,
                &ed,
                LABEL_ACCOUNT,
                ctx,
                b"m",
                &mut Counter::new(b"x"),
            )
            .unwrap();
            assert!(!composite_verify(
                MlDsaSet::MlDsa87,
                LABEL_ACCOUNT,
                ctx,
                &pk,
                b"m",
                &sig
            ));
            // The check without the registry rule accepts them, so the rule is what refuses them.
            assert!(verify::<MlDsa87>(LABEL_ACCOUNT, ctx, &pk, b"m", &sig));
        }
        // The same for the session label: ML-DSA-65 and a session row only (PROTOCOL 3.2).
        let pk65 = public_key_of(MlDsaSet::MlDsa65, &xi, &ed);
        for ctx in [&b""[..], b"niscoa/tx/v1", b"niscoa/other/v1"] {
            let sig = sign_raw(
                MlDsaSet::MlDsa65,
                &xi,
                &ed,
                LABEL_SESSION,
                ctx,
                b"m",
                &mut Counter::new(b"z"),
            )
            .unwrap();
            assert!(!composite_verify(
                MlDsaSet::MlDsa65,
                LABEL_SESSION,
                ctx,
                &pk65,
                b"m",
                &sig
            ));
            assert!(verify::<MlDsa65>(LABEL_SESSION, ctx, &pk65, b"m", &sig));
        }
        // The account label with a 65 key is refused before any verification.
        let sig65 = sign_raw(
            MlDsaSet::MlDsa65,
            &xi,
            &ed,
            LABEL_ACCOUNT,
            b"niscoa/tx/v1",
            b"m",
            &mut Counter::new(b"y"),
        )
        .unwrap();
        assert!(verify::<MlDsa65>(
            LABEL_ACCOUNT,
            b"niscoa/tx/v1",
            &pk65,
            b"m",
            &sig65
        ));
        assert!(!composite_verify(
            MlDsaSet::MlDsa65,
            LABEL_ACCOUNT,
            b"niscoa/tx/v1",
            &pk65,
            b"m",
            &sig65
        ));
    }

    #[test]
    fn failing_entropy_signs_nothing() {
        let xi = [7u8; 32];
        let ed = [8u8; 32];
        let apk = account_public_key(&xi, &ed);
        let spk = session_public_key(&xi, &ed);
        for row in AccountCtx::ALL {
            assert_eq!(
                account_sign(&xi, &ed, &apk, row, b"m", &mut Failing).err(),
                Some(CryptoError::Entropy)
            );
            assert_eq!(
                account_sign(&xi, &ed, &apk, row, b"m", &mut FailingOther).err(),
                Some(CryptoError::Entropy)
            );
        }
        for row in SessionCtx::ALL {
            assert_eq!(
                session_sign(&xi, &ed, &spk, row, b"m", &mut Failing).err(),
                Some(CryptoError::Entropy)
            );
            assert_eq!(
                session_sign(&xi, &ed, &spk, row, b"m", &mut FailingOther).err(),
                Some(CryptoError::Entropy)
            );
        }
    }

    #[test]
    fn signing_is_hedged() {
        let xi = [9u8; 32];
        let ed = [10u8; 32];
        let apk = account_public_key(&xi, &ed);
        let mut rng = Counter::new(b"hedge");
        let a = account_sign(&xi, &ed, &apk, AccountCtx::Tx, b"m", &mut rng).unwrap();
        let b = account_sign(&xi, &ed, &apk, AccountCtx::Tx, b"m", &mut rng).unwrap();
        assert_ne!(
            a.as_bytes()[..4627],
            b.as_bytes()[..4627],
            "fresh rnd per signature"
        );
        assert_eq!(
            a.as_bytes()[4627..],
            b.as_bytes()[4627..],
            "Ed25519 is deterministic"
        );
    }

    #[test]
    fn a_wrong_public_key_fails_the_self_check() {
        let xi = [11u8; 32];
        let ed = [12u8; 32];
        let other = account_public_key(&[13u8; 32], &ed);
        assert_eq!(
            account_sign(&xi, &ed, &other, AccountCtx::Tx, b"m", &mut Counter::new(b"s")).err(),
            Some(CryptoError::SelfCheckFailed)
        );
    }
}

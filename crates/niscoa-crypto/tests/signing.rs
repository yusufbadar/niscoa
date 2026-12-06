//! The typed signing and verifying functions through the public API (ARCHITECTURE 3.2, PROTOCOL 4):
//! the vector `nce/signed-tx`, the stored signatures of the primitives slice, and every signature
//! checked again in the second implementations `fips204`, `fips205` and `ed25519-dalek`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;
mod common_encoding;

use fips204::traits::{SerDes as _, Verifier as _};
use niscoa_crypto::nce::{self, NceError};
use niscoa_crypto::proto::{
    self, Payload, SignedTx, TxAuth, sign_block_header, sign_cancel, sign_grant, sign_grant_revoke,
    sign_order, sign_session_open, sign_tx, sign_tx_recovery, verify_block_header, verify_cancel,
    verify_grant, verify_grant_revoke, verify_order, verify_session_open, verify_tx,
};
use niscoa_crypto::{CryptoError, Hash32, OsEntropy};
use serde_json::{Value, json};

use common::{
    DATE, FailingEntropy, FixedEntropy, LABEL_ACCOUNT, LABEL_SESSION, OddFailingEntropy, check_vector,
    counting, hex, load_vector, m_prime, write_vector,
};
use common_encoding::*;

fn enc<T: nce::Canonical>(value: &T) -> Vec<u8> {
    nce::to_bytes(value).unwrap()
}

// ---- second implementations ----------------------------------------------------------------------

/// The ML-DSA-87 half in fips204 and the Ed25519 half in ed25519-dalek (strict), over `M'` built
/// by hand in `tests/common`.
fn account_sig_in_second_impls(pk: &[u8], ctx: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    use fips204::ml_dsa_87 as m;
    let mp = m_prime(LABEL_ACCOUNT, ctx, msg);
    let ml = m::PublicKey::try_from_bytes(pk[..m::PK_LEN].try_into().unwrap())
        .unwrap()
        .verify(&mp, sig[..m::SIG_LEN].try_into().unwrap(), LABEL_ACCOUNT);
    ml && ed25519_in_dalek(&pk[m::PK_LEN..], &mp, &sig[m::SIG_LEN..])
}

/// The same for a session key (ML-DSA-65).
fn session_sig_in_second_impls(pk: &[u8], ctx: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    use fips204::ml_dsa_65 as m;
    let mp = m_prime(LABEL_SESSION, ctx, msg);
    let ml = m::PublicKey::try_from_bytes(pk[..m::PK_LEN].try_into().unwrap())
        .unwrap()
        .verify(&mp, sig[..m::SIG_LEN].try_into().unwrap(), LABEL_SESSION);
    ml && ed25519_in_dalek(&pk[m::PK_LEN..], &mp, &sig[m::SIG_LEN..])
}

fn ed25519_in_dalek(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    let vk = ed25519_dalek::VerifyingKey::from_bytes(pk.try_into().unwrap()).unwrap();
    let sig = ed25519_dalek::Signature::from_bytes(sig.try_into().unwrap());
    vk.verify_strict(msg, &sig).is_ok()
}

/// SLH-DSA-SHA2-256s in fips205 with ctx `niscoa/recover/v1`.
fn recovery_sig_in_fips205(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    use fips205::slh_dsa_sha2_256s as m;
    use fips205::traits::{SerDes as _, Verifier as _};
    let pk = m::PublicKey::try_from_bytes(pk.try_into().unwrap()).unwrap();
    pk.verify(msg, sig.try_into().unwrap(), b"niscoa/recover/v1")
}

// ---- nce/signed-tx --------------------------------------------------------------------------------

/// The transfer of `composite/account-kat`, signed through `sign_tx` with the same `rnd` (00..1f).
fn composite_tx() -> SignedTx {
    let mut rng = FixedEntropy::new(&counting(0x00, 32));
    let tx = sign_tx(&account_secret(), kat_transfer_body(), &mut rng).unwrap();
    assert_eq!(rng.left(), 0);
    tx
}

/// The rotation of `recovery/kat`, signed through `sign_tx_recovery` with the same `addrnd`
/// (40..5f).
fn recovery_tx() -> SignedTx {
    let mut rng = FixedEntropy::new(&counting(0x40, 32));
    let tx = sign_tx_recovery(&recovery_secret(), kat_recovery_body(), &mut rng).unwrap();
    assert_eq!(rng.left(), 0);
    tx
}

fn signed_tx_vector() -> Value {
    let case = |auth: &str, tx: &SignedTx| {
        json!({
            "auth": auth,
            "json": serde_json::to_value(tx).unwrap(),
            "nce": hex(&enc(tx)),
            "txid": tx.body.txid().unwrap().to_string(),
        })
    };
    json!({
        "name": "nce/signed-tx",
        "protocol": "PROTOCOL 3.3, 4, 8.3 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "inputs": {
            "composite": "body and rnd of composite/account-kat (rnd 00..1f), signed by proto::sign_tx with the account KAT key",
            "recovery": "body and addrnd of recovery/kat (addrnd 40..5f), signed by proto::sign_tx_recovery with the recovery KAT key",
        },
        "cross_checked_with": [
            "both signatures equal the stored signatures of composite/account-kat and recovery/kat byte for byte",
            "fips204 0.5.0 ML-DSA-87 verify of the ML-DSA half and ed25519-dalek 3.0.0 verify_strict of the Ed25519 half over M' built by hand (tests/signing.rs)",
            "fips205 0.5.0 SLH-DSA-SHA2-256s verify with ctx niscoa/recover/v1 (tests/signing.rs)",
            "tests/crosscheck/encoding.py: a separate NCE encoder in Python 3 encodes each case from its JSON form to the same bytes",
            "tests/crosscheck/encoding.py: OpenSSL ML-DSA-87 and Ed25519 verify of the composite halves, OpenSSL SLH-DSA-SHA2-256s verify with context string niscoa/recover/v1",
        ],
        "cases": [case("composite", &composite_tx()), case("recovery", &recovery_tx())],
    })
}

#[test]
fn signed_tx_vector_is_frozen() {
    check_vector("nce/signed-tx", &signed_tx_vector());
}

#[test]
#[ignore = "writes tests/vectors/nce.signed-tx.json when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    write_vector("nce/signed-tx", &signed_tx_vector());
}

#[test]
fn typed_signers_reproduce_the_stored_kat_signatures() {
    assert_eq!(composite_tx(), kat_signed_transfer());
    assert_eq!(recovery_tx(), kat_signed_recovery());
    let mut rng = FixedEntropy::new(&counting(0x20, 32));
    assert_eq!(
        sign_cancel(&session_secret(), &kat_cancel(), &mut rng).unwrap(),
        session_kat_sig()
    );
}

#[test]
fn stored_kat_signatures_verify() {
    assert!(verify_tx(&kat_signed_transfer(), &account_pk()));
    assert!(verify_tx(&kat_signed_recovery(), &account_pk()));
    assert!(verify_cancel(&kat_cancel(), &session_kat_sig(), &session_pk()));
    assert!(!verify_cancel(
        &kat_cancel(),
        &session_kat_sig(),
        &session_secret_other().public_key()
    ));
}

fn session_secret_other() -> niscoa_crypto::SessionSecret {
    niscoa_crypto::SessionSecret::from_seed(&[0x99; 64])
}

#[test]
fn frozen_signed_txs_verify_here_and_in_second_implementations() {
    let v = load_vector("nce/signed-tx");
    for c in v["cases"].as_array().unwrap() {
        let tx: SignedTx = serde_json::from_value(c["json"].clone()).unwrap();
        let bytes = enc(&tx);
        assert_eq!(hex(&bytes), c["nce"]);
        assert_eq!(nce::from_bytes::<SignedTx>(&bytes).unwrap(), tx);
        assert!(verify_tx(&tx, &account_pk()));
        let body = enc(&tx.body);
        match &tx.auth {
            TxAuth::Composite { sig } => {
                assert_eq!(c["auth"], "composite");
                assert!(account_sig_in_second_impls(
                    account_pk().as_bytes(),
                    b"niscoa/tx/v1",
                    &body,
                    sig.as_bytes()
                ));
            }
            TxAuth::Recovery { recovery_pk, sig } => {
                assert_eq!(c["auth"], "recovery");
                assert_eq!(recovery_pk, &common_encoding::recovery_pk());
                assert!(recovery_sig_in_fips205(
                    recovery_pk.as_bytes(),
                    &body,
                    sig.as_bytes()
                ));
            }
        }
    }
}

// ---- every typed signer, checked in the second implementations ------------------------------------

#[test]
fn every_account_signature_verifies_in_fips204_and_dalek() {
    let key = account_secret();
    let pk = key.public_key();
    let mut rng = OsEntropy;

    let header = block_header(Hash32([0; 32]));
    let sig = sign_block_header(&key, &header, &mut rng).unwrap();
    assert!(verify_block_header(&header, &sig, &pk));
    assert!(account_sig_in_second_impls(
        pk.as_bytes(),
        b"niscoa/block/v1",
        &enc(&header),
        sig.as_bytes()
    ));
    assert!(!account_sig_in_second_impls(
        pk.as_bytes(),
        b"niscoa/tx/v1",
        &enc(&header),
        sig.as_bytes()
    ));

    let signed = sign_grant(&key, session_grant(), &mut rng).unwrap();
    assert!(verify_grant(&signed, &pk));
    assert!(account_sig_in_second_impls(
        pk.as_bytes(),
        b"niscoa/grant/v1",
        &enc(&signed.grant),
        signed.sig.as_bytes()
    ));

    for (_, revoke) in grant_revokes() {
        let sig = sign_grant_revoke(&key, &revoke, &mut rng).unwrap();
        assert!(verify_grant_revoke(&revoke, &sig, &pk));
        assert!(account_sig_in_second_impls(
            pk.as_bytes(),
            b"niscoa/grant-revoke/v1",
            &enc(&revoke),
            sig.as_bytes()
        ));
    }

    for (name, body) in tx_bodies() {
        if name == "recovery_rotate" {
            continue;
        }
        let tx = sign_tx(&key, body, &mut rng).unwrap();
        assert!(verify_tx(&tx, &pk), "{name}");
        let TxAuth::Composite { sig } = &tx.auth else {
            panic!("{name}")
        };
        assert!(
            account_sig_in_second_impls(pk.as_bytes(), b"niscoa/tx/v1", &enc(&tx.body), sig.as_bytes()),
            "{name}"
        );
    }
}

#[test]
fn every_session_signature_verifies_in_fips204_and_dalek() {
    let key = session_secret();
    let pk = key.public_key();
    let mut rng = OsEntropy;

    let open = session_open();
    let sig = sign_session_open(&key, &open, &mut rng).unwrap();
    assert!(verify_session_open(&open, &sig, &pk));
    assert!(session_sig_in_second_impls(
        pk.as_bytes(),
        b"niscoa/session-open/v1",
        &enc(&open),
        sig.as_bytes()
    ));

    for (_, intent) in order_intents() {
        let signed = sign_order(&key, intent, &mut rng).unwrap();
        assert!(verify_order(&signed, &pk));
        assert!(session_sig_in_second_impls(
            pk.as_bytes(),
            b"niscoa/order/v1",
            &enc(&signed.intent),
            signed.sig.as_bytes()
        ));
        assert!(!session_sig_in_second_impls(
            pk.as_bytes(),
            b"niscoa/cancel/v1",
            &enc(&signed.intent),
            signed.sig.as_bytes()
        ));
    }

    let cancel = kat_cancel();
    let sig = sign_cancel(&key, &cancel, &mut rng).unwrap();
    assert!(verify_cancel(&cancel, &sig, &pk));
    assert!(session_sig_in_second_impls(
        pk.as_bytes(),
        b"niscoa/cancel/v1",
        &enc(&cancel),
        sig.as_bytes()
    ));
}

// ---- refusals -----------------------------------------------------------------------------------

#[test]
fn signers_refuse_what_they_must() {
    let mut rng = OsEntropy;
    assert_eq!(
        sign_tx(&account_secret(), kat_recovery_body(), &mut rng).err(),
        Some(CryptoError::AuthNotAllowed)
    );
    for (name, body) in tx_bodies() {
        if name != "recovery_rotate" {
            assert_eq!(
                sign_tx_recovery(&recovery_secret(), body, &mut rng).err(),
                Some(CryptoError::AuthNotAllowed),
                "{name}"
            );
        }
    }
    let mut body = kat_transfer_body();
    body.version = 2;
    assert_eq!(
        sign_tx(&account_secret(), body, &mut rng).err(),
        Some(CryptoError::Nce(NceError::UnsupportedVersion))
    );
    let mut grant = session_grant();
    grant.expires_at_ms = grant.not_before_ms;
    assert_eq!(
        sign_grant(&account_secret(), grant, &mut rng).err(),
        Some(CryptoError::Nce(NceError::OutOfRange))
    );
    let mut intent = order_intents()[0].1.clone();
    intent.tif = niscoa_types::Tif::Fok;
    assert_eq!(
        sign_order(&session_secret(), intent, &mut rng).err(),
        Some(CryptoError::Nce(NceError::InvalidTag))
    );
}

#[test]
fn failing_entropy_gives_entropy() {
    for rng in [
        &mut FailingEntropy as &mut dyn niscoa_crypto::Entropy,
        &mut OddFailingEntropy,
    ] {
        assert_eq!(
            sign_tx(&account_secret(), kat_transfer_body(), rng).err(),
            Some(CryptoError::Entropy)
        );
        assert_eq!(
            sign_cancel(&session_secret(), &kat_cancel(), rng).err(),
            Some(CryptoError::Entropy)
        );
    }
    // Too few bytes: the signer does not fall back to a deterministic signature.
    let mut short = FixedEntropy::new(&[0; 31]);
    assert_eq!(
        sign_tx(&account_secret(), kat_transfer_body(), &mut short).err(),
        Some(CryptoError::Entropy)
    );
}

#[test]
fn verifiers_return_false_for_objects_that_do_not_encode() {
    let mut tx = kat_signed_transfer();
    tx.body.version = 2;
    assert!(!verify_tx(&tx, &account_pk()));
    let mut tx = kat_signed_transfer();
    if let Payload::Transfer(t) = &mut tx.body.payload {
        t.memo = "m".repeat(257);
    }
    assert!(!verify_tx(&tx, &account_pk()));
    let mut cancel = kat_cancel();
    cancel.version = 0;
    assert!(!verify_cancel(&cancel, &session_kat_sig(), &session_pk()));
}

/// A recovery-signed transaction verifies under its own recovery key, whatever account key is
/// passed (ARCHITECTURE 3.2). A changed body or a different recovery key fails.
#[test]
fn recovery_auth_uses_its_own_key() {
    let tx = kat_signed_recovery();
    let other = niscoa_crypto::AccountSecret::from_seed(&[5; 64]).public_key();
    assert!(verify_tx(&tx, &other));
    let mut moved = tx.clone();
    moved.body.nonce = 1;
    assert!(!verify_tx(&moved, &account_pk()));
    let mut wrong = tx;
    if let TxAuth::Recovery { recovery_pk, .. } = &mut wrong.auth {
        *recovery_pk = niscoa_crypto::RecoveryPublicKey::from_bytes(&[7; 64]).unwrap();
    }
    assert!(!verify_tx(&wrong, &account_pk()));
}

/// `proto` exposes exactly the signing functions of ARCHITECTURE 3.2: this list fails to compile
/// if one changes its signature.
#[test]
fn signing_api_shapes() {
    let _: fn(
        &niscoa_crypto::AccountSecret,
        proto::TxBody,
        &mut dyn niscoa_crypto::Entropy,
    ) -> Result<SignedTx, CryptoError> = sign_tx;
    let _: fn(
        &niscoa_crypto::RecoverySecret,
        proto::TxBody,
        &mut dyn niscoa_crypto::Entropy,
    ) -> Result<SignedTx, CryptoError> = sign_tx_recovery;
    let _: fn(&SignedTx, &niscoa_crypto::AccountPublicKey) -> bool = verify_tx;
    let _: fn(&proto::SignedGrant, &niscoa_crypto::AccountPublicKey) -> bool = verify_grant;
    let _: fn(&proto::SignedOrder, &niscoa_crypto::SessionPublicKey) -> bool = verify_order;
}

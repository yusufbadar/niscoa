//! The vectors of PROTOCOL 13 that hold a signature made by this crate: `composite/account-kat`,
//! `composite/session-kat`, `composite/reject`, `recovery/kat` and `recovery/reject`.
//!
//! The signers are crate-private, so these vectors are produced and checked here. Each `*_frozen`
//! test rebuilds its vector and compares it with `tests/vectors`. Each ignored `write_*` test creates
//! a missing file when `NISCOA_WRITE_VECTORS=1` and never overwrites one. The integration tests and
//! `tests/crosscheck/primitives.py` check the same files against second implementations.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "../tests/common/mod.rs"]
mod common;

use serde_json::{Value, json};

use common::{FixedEntropy, counting, data_json, hex, hex_of, kat_messages, rfc8032, unhex};

use crate::composite::message_representative;
use crate::ctx::{AccountCtx, LABEL_ACCOUNT, LABEL_SESSION, RECOVER_CTX, SessionCtx};
use crate::keys::{
    AccountPublicKey, AccountSignature, RecoveryPublicKey, RecoverySignature, SessionPublicKey,
    SessionSignature,
};
use crate::{
    AccountSecret, MlDsaSet, RecoverySecret, SessionSecret, composite_verify, recovery, recovery_commit,
};

/// One test object of an ACVP file in `tests/data`.
fn acvp_case(rel: &str, tg_id: u64, tc_id: u64) -> Value {
    let file = data_json(rel);
    let group = file["testGroups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["tgId"] == tg_id)
        .unwrap();
    group["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tcId"] == tc_id)
        .unwrap()
        .clone()
}

fn rfc8032_secret(name: &str) -> [u8; 32] {
    rfc8032::cases()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .secret_key
}

fn seed64(xi: &[u8], ed: &[u8]) -> [u8; 64] {
    let mut s = [0u8; 64];
    s[..32].copy_from_slice(xi);
    s[32..].copy_from_slice(ed);
    s
}

const CREATED: &str = common::DATE;

// ---- composite/account-kat and composite/session-kat ---------------------------------------------

struct CompositeKat {
    xi: Vec<u8>,
    ed_seed: [u8; 32],
    rnd: Vec<u8>,
    message: Vec<u8>,
    public_key: Vec<u8>,
    m_prime: Vec<u8>,
    signature: Vec<u8>,
}

fn account_kat_parts() -> CompositeKat {
    let acvp = acvp_case("acvp-mldsa/keyGen.json", 3, 51);
    let xi = hex_of(&acvp, "seed");
    let ed_seed = rfc8032_secret("TEST 1");
    let rnd = counting(0x00, 32);
    let message = kat_messages::transfer_body();
    let secret = AccountSecret::from_seed(&seed64(&xi, &ed_seed));
    let mut rng = FixedEntropy::new(&rnd);
    let sig = secret.sign(AccountCtx::Tx, &message, &mut rng).unwrap();
    assert_eq!(rng.left(), 0, "the signer draws exactly 32 bytes");
    CompositeKat {
        m_prime: message_representative(LABEL_ACCOUNT, AccountCtx::Tx.bytes(), &message).unwrap(),
        public_key: secret.public_key().as_bytes().to_vec(),
        signature: sig.as_bytes().to_vec(),
        xi,
        ed_seed,
        rnd,
        message,
    }
}

fn session_kat_parts() -> CompositeKat {
    let acvp = acvp_case("acvp-mldsa/keyGen.json", 2, 26);
    let xi = hex_of(&acvp, "seed");
    let ed_seed = rfc8032_secret("TEST 2");
    let rnd = counting(0x20, 32);
    let message = kat_messages::cancel_intent();
    let secret = SessionSecret::from_seed(&seed64(&xi, &ed_seed));
    let mut rng = FixedEntropy::new(&rnd);
    let sig = secret.sign(SessionCtx::Cancel, &message, &mut rng).unwrap();
    assert_eq!(rng.left(), 0, "the signer draws exactly 32 bytes");
    CompositeKat {
        m_prime: message_representative(LABEL_SESSION, SessionCtx::Cancel.bytes(), &message).unwrap(),
        public_key: secret.public_key().as_bytes().to_vec(),
        signature: sig.as_bytes().to_vec(),
        xi,
        ed_seed,
        rnd,
        message,
    }
}

fn composite_kat_json(name: &str, parts: &CompositeKat, ctx: &str, inputs: Value, set: &str) -> Value {
    json!({
        "name": name,
        "protocol": "PROTOCOL 3.1, 3.2, 3.3 and 13",
        "source": "niscoa-kat",
        "created": CREATED,
        "inputs": inputs,
        "cross_checked_with": [
            "ML-DSA half of public_key equals the ACVP keyGen pk; Ed25519 half equals the RFC 8032 PUBLIC KEY".to_string(),
            format!("fips204 0.5.0 {set} try_sign_with_seed(rnd, m_prime, label): byte-identical ML-DSA half (tests/differential.rs)"),
            "ed25519-dalek 3.0.0 and OpenSSL 4.1.1 Ed25519 over m_prime: byte-identical Ed25519 half".to_string(),
            format!("OpenSSL 4.1.1 {set} verify of the ML-DSA half over m_prime with context string = label"),
            "Python 3.9 hashlib.sha512 of message equals the last 64 bytes of m_prime".to_string(),
        ],
        "cases": [{
            "label": String::from_utf8(parts.m_prime[32..64].to_vec()).unwrap(),
            "ctx": ctx,
            "xi": hex(&parts.xi),
            "ed_seed": hex(&parts.ed_seed),
            "rnd": hex(&parts.rnd),
            "message": hex(&parts.message),
            "public_key": hex(&parts.public_key),
            "m_prime": hex(&parts.m_prime),
            "signature": hex(&parts.signature),
        }],
    })
}

fn account_kat() -> Value {
    composite_kat_json(
        "composite/account-kat",
        &account_kat_parts(),
        "niscoa/tx/v1",
        json!({
            "xi": "seed of ACVP ML-DSA-keyGen-FIPS204 tgId 3 (ML-DSA-87) tcId 51, tests/data/acvp-mldsa/keyGen.json",
            "ed_seed": "SECRET KEY of RFC 8032 section 7.1 TEST 1, tests/data/rfc8032/section-7.1.txt",
            "rnd": "the bytes 00 to 1f",
            "message": "NCE(TxBody) built by hand: version 1, chain_id 32 zero bytes, account 01 then 32 x 22, nonce 1, \
                        valid_until_ms 1796600000000, payload Transfer (tag 3): to 01 then 32 x 11, asset NIS, \
                        amount 100000000, memo kat",
        }),
        "ML-DSA-87",
    )
}

fn session_kat() -> Value {
    composite_kat_json(
        "composite/session-kat",
        &session_kat_parts(),
        "niscoa/cancel/v1",
        json!({
            "xi": "seed of ACVP ML-DSA-keyGen-FIPS204 tgId 2 (ML-DSA-65) tcId 26, tests/data/acvp-mldsa/keyGen.json",
            "ed_seed": "SECRET KEY of RFC 8032 section 7.1 TEST 2, tests/data/rfc8032/section-7.1.txt",
            "rnd": "the bytes 20 to 3f",
            "message": "NCE(CancelIntent) built by hand: version 1, chain_id 32 zero bytes, grant_id 32 x 33, \
                        order_id 42, issued_at_ms 1796599000000",
        }),
        "ML-DSA-65",
    )
}

#[test]
fn account_kat_frozen() {
    common::check_vector("composite/account-kat", &account_kat());
}

#[test]
fn session_kat_frozen() {
    common::check_vector("composite/session-kat", &session_kat());
}

#[test]
#[ignore = "writes tests/vectors/composite.account-kat.json when NISCOA_WRITE_VECTORS=1"]
fn write_account_kat() {
    common::write_vector("composite/account-kat", &account_kat());
}

#[test]
#[ignore = "writes tests/vectors/composite.session-kat.json when NISCOA_WRITE_VECTORS=1"]
fn write_session_kat() {
    common::write_vector("composite/session-kat", &session_kat());
}

// ---- composite/reject ---------------------------------------------------------------------------

/// A byte string described as a change to a base string, so the vector stays small.
fn mutate(base: &[u8], op: &Value) -> Vec<u8> {
    let mut out = base.to_vec();
    if let Some(n) = op.get("truncate_to") {
        out.truncate(usize::try_from(n.as_u64().unwrap()).unwrap());
    }
    if let Some(h) = op.get("append") {
        out.extend_from_slice(&unhex(h.as_str().unwrap()));
    }
    if let Some(x) = op.get("xor") {
        let i = usize::try_from(x["index"].as_u64().unwrap()).unwrap();
        out[i] ^= u8::try_from(x["mask"].as_u64().unwrap()).unwrap();
    }
    if let Some(r) = op.get("replace_from") {
        let i = usize::try_from(r["index"].as_u64().unwrap()).unwrap();
        let bytes = unhex(r["hex"].as_str().unwrap());
        out[i..i + bytes.len()].copy_from_slice(&bytes);
    }
    out
}

/// Typed parse and verify through the crate-private path: `"InvalidLength"`, or the verify result.
fn typed_account(pk: &[u8], ctx: &[u8], msg: &[u8], sig: &[u8], label: &[u8]) -> Value {
    let (Ok(pk), Ok(sig)) = (
        AccountPublicKey::from_bytes(pk),
        AccountSignature::from_bytes(sig),
    ) else {
        return json!("InvalidLength");
    };
    if label != LABEL_ACCOUNT {
        return json!("not applicable: the typed path has no label parameter");
    }
    match AccountCtx::from_bytes(ctx) {
        Some(row) => json!(pk.verify(row, msg, &sig)),
        None => json!("not applicable: ctx is not an account row"),
    }
}

/// The session twin of [`typed_account`].
fn typed_session(pk: &[u8], ctx: &[u8], msg: &[u8], sig: &[u8], label: &[u8]) -> Value {
    let (Ok(pk), Ok(sig)) = (
        SessionPublicKey::from_bytes(pk),
        SessionSignature::from_bytes(sig),
    ) else {
        return json!("InvalidLength");
    };
    if label != LABEL_SESSION {
        return json!("not applicable: the typed path has no label parameter");
    }
    match SessionCtx::from_bytes(ctx) {
        Some(row) => json!(pk.verify(row, msg, &sig)),
        None => json!("not applicable: ctx is not a session row"),
    }
}

/// A pure Ed25519 signature over `message` with `R` the identity (`01 00..00`) and `S = k a mod L`,
/// where `a` is the secret scalar of `ed_seed` (RFC 8032 section 5.1.5) and
/// `k = SHA-512(R || A || message) mod L`. Then `[S]B = [k]A = R + [k]A`, so RFC 8032 section 5.1.7
/// accepts it. PROTOCOL 3.3 refuses it, because `R` does not have order L.
fn identity_r_ed25519(ed_seed: &[u8; 32], public_key: &[u8], message: &[u8]) -> [u8; 64] {
    use curve25519_dalek::edwards::{CompressedEdwardsY, EdwardsPoint};
    use curve25519_dalek::scalar::Scalar;
    let h = crate::sha512(&[ed_seed]);
    let mut clamped: [u8; 32] = h[..32].try_into().unwrap();
    clamped[0] &= 248;
    clamped[31] &= 127;
    clamped[31] |= 64;
    let a = Scalar::from_bytes_mod_order(clamped);
    let point_a = EdwardsPoint::mul_base(&a);
    assert_eq!(point_a.compress().as_bytes()[..], public_key[..]);
    let mut r = [0u8; 32];
    r[0] = 1;
    assert_eq!(
        CompressedEdwardsY(r).decompress_rfc8032(),
        Some(EdwardsPoint::default()),
        "RFC 8032 decodes R as the identity"
    );
    let k = Scalar::from_bytes_mod_order_wide(&crate::sha512(&[&r, public_key, message]));
    let s = k * a;
    assert_eq!(
        EdwardsPoint::mul_base(&s),
        k * point_a,
        "[S]B = R + [k]A with R the identity"
    );
    let mut sig = [0u8; 64];
    sig[..32].copy_from_slice(&r);
    sig[32..].copy_from_slice(s.as_bytes());
    assert!(!crate::ed25519_verify_strict(
        public_key.try_into().unwrap(),
        message,
        &sig
    ));
    sig
}

fn composite_reject() -> Value {
    let kat = account_kat_parts();
    // A second account key and its own signature over the same message and ctx.
    let xi2 = hex_of(&acvp_case("acvp-mldsa/keyGen.json", 3, 52), "seed");
    let ed2 = rfc8032_secret("TEST 2");
    let other = AccountSecret::from_seed(&seed64(&xi2, &ed2));
    let sig2 = other
        .sign(
            AccountCtx::Tx,
            &kat.message,
            &mut FixedEntropy::new(&counting(0x80, 32)),
        )
        .unwrap();
    let sig2 = sig2.as_bytes();
    // Valid signatures by the KAT key under labels that are not one of the four listed pairs.
    let xi: [u8; 32] = kat.xi.as_slice().try_into().unwrap();
    let resign = |label: &[u8], ctx: &[u8]| {
        crate::composite::testing::sign_raw(
            MlDsaSet::MlDsa87,
            &xi,
            &kat.ed_seed,
            label,
            ctx,
            &kat.message,
            &mut FixedEntropy::new(&counting(0x40, 32)),
        )
        .unwrap()
    };
    let outside = resign(b"NISCOA-V1-MLDSA87-Ed25519-SHA513", b"niscoa/tx/v1");
    let rfc65 = resign(b"COMPSIG-MLDSA65-Ed25519-SHA512", b"");
    for (label, ctx, sig) in [
        (
            &b"NISCOA-V1-MLDSA87-Ed25519-SHA513"[..],
            &b"niscoa/tx/v1"[..],
            &outside,
        ),
        (b"COMPSIG-MLDSA65-Ed25519-SHA512", b"", &rfc65),
    ] {
        let valid = crate::composite::testing::verify_raw(
            MlDsaSet::MlDsa87,
            label,
            ctx,
            &kat.public_key,
            &kat.message,
            sig,
        );
        assert!(valid, "valid under its own label and ctx");
    }
    // The Ed25519 half of the KAT key with R the identity, over the KAT M'.
    let identity_r = identity_r_ed25519(&kat.ed_seed, &kat.public_key[2592..], &kat.m_prime);
    // A valid signature by the session key of composite/session-kat over the same message, under the
    // session label and an account row.
    let session = session_kat_parts();
    let session_xi: [u8; 32] = session.xi.as_slice().try_into().unwrap();
    let session_sig = crate::composite::testing::sign_raw(
        MlDsaSet::MlDsa65,
        &session_xi,
        &session.ed_seed,
        LABEL_SESSION,
        b"niscoa/tx/v1",
        &kat.message,
        &mut FixedEntropy::new(&counting(0x40, 32)),
    )
    .unwrap();
    assert!(crate::composite::testing::verify_raw(
        MlDsaSet::MlDsa65,
        LABEL_SESSION,
        b"niscoa/tx/v1",
        &session.public_key,
        &kat.message,
        &session_sig
    ));
    let label = String::from_utf8(LABEL_ACCOUNT.to_vec()).unwrap();
    let base = json!({});
    let specs = vec![
        (
            "wrong signature length: one byte short",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"truncate_to": 4690}),
        ),
        (
            "trailing byte after the signature",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"append": "00"}),
        ),
        (
            "wrong key length: one byte short",
            label.clone(),
            "niscoa/tx/v1",
            json!({"truncate_to": 2623}),
            base.clone(),
        ),
        (
            "trailing byte after the key",
            label.clone(),
            "niscoa/tx/v1",
            json!({"append": "00"}),
            base.clone(),
        ),
        (
            "tampered ML-DSA half: first byte of c_tilde",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"xor": {"index": 0, "mask": 1}}),
        ),
        (
            "tampered ML-DSA half: last byte of the hint",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"xor": {"index": 4626, "mask": 1}}),
        ),
        (
            "tampered Ed25519 half: first byte of R",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"xor": {"index": 4627, "mask": 1}}),
        ),
        (
            "tampered Ed25519 half: first byte of S",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"xor": {"index": 4659, "mask": 1}}),
        ),
        (
            "wrong label: the session label",
            String::from_utf8(LABEL_SESSION.to_vec()).unwrap(),
            "niscoa/tx/v1",
            base.clone(),
            base.clone(),
        ),
        (
            "wrong label: not a Niscoa label",
            "NISCOA-V1-MLDSA87-Ed25519-SHA513".to_string(),
            "niscoa/tx/v1",
            base.clone(),
            base.clone(),
        ),
        (
            "wrong ctx: another account row",
            label.clone(),
            "niscoa/block/v1",
            base.clone(),
            base.clone(),
        ),
        (
            "wrong ctx: a session row",
            label.clone(),
            "niscoa/order/v1",
            base.clone(),
            base.clone(),
        ),
        ("wrong ctx: empty", label.clone(), "", base.clone(), base.clone()),
        (
            "halves of two valid signatures by different keys: Ed25519 half of the second key",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"replace_from": {"index": 4627, "hex": hex(&sig2[4627..])}}),
        ),
        (
            "halves of two valid signatures by different keys: ML-DSA half of the second key",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"replace_from": {"index": 0, "hex": hex(&sig2[..4627])}}),
        ),
        (
            "label outside the list: a valid signature under NISCOA-V1-MLDSA87-Ed25519-SHA513",
            "NISCOA-V1-MLDSA87-Ed25519-SHA513".to_string(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"replace_from": {"index": 0, "hex": hex(&outside)}}),
        ),
        (
            "RFC label with another set: a valid ML-DSA-87 signature under COMPSIG-MLDSA65-Ed25519-SHA512",
            "COMPSIG-MLDSA65-Ed25519-SHA512".to_string(),
            "",
            base.clone(),
            json!({"replace_from": {"index": 0, "hex": hex(&rfc65)}}),
        ),
        (
            "Ed25519 half with R the identity and S = k a mod L over M': RFC 8032 accepts it",
            label.clone(),
            "niscoa/tx/v1",
            base.clone(),
            json!({"replace_from": {"index": 4627, "hex": hex(&identity_r)}}),
        ),
    ];
    let mut cases = Vec::new();
    for (case, label, ctx, pk_op, sig_op) in specs {
        let pk = mutate(&kat.public_key, &pk_op);
        let sig = mutate(&kat.signature, &sig_op);
        let ok = composite_verify(
            MlDsaSet::MlDsa87,
            label.as_bytes(),
            ctx.as_bytes(),
            &pk,
            &kat.message,
            &sig,
        );
        assert!(!ok, "{case}");
        let typed = typed_account(&pk, ctx.as_bytes(), &kat.message, &sig, label.as_bytes());
        assert_ne!(typed, json!(true), "{case}");
        cases.push(json!({
            "case": case,
            "set": "MlDsa87",
            "label": label,
            "ctx": ctx,
            "public_key": pk_op,
            "signature": sig_op,
            "composite_verify": ok,
            "typed_verify": typed,
        }));
    }
    // The session pair of the closed list: the session label with ML-DSA-65 and a ctx that is not a
    // session row. The key and signature replace the base bytes in full.
    {
        let case = "session label with a ctx outside the session rows: a valid ML-DSA-65 signature under \
                    niscoa/tx/v1";
        let label = String::from_utf8(LABEL_SESSION.to_vec()).unwrap();
        let ctx = "niscoa/tx/v1";
        let pk_op =
            json!({"truncate_to": 1984, "replace_from": {"index": 0, "hex": hex(&session.public_key)}});
        let sig_op = json!({"truncate_to": 3373, "replace_from": {"index": 0, "hex": hex(&session_sig)}});
        let pk = mutate(&kat.public_key, &pk_op);
        let sig = mutate(&kat.signature, &sig_op);
        assert_eq!((&pk, &sig), (&session.public_key, &session_sig));
        let ok = composite_verify(
            MlDsaSet::MlDsa65,
            label.as_bytes(),
            ctx.as_bytes(),
            &pk,
            &kat.message,
            &sig,
        );
        assert!(!ok, "{case}");
        let typed = typed_session(&pk, ctx.as_bytes(), &kat.message, &sig, label.as_bytes());
        assert_ne!(typed, json!(true), "{case}");
        cases.push(json!({
            "case": case,
            "set": "MlDsa65",
            "label": label,
            "ctx": ctx,
            "public_key": pk_op,
            "signature": sig_op,
            "composite_verify": ok,
            "typed_verify": typed,
        }));
    }
    // Control: the unchanged KAT verifies on both paths.
    assert!(composite_verify(
        MlDsaSet::MlDsa87,
        LABEL_ACCOUNT,
        b"niscoa/tx/v1",
        &kat.public_key,
        &kat.message,
        &kat.signature
    ));
    assert_eq!(
        typed_account(
            &kat.public_key,
            b"niscoa/tx/v1",
            &kat.message,
            &kat.signature,
            LABEL_ACCOUNT
        ),
        json!(true)
    );
    json!({
        "name": "composite/reject",
        "protocol": "PROTOCOL 3.2, 3.3 and 13",
        "source": "niscoa-kat",
        "created": CREATED,
        "base": "composite/account-kat case 0: public_key, message and signature. public_key and signature below \
                 are changes to those bytes: truncate_to, append (hex), xor (index, mask) and replace_from \
                 (index, hex) apply in that order. An empty object means unchanged. set is the MlDsaSet that \
                 composite_verify is called with.",
        "second_key": {
            "xi": "seed of ACVP ML-DSA-keyGen-FIPS204 tgId 3 tcId 52",
            "ed_seed": "SECRET KEY of RFC 8032 section 7.1 TEST 2",
            "rnd": "the bytes 80 to 9f",
            "public_key": hex(other.public_key().as_bytes()),
        },
        "valid_signatures": "The three cases whose signature is replaced in full (replace_from index 0) carry a \
                 valid signature under their own label and ctx, rnd the bytes 40 to 5f. Two are 4691 bytes by \
                 the base key. One is 3373 bytes by the key of composite/session-kat case 0, set MlDsa65, with \
                 the public key replaced by that key's 1984 bytes. composite_verify refuses them because the \
                 (label, set) pair, or for the session label the ctx, is not one of the four of PROTOCOL 3.2.",
        "identity_r": "The case with R the identity replaces the Ed25519 half by R = 01 00..00 and S = k a mod L, \
                 with a the secret scalar of RFC 8032 section 7.1 TEST 1 (section 5.1.5) and \
                 k = SHA-512(R || A || M') mod L over the M' of the base. [S]B = [k]A holds, so RFC 8032 \
                 section 5.1.7 accepts that half. PROTOCOL 3.3 refuses it because R does not have order L.",
        "cross_checked_with": [
            "fips204 0.5.0 and OpenSSL 4.1.1 reject every tampered or swapped ML-DSA half",
            "fips204 0.5.0 and OpenSSL 4.1.1 accept the ML-DSA half of each valid_signatures case under its own \
             label and ctx, and a Python transcription of RFC 8032 accepts its Ed25519 half \
             (tests/differential.rs, tests/crosscheck/primitives.py)",
            "Python transcription of RFC 8032 (tests/crosscheck/primitives.py): the cofactorless equation holds \
             for the identity_r half over the base M', and the order L check on R refuses it",
        ],
        "cases": cases,
    })
}

#[test]
fn composite_reject_frozen() {
    common::check_vector("composite/reject", &composite_reject());
}

#[test]
#[ignore = "writes tests/vectors/composite.reject.json when NISCOA_WRITE_VECTORS=1"]
fn write_composite_reject() {
    common::write_vector("composite/reject", &composite_reject());
}

#[test]
fn mixed_halves_verify_under_the_mixed_key() {
    // M' does not bind the public key (RFC 10073), so the ML-DSA half of key 1 and the Ed25519 half
    // of key 2 over one M' form a valid signature under ml_pk1 || ed_pk2. Ruling 25 and PROTOCOL 3.5:
    // this is expected and harmless. The mixed key has another address, and every signed structure
    // names its signer, so the signature never counts for key 1 or key 2.
    let kat = account_kat_parts();
    let other = AccountSecret::from_seed(&seed64(&[9; 32], &[8; 32]));
    let sig2 = other
        .sign(AccountCtx::Tx, &kat.message, &mut FixedEntropy::new(&[0; 32]))
        .unwrap();
    let mut pk = kat.public_key.clone();
    pk[2592..].copy_from_slice(&other.public_key().as_bytes()[2592..]);
    let mut sig = kat.signature.clone();
    sig[4627..].copy_from_slice(&sig2.as_bytes()[4627..]);
    assert!(composite_verify(
        MlDsaSet::MlDsa87,
        LABEL_ACCOUNT,
        b"niscoa/tx/v1",
        &pk,
        &kat.message,
        &sig
    ));
}

// ---- recovery/kat and recovery/reject ------------------------------------------------------------

struct RecoveryKat {
    seed: [u8; 96],
    public_key: RecoveryPublicKey,
    acvp_pk: Vec<u8>,
    addrnd: Vec<u8>,
    message: Vec<u8>,
    signature: RecoverySignature,
}

fn recovery_kat_parts() -> RecoveryKat {
    let acvp = acvp_case("acvp-slhdsa/keyGen.json", 9, 81);
    let mut seed = [0u8; 96];
    seed[..32].copy_from_slice(&hex_of(&acvp, "skSeed"));
    seed[32..64].copy_from_slice(&hex_of(&acvp, "skPrf"));
    seed[64..].copy_from_slice(&hex_of(&acvp, "pkSeed"));
    let secret = RecoverySecret::from_seed(&seed);
    let message = kat_messages::recovery_rotate_body(&account_kat_parts().public_key);
    let addrnd = counting(0x40, 32);
    let mut rng = FixedEntropy::new(&addrnd);
    let signature = secret.sign_tx_body(&message, &mut rng).unwrap();
    assert_eq!(rng.left(), 0, "the signer draws exactly 32 bytes");
    RecoveryKat {
        seed,
        public_key: secret.public_key(),
        acvp_pk: hex_of(&acvp, "pk"),
        addrnd,
        message,
        signature,
    }
}

fn recovery_kat() -> Value {
    let k = recovery_kat_parts();
    assert_eq!(
        k.public_key.as_bytes(),
        &k.acvp_pk[..],
        "public key is the published ACVP value"
    );
    json!({
        "name": "recovery/kat",
        "protocol": "PROTOCOL 4, 5 and 13",
        "source": "niscoa-kat",
        "created": CREATED,
        "inputs": {
            "seed": "skSeed || skPrf || pkSeed of ACVP SLH-DSA-keyGen-FIPS205 tgId 9 (SLH-DSA-SHA2-256s) tcId 81, \
                     tests/data/acvp-slhdsa/keyGen.json; public_key equals its pk",
            "addrnd": "the bytes 40 to 5f",
            "message": "NCE(TxBody) built by hand: version 1, chain_id 32 zero bytes, account 01 then 32 x 22, \
                        nonce 0, valid_until_ms 1796600000000, payload RecoveryRotate (tag 8): new_account_pk = \
                        public_key of composite/account-kat, new_recovery_commit present, 32 x 44",
        },
        "cross_checked_with": [
            "public_key equals the ACVP keyGen pk",
            "fips205 0.5.0 sign_internal(0x00 || 0x11 || ctx || message, addrnd): byte-identical signature (tests/differential.rs)",
            "slh-dsa 0.2.0 and fips205 0.5.0 verify with ctx niscoa/recover/v1",
            "OpenSSL 4.1.1 SLH-DSA-SHA2-256s verify with context string niscoa/recover/v1",
            "Python 3.9 hashlib.sha3_256 for recovery_commit",
        ],
        "cases": [{
            "ctx": String::from_utf8(RECOVER_CTX.to_vec()).unwrap(),
            "seed": hex(&k.seed),
            "public_key": hex(k.public_key.as_bytes()),
            "recovery_commit": recovery_commit(&k.public_key).to_string(),
            "addrnd": hex(&k.addrnd),
            "message": hex(&k.message),
            "signature": hex(k.signature.as_bytes()),
        }],
    })
}

#[test]
fn recovery_kat_frozen() {
    common::check_vector("recovery/kat", &recovery_kat());
}

#[test]
#[ignore = "writes tests/vectors/recovery.kat.json when NISCOA_WRITE_VECTORS=1"]
fn write_recovery_kat() {
    common::write_vector("recovery/kat", &recovery_kat());
}

fn recovery_reject() -> Value {
    let k = recovery_kat_parts();
    let pk = k.public_key.as_bytes().to_vec();
    let sig = k.signature.as_bytes().to_vec();
    let stored_commit = recovery_commit(&k.public_key);
    let empty = json!({});
    let ctx = String::from_utf8(RECOVER_CTX.to_vec()).unwrap();
    let specs = vec![
        (
            "wrong signature length: one byte short",
            ctx.clone(),
            empty.clone(),
            json!({"truncate_to": 29791}),
        ),
        (
            "wrong signature length: trailing byte",
            ctx.clone(),
            empty.clone(),
            json!({"append": "00"}),
        ),
        (
            "wrong key length: one byte short",
            ctx.clone(),
            json!({"truncate_to": 63}),
            empty.clone(),
        ),
        (
            "tampered signature: randomizer R",
            ctx.clone(),
            empty.clone(),
            json!({"xor": {"index": 0, "mask": 1}}),
        ),
        (
            "tampered signature: FORS part",
            ctx.clone(),
            empty.clone(),
            json!({"xor": {"index": 32, "mask": 1}}),
        ),
        (
            "tampered signature: hypertree part",
            ctx.clone(),
            empty.clone(),
            json!({"xor": {"index": 29791, "mask": 1}}),
        ),
        (
            "tampered public key: PK.root",
            ctx.clone(),
            json!({"xor": {"index": 63, "mask": 1}}),
            empty.clone(),
        ),
        (
            "wrong ctx: niscoa/tx/v1",
            "niscoa/tx/v1".to_string(),
            empty.clone(),
            empty.clone(),
        ),
        ("wrong ctx: empty", String::new(), empty.clone(), empty.clone()),
    ];
    let mut cases = Vec::new();
    for (case, ctx, pk_op, sig_op) in specs {
        let pk_m = mutate(&pk, &pk_op);
        let sig_m = mutate(&sig, &sig_op);
        let typed = match (
            RecoveryPublicKey::from_bytes(&pk_m),
            RecoverySignature::from_bytes(&sig_m),
        ) {
            (Ok(p), Ok(s)) if ctx.as_bytes() == RECOVER_CTX => json!(p.verify_tx_body(&k.message, &s)),
            (Ok(_), Ok(_)) => json!("not applicable: the typed path has no ctx parameter"),
            _ => json!("InvalidLength"),
        };
        assert_ne!(typed, json!(true), "{case}");
        // The slh-dsa check with the case's ctx, as the crate-private verifier runs it.
        let raw = RecoveryPublicKey::from_bytes(&pk_m).is_ok_and(|p| {
            use slh_dsa::{Sha2_256s, Signature, VerifyingKey};
            let vk = VerifyingKey::<Sha2_256s>::try_from(p.as_bytes()).unwrap();
            Signature::<Sha2_256s>::try_from(&sig_m[..])
                .is_ok_and(|s| vk.try_verify_with_context(&k.message, ctx.as_bytes(), &s).is_ok())
        });
        assert!(!raw, "{case}");
        cases.push(json!({
            "case": case,
            "ctx": ctx,
            "public_key": pk_op,
            "signature": sig_op,
            "verify": raw,
            "typed_verify": typed,
        }));
    }
    assert!(recovery::verify(&k.public_key, &k.message, &sig), "control");
    // A recovery key whose commitment is not the stored one (PROTOCOL 8.3 TxAuth::Recovery).
    let other = acvp_case("acvp-slhdsa/keyGen.json", 9, 82);
    let other_pk = RecoveryPublicKey::from_bytes(&hex_of(&other, "pk")).unwrap();
    let other_commit = recovery_commit(&other_pk);
    assert_ne!(other_commit, stored_commit);
    json!({
        "name": "recovery/reject",
        "protocol": "PROTOCOL 4, 5, 8.3 and 13",
        "source": "niscoa-kat",
        "created": CREATED,
        "base": "recovery/kat case 0: public_key, message and signature. public_key and signature below are \
                 changes to those bytes: truncate_to, append (hex) and xor (index, mask) apply in that order. \
                 An empty object means unchanged. ctx is the context string the check uses.",
        "cross_checked_with": [
            "fips205 0.5.0 rejects every case (tests/differential.rs)",
            "OpenSSL 4.1.1 rejects every case of the right lengths (tests/crosscheck/primitives.py)",
            "Python 3.9 hashlib.sha3_256 for the commitment of the other key",
        ],
        "cases": cases,
        "commitment_mismatch": {
            "case": "public key that does not match the stored commitment",
            "stored_recovery_commit": stored_commit.to_string(),
            "recovery_pk": hex(other_pk.as_bytes()),
            "recovery_pk_from": "pk of ACVP SLH-DSA-keyGen-FIPS205 tgId 9 tcId 82",
            "recovery_commit_of_pk": other_commit.to_string(),
            "matches": false,
        },
    })
}

#[test]
fn recovery_reject_frozen() {
    common::check_vector("recovery/reject", &recovery_reject());
}

#[test]
#[ignore = "writes tests/vectors/recovery.reject.json when NISCOA_WRITE_VECTORS=1"]
fn write_recovery_reject() {
    common::write_vector("recovery/reject", &recovery_reject());
}

// ---- RFC 8032 section 7.1 through the crate's Ed25519 signer ----------------------------------------

#[test]
fn rfc8032_section_7_1_through_the_crate_signer() {
    let cases = rfc8032::cases();
    assert_eq!(cases.len(), 5);
    for c in cases {
        assert_eq!(
            crate::ed25519::sign::public_key(&c.secret_key),
            c.public_key,
            "{}",
            c.name
        );
        assert_eq!(
            crate::ed25519::sign::sign(&c.secret_key, &c.message),
            c.signature,
            "{}",
            c.name
        );
        assert!(
            crate::ed25519_verify_strict(&c.public_key, &c.message, &c.signature),
            "{}",
            c.name
        );
    }
}

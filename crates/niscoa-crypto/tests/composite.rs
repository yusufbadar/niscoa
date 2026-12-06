//! The composite (PROTOCOL 3): the RFC 10073 vectors through the generic combiner, the public side
//! of `composite/account-kat`, `composite/session-kat` and `composite/reject`, and property tests.
//! The signer side of the KATs is checked in `src/kat_tests.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use niscoa_crypto::{AccountSecret, MlDsaSet, SessionSecret, composite_verify};
use proptest::prelude::*;
use serde_json::{Value, json};

use common::{
    DATE, LABEL_ACCOUNT, LABEL_SESSION, check_vector, data_json, hex, hex_of, kat_messages, load_vector,
    m_prime, rfc8032, str_of, unbase64, unhex, write_vector,
};

// ---- RFC 10073 Appendix E ----------------------------------------------------------------------------

const RFC_URL: &str = "https://www.rfc-editor.org/rfc/rfc10073.xml";

fn upstream_sha256(file: &str) -> String {
    let sources = data_json("sources.json");
    let entry = sources["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["file"] == file)
        .unwrap();
    str_of(entry, "upstream_sha256").to_string()
}

fn rfc10073_vector(tc_id: &str, label: &str, set: &str) -> Value {
    let data = data_json("rfc10073/appendix-e-ed25519.json");
    let t = data["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tcId"] == tc_id)
        .unwrap();
    let m = unbase64(str_of(&data, "m"));
    let ctx = unbase64(str_of(&data, "ctx"));
    assert_eq!(m, b"The quick brown fox jumps over the lazy dog.");
    assert_eq!(
        ctx,
        b"The lethargic, colorless dog sat beneath the energetic, stationary fox."
    );
    let pk = unbase64(str_of(t, "pk"));
    let sk = unbase64(str_of(t, "sk"));
    assert_eq!(sk.len(), 64, "sk is the ML-DSA seed then the raw Ed25519 seed");
    let mut cases = Vec::new();
    for (sig_field, ctx) in [("s", &b""[..]), ("sWithContext", &ctx[..])] {
        let sig = unbase64(str_of(t, sig_field));
        let mp = m_prime(label.as_bytes(), ctx, &m);
        assert_eq!(mp.len(), 32 + 30 + 1 + ctx.len() + 64, "RFC labels are 30 bytes");
        cases.push(json!({
            "field": sig_field,
            "label": label,
            "ctx": hex(ctx),
            "message": hex(&m),
            "public_key": hex(&pk),
            "secret_key": hex(&sk),
            "m_prime": hex(&mp),
            "signature": hex(&sig),
            "valid": true,
        }));
    }
    json!({
        "name": format!("composite/rfc10073-{}-ed25519", set.to_lowercase().replace('-', "")),
        "protocol": "PROTOCOL 3 and 13",
        "source": RFC_URL,
        "retrieved": DATE,
        "upstream_sha256": upstream_sha256("rfc10073/appendix-e-ed25519.json"),
        "tcId": tc_id,
        "note": "base64 fields of Appendix E (tests/data/rfc10073/appendix-e-ed25519.json) written as hex. \
                 s is over the empty ctx and sWithContext over the ctx of the appendix.",
        "cross_checked_with": [
            "the published values: composite_verify accepts both signatures",
            "ed25519-dalek 3.0.0 and OpenSSL 4.1.1 Ed25519 sign with the last 32 bytes of secret_key over m_prime: \
             byte-identical Ed25519 half, so m_prime matches RFC 10073 byte for byte",
            format!("OpenSSL 4.1.1 {set} verify of the ML-DSA half over m_prime with context string = label"),
            format!("{set} public key of the first 32 bytes of secret_key (ml-dsa, and OpenSSL 4.1.1) equals the ML-DSA half of public_key"),
        ],
        "cases": cases,
    })
}

fn rfc65() -> Value {
    rfc10073_vector(
        "id-MLDSA65-Ed25519-SHA512",
        "COMPSIG-MLDSA65-Ed25519-SHA512",
        "ML-DSA-65",
    )
}

fn rfc44() -> Value {
    rfc10073_vector(
        "id-MLDSA44-Ed25519-SHA512",
        "COMPSIG-MLDSA44-Ed25519-SHA512",
        "ML-DSA-44",
    )
}

#[test]
fn rfc10073_mldsa65_frozen() {
    check_vector("composite/rfc10073-mldsa65-ed25519", &rfc65());
}

#[test]
fn rfc10073_mldsa44_frozen() {
    check_vector("composite/rfc10073-mldsa44-ed25519", &rfc44());
}

#[test]
#[ignore = "writes tests/vectors/composite.rfc10073-*.json when NISCOA_WRITE_VECTORS=1"]
fn write_rfc10073() {
    write_vector("composite/rfc10073-mldsa65-ed25519", &rfc65());
    write_vector("composite/rfc10073-mldsa44-ed25519", &rfc44());
}

fn check_rfc(name: &str, set: MlDsaSet, ml_pk_len: usize) {
    let v = load_vector(name);
    for c in v["cases"].as_array().unwrap() {
        let pk = hex_of(c, "public_key");
        let sk = hex_of(c, "secret_key");
        let label = str_of(c, "label").as_bytes();
        let ctx = hex_of(c, "ctx");
        let msg = hex_of(c, "message");
        let sig = hex_of(c, "signature");
        assert!(composite_verify(set, label, &ctx, &pk, &msg, &sig), "{name}");
        // The Ed25519 half is deterministic: signing our M' reproduces it, so M' is the RFC's.
        use ed25519_dalek::Signer;
        let ed = ed25519_dalek::SigningKey::from_bytes(&sk[32..].try_into().unwrap());
        assert_eq!(ed.verifying_key().to_bytes()[..], pk[ml_pk_len..]);
        assert_eq!(
            ed.sign(&hex_of(c, "m_prime")).to_bytes()[..],
            sig[sig.len() - 64..]
        );
        // Any change is refused.
        assert!(!composite_verify(set, label, &ctx, &pk, b"other", &sig));
        assert!(!composite_verify(set, &label[1..], &ctx, &pk, &msg, &sig));
        let other_ctx = if ctx.is_empty() { b"x".to_vec() } else { Vec::new() };
        assert!(!composite_verify(set, label, &other_ctx, &pk, &msg, &sig));
        for other in [MlDsaSet::MlDsa44, MlDsaSet::MlDsa65, MlDsaSet::MlDsa87] {
            if other != set {
                assert!(!composite_verify(other, label, &ctx, &pk, &msg, &sig));
            }
        }
    }
}

#[test]
fn rfc10073_mldsa65_verifies() {
    check_rfc("composite/rfc10073-mldsa65-ed25519", MlDsaSet::MlDsa65, 1952);
    // The 65 vector is a session-shaped key: our key generation from sk gives pk.
    let v = load_vector("composite/rfc10073-mldsa65-ed25519");
    let c = &v["cases"][0];
    let sk: [u8; 64] = hex_of(c, "secret_key").try_into().unwrap();
    assert_eq!(
        SessionSecret::from_seed(&sk).public_key().as_bytes(),
        &hex_of(c, "public_key")[..]
    );
}

#[test]
fn rfc10073_mldsa44_verifies() {
    check_rfc("composite/rfc10073-mldsa44-ed25519", MlDsaSet::MlDsa44, 1312);
    // ML-DSA-44 key generation from the seed, with the pinned ml-dsa.
    let v = load_vector("composite/rfc10073-mldsa44-ed25519");
    let c = &v["cases"][0];
    let sk = hex_of(c, "secret_key");
    let seed: [u8; 32] = sk[..32].try_into().unwrap();
    let ml = ml_dsa::SigningKey::<ml_dsa::MlDsa44>::from_seed(&seed.into());
    use ml_dsa::signature::Keypair;
    assert_eq!(
        ml.verifying_key().encode().as_slice(),
        &hex_of(c, "public_key")[..1312]
    );
}

// ---- composite/account-kat and composite/session-kat: public side ----------------------------------

fn acvp_keygen(tc_id: u64) -> Value {
    let f = data_json("acvp-mldsa/keyGen.json");
    f["testGroups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["tests"].as_array().unwrap().iter())
        .find(|t| t["tcId"] == tc_id)
        .unwrap()
        .clone()
}

fn check_kat(
    name: &str,
    set: MlDsaSet,
    label: &[u8],
    ctx: &str,
    acvp_tc: u64,
    rfc_test: &str,
    message: Vec<u8>,
) {
    let v = load_vector(name);
    assert_eq!(v["name"], name);
    let c = &v["cases"][0];
    let (ml_pk_len, ml_sig_len) = match set {
        MlDsaSet::MlDsa65 => (1952, 3309),
        MlDsaSet::MlDsa87 => (2592, 4627),
        MlDsaSet::MlDsa44 => unreachable!(),
    };
    assert_eq!(str_of(c, "ctx"), ctx);
    assert_eq!(str_of(c, "label").as_bytes(), label);
    // Inputs come from the published sources.
    let acvp = acvp_keygen(acvp_tc);
    let rfc = rfc8032::cases().into_iter().find(|t| t.name == rfc_test).unwrap();
    let xi = hex_of(c, "xi");
    assert_eq!(xi, hex_of(&acvp, "seed"));
    assert_eq!(hex_of(c, "ed_seed"), rfc.secret_key);
    assert_eq!(hex_of(c, "message"), message, "hand-built NCE");
    let pk = hex_of(c, "public_key");
    assert_eq!(
        pk[..ml_pk_len],
        hex_of(&acvp, "pk")[..],
        "ML-DSA half is the ACVP pk"
    );
    assert_eq!(
        pk[ml_pk_len..],
        rfc.public_key,
        "Ed25519 half is the RFC 8032 public key"
    );
    let mut seed = [0u8; 64];
    seed[..32].copy_from_slice(&xi);
    seed[32..].copy_from_slice(&rfc.secret_key);
    let derived = match set {
        MlDsaSet::MlDsa87 => AccountSecret::from_seed(&seed).public_key().as_bytes().to_vec(),
        _ => SessionSecret::from_seed(&seed).public_key().as_bytes().to_vec(),
    };
    assert_eq!(derived, pk);
    let mp = m_prime(label, ctx.as_bytes(), &message);
    assert_eq!(hex_of(c, "m_prime"), mp);
    let sig = hex_of(c, "signature");
    assert_eq!(sig.len(), ml_sig_len + 64);
    assert!(composite_verify(set, label, ctx.as_bytes(), &pk, &message, &sig));
    // Ed25519 half from ed25519-dalek.
    use ed25519_dalek::Signer;
    let ed = ed25519_dalek::SigningKey::from_bytes(&rfc.secret_key);
    assert_eq!(ed.sign(&mp).to_bytes()[..], sig[ml_sig_len..]);
    // The same signature fails under every other row and the other label.
    for other in [
        "niscoa/tx/v1",
        "niscoa/block/v1",
        "niscoa/grant/v1",
        "niscoa/grant-revoke/v1",
        "niscoa/session-open/v1",
        "niscoa/order/v1",
        "niscoa/cancel/v1",
        "niscoa/recover/v1",
        "",
    ] {
        if other != ctx {
            assert!(
                !composite_verify(set, label, other.as_bytes(), &pk, &message, &sig),
                "{other}"
            );
        }
    }
    let other_label = if label == LABEL_ACCOUNT {
        LABEL_SESSION
    } else {
        LABEL_ACCOUNT
    };
    assert!(!composite_verify(
        set,
        other_label,
        ctx.as_bytes(),
        &pk,
        &message,
        &sig
    ));
}

#[test]
fn account_kat_public_side() {
    check_kat(
        "composite/account-kat",
        MlDsaSet::MlDsa87,
        LABEL_ACCOUNT,
        "niscoa/tx/v1",
        51,
        "TEST 1",
        kat_messages::transfer_body(),
    );
    let v = load_vector("composite/account-kat");
    assert_eq!(
        hex_of(&v["cases"][0], "m_prime").len(),
        141,
        "PROTOCOL 3.1 example"
    );
}

#[test]
fn session_kat_public_side() {
    check_kat(
        "composite/session-kat",
        MlDsaSet::MlDsa65,
        LABEL_SESSION,
        "niscoa/cancel/v1",
        26,
        "TEST 2",
        kat_messages::cancel_intent(),
    );
}

// ---- composite/reject: public side -------------------------------------------------------------------

fn mutate(base: &[u8], op: &Value) -> Vec<u8> {
    let mut out = base.to_vec();
    if let Some(n) = op.get("truncate_to") {
        out.truncate(n.as_u64().unwrap() as usize);
    }
    if let Some(h) = op.get("append") {
        out.extend_from_slice(&unhex(h.as_str().unwrap()));
    }
    if let Some(x) = op.get("xor") {
        out[x["index"].as_u64().unwrap() as usize] ^= x["mask"].as_u64().unwrap() as u8;
    }
    if let Some(r) = op.get("replace_from") {
        let i = r["index"].as_u64().unwrap() as usize;
        let bytes = unhex(r["hex"].as_str().unwrap());
        out[i..i + bytes.len()].copy_from_slice(&bytes);
    }
    out
}

#[test]
fn reject_public_side() {
    let kat = load_vector("composite/account-kat");
    let k = &kat["cases"][0];
    let (pk, msg, sig) = (
        hex_of(k, "public_key"),
        hex_of(k, "message"),
        hex_of(k, "signature"),
    );
    let v = load_vector("composite/reject");
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() >= 8);
    for c in cases {
        let pk = mutate(&pk, &c["public_key"]);
        let sig = mutate(&sig, &c["signature"]);
        let set = match str_of(c, "set") {
            "MlDsa65" => MlDsaSet::MlDsa65,
            "MlDsa87" => MlDsaSet::MlDsa87,
            other => panic!("set {other}"),
        };
        let ok = composite_verify(
            set,
            str_of(c, "label").as_bytes(),
            str_of(c, "ctx").as_bytes(),
            &pk,
            &msg,
            &sig,
        );
        assert!(!ok, "{}", str_of(c, "case"));
        assert_eq!(c["composite_verify"], json!(false));
    }
    // PROTOCOL 13 names each kind at least once.
    let names: Vec<&str> = cases.iter().map(|c| str_of(c, "case")).collect();
    for kind in [
        "wrong signature length",
        "wrong key length",
        "trailing byte",
        "tampered ML-DSA half",
        "tampered Ed25519 half",
        "wrong label",
        "wrong ctx",
        "halves of two valid signatures by different keys",
        // Ruling 26: the one R that only the order check refuses.
        "Ed25519 half with R the identity",
        // Ruling 28: the session pair of the closed list.
        "session label with a ctx outside the session rows",
    ] {
        assert!(names.iter().any(|n| n.starts_with(kind)), "{kind}");
    }
}

// ---- properties ------------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn composite_verify_never_panics(
        set in prop_oneof![Just(MlDsaSet::MlDsa44), Just(MlDsaSet::MlDsa65), Just(MlDsaSet::MlDsa87)],
        label in proptest::collection::vec(any::<u8>(), 0..300),
        ctx in proptest::collection::vec(any::<u8>(), 0..300),
        pk in proptest::collection::vec(any::<u8>(), 0..3000),
        msg in proptest::collection::vec(any::<u8>(), 0..64),
        sig in proptest::collection::vec(any::<u8>(), 0..5000),
    ) {
        prop_assert!(!composite_verify(set, &label, &ctx, &pk, &msg, &sig));
    }

    #[test]
    fn exact_lengths_with_random_bytes_never_verify(
        set in prop_oneof![Just(MlDsaSet::MlDsa65), Just(MlDsaSet::MlDsa87)],
        fill in any::<u8>(),
        flip in any::<usize>(),
    ) {
        let (pk_len, sig_len, label) = match set {
            MlDsaSet::MlDsa65 => (1984, 3373, LABEL_SESSION),
            _ => (2624, 4691, LABEL_ACCOUNT),
        };
        let ctx: &[u8] = if set == MlDsaSet::MlDsa65 { b"niscoa/order/v1" } else { b"niscoa/tx/v1" };
        let pk = vec![fill; pk_len];
        let mut sig = vec![fill; sig_len];
        sig[flip % sig_len] ^= 0x55;
        prop_assert!(!composite_verify(set, label, ctx, &pk, b"m", &sig));
    }
}

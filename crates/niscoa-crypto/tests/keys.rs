//! Key types and `key/well-formed` (PROTOCOL 3.4).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use curve25519_dalek::edwards::CompressedEdwardsY;
use niscoa_crypto::{
    AccountPublicKey, AccountSignature, CryptoError, RecoveryPublicKey, RecoverySignature, SessionPublicKey,
    SessionSignature, nce,
};
use serde_json::{Value, json};

use common::{DATE, check_vector, data_json, hex, hex_of, load_vector, rfc8032, str_of, write_vector};

/// `f0`, thirty `ff`, `7f`: y = 2^255 - 16 = p + 3, sign bit 0.
fn p_plus_3() -> [u8; 32] {
    let mut e = [0xffu8; 32];
    e[0] = 0xf0;
    e[31] = 0x7f;
    e
}

fn small_order_point() -> [u8; 32] {
    // pub_key of ed25519-speccheck case 0, a point of order 8.
    let spec = data_json("speccheck/cases.json");
    common::unhex_array(str_of(&spec[0], "pub_key"))
}

fn well_formed(kind: &str, bytes: &[u8]) -> Result<bool, CryptoError> {
    match kind {
        "account" => AccountPublicKey::from_bytes(bytes).map(|k| k.is_well_formed()),
        "session" => SessionPublicKey::from_bytes(bytes).map(|k| k.is_well_formed()),
        _ => unreachable!(),
    }
}

/// A case name, the key kind, the key bytes and the expected result.
type Spec = (&'static str, &'static str, Vec<u8>, Result<bool, CryptoError>);

fn vector() -> Value {
    let account = hex_of(&load_vector("composite/account-kat")["cases"][0], "public_key");
    let session = hex_of(&load_vector("composite/session-kat")["cases"][0], "public_key");
    let rfc = rfc8032::cases();
    let t1 = rfc[0].public_key;
    let t2 = rfc[1].public_key;
    let mut identity = [0u8; 32];
    identity[0] = 1;
    let mut x0_sign = identity;
    x0_sign[31] = 0x80;
    let mut y2 = [0u8; 32];
    y2[0] = 2;

    let with_ed = |ml_len: usize, ml_fill: u8, ed: &[u8]| {
        let mut k = vec![ml_fill; ml_len];
        k.extend_from_slice(ed);
        k
    };
    let replace_ed = |key: &[u8], ed: &[u8; 32]| {
        let mut k = key.to_vec();
        let n = k.len();
        k[n - 32..].copy_from_slice(ed);
        k
    };

    let mut specs: Vec<Spec> = vec![
        (
            "account key of composite/account-kat",
            "account",
            account.clone(),
            Ok(true),
        ),
        (
            "session key of composite/session-kat",
            "session",
            session.clone(),
            Ok(true),
        ),
        (
            "account key: ML-DSA part all zero, Ed25519 part RFC 8032 TEST 1",
            "account",
            with_ed(2592, 0, &t1),
            Ok(true),
        ),
        (
            "session key: ML-DSA part all ff, Ed25519 part RFC 8032 TEST 2",
            "session",
            with_ed(1952, 0xff, &t2),
            Ok(true),
        ),
    ];
    for (kind, key) in [("account", &account), ("session", &session)] {
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part y = p + 3 (f0 ff..ff 7f)"
            } else {
                "session key, Ed25519 part y = p + 3 (f0 ff..ff 7f)"
            },
            kind,
            replace_ed(key, &p_plus_3()),
            Ok(false),
        ));
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part the identity"
            } else {
                "session key, Ed25519 part the identity"
            },
            kind,
            replace_ed(key, &identity),
            Ok(false),
        ));
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part of order 8"
            } else {
                "session key, Ed25519 part of order 8"
            },
            kind,
            replace_ed(key, &small_order_point()),
            Ok(false),
        ));
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part x = 0 with sign bit set"
            } else {
                "session key, Ed25519 part x = 0 with sign bit set"
            },
            kind,
            replace_ed(key, &x0_sign),
            Ok(false),
        ));
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part y = 2 (not on the curve)"
            } else {
                "session key, Ed25519 part y = 2 (not on the curve)"
            },
            kind,
            replace_ed(key, &y2),
            Ok(false),
        ));
    }
    specs.push((
        "account key one byte short",
        "account",
        account[..2623].to_vec(),
        Err(CryptoError::InvalidLength),
    ));
    specs.push((
        "account key with a trailing byte",
        "account",
        [&account[..], &[0]].concat(),
        Err(CryptoError::InvalidLength),
    ));
    specs.push((
        "session key one byte short",
        "session",
        session[..1983].to_vec(),
        Err(CryptoError::InvalidLength),
    ));
    specs.push((
        "session-length key read as an account key",
        "account",
        session.clone(),
        Err(CryptoError::InvalidLength),
    ));

    let cases: Vec<Value> = specs
        .into_iter()
        .map(|(case, kind, bytes, want)| {
            assert_eq!(well_formed(kind, &bytes), want, "{case}");
            let (ml, ed) = bytes.split_at(bytes.len().saturating_sub(32));
            json!({
                "case": case,
                "kind": kind,
                "length": bytes.len(),
                "ml_dsa_part_sha3_256": niscoa_crypto::sha3_256(&[ml]).to_string(),
                "ed25519_part": hex(ed),
                "result": match want {
                    Ok(true) => "well-formed",
                    Ok(false) => "invalid_key",
                    Err(_) => "InvalidLength",
                },
            })
        })
        .collect();
    json!({
        "name": "key/well-formed",
        "protocol": "PROTOCOL 3.4 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "note": "Keys are built from the account and session keys of composite/account-kat and \
                 composite/session-kat, or from a filled ML-DSA part. The ML-DSA part is stored as its SHA3-256 \
                 (any bytes are accepted for it) and the Ed25519 part in full. A wrong length fails from_bytes.",
        "cross_checked_with": [
            "curve25519-dalek CompressedEdwardsY::decompress accepts f0 ff..ff 7f as a point that is not of small \
             order, so the canonical decoder is what refuses it (tests/keys.rs)",
            "Python: y = 2 gives no square root of (y^2 - 1) / (d y^2 + 1) mod p (tests/crosscheck/primitives.py)",
        ],
        "cases": cases,
    })
}

#[test]
fn well_formed_frozen() {
    check_vector("key/well-formed", &vector());
}

#[test]
#[ignore = "writes tests/vectors/key.well-formed.json when NISCOA_WRITE_VECTORS=1"]
fn write_well_formed() {
    write_vector("key/well-formed", &vector());
}

#[test]
fn the_lax_decoder_accepts_what_we_refuse() {
    let lax = CompressedEdwardsY(p_plus_3()).decompress().unwrap();
    assert!(!lax.is_small_order());
    assert!(CompressedEdwardsY(p_plus_3()).decompress_rfc8032().is_none());
    // ed25519-dalek's VerifyingKey::from_bytes takes it too.
    assert!(ed25519_dalek::VerifyingKey::from_bytes(&p_plus_3()).is_ok());
}

#[test]
fn lengths_and_encodings() {
    assert_eq!(AccountPublicKey::LEN, 2624);
    assert_eq!(AccountSignature::LEN, 4691);
    assert_eq!(SessionPublicKey::LEN, 1984);
    assert_eq!(SessionSignature::LEN, 3373);
    assert_eq!(RecoveryPublicKey::LEN, 64);
    assert_eq!(RecoverySignature::LEN, 29792);
    let pk = SessionPublicKey::from_bytes(&[0xab; 1984]).unwrap();
    assert_eq!(nce::to_bytes(&pk).unwrap(), vec![0xab; 1984]);
    let json = serde_json::to_string(&pk).unwrap();
    assert_eq!(json.len(), 2 + 3968);
    assert_eq!(serde_json::from_str::<SessionPublicKey>(&json).unwrap(), pk);
    assert!(serde_json::from_str::<SessionPublicKey>(&json.to_uppercase()).is_err());
    let sig = RecoverySignature::from_bytes(&vec![1; 29792]).unwrap();
    assert_eq!(
        nce::from_bytes::<RecoverySignature>(&nce::to_bytes(&sig).unwrap()).unwrap(),
        sig
    );
    assert_eq!(
        nce::from_bytes::<RecoverySignature>(&[1; 29791]),
        Err(nce::NceError::UnexpectedEnd)
    );
}

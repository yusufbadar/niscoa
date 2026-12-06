//! Key types and `key/well-formed` (PROTOCOL 3.4).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use curve25519_dalek::constants::EIGHT_TORSION;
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

/// `point + T` with `T` of order 8: a point of mixed order.
fn plus_torsion(point: &[u8; 32]) -> [u8; 32] {
    let p = CompressedEdwardsY(*point).decompress_rfc8032().unwrap();
    let mixed = p + EIGHT_TORSION[1];
    assert!(!mixed.is_small_order() && !mixed.is_torsion_free());
    mixed.compress().0
}

/// `n` pseudo-random bytes: byte `i` is the first byte of SHA-512 of `label || i` (u32, big-endian).
fn pseudo_random(label: &[u8], n: usize) -> Vec<u8> {
    (0..u32::try_from(n).unwrap())
        .map(|i| niscoa_crypto::sha512(&[label, &i.to_be_bytes()])[0])
        .collect()
}

/// A case name, the key kind, the key bytes, the expected result, and whether the ML-DSA part is
/// stored in full (it is when it is not the unchanged part of a KAT key).
type Spec = (
    &'static str,
    &'static str,
    Vec<u8>,
    Result<bool, CryptoError>,
    bool,
);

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

    // Polynomial `i` of t1 starts at byte 32 + 320 i (FIPS 204 Algorithm 23).
    let with_polynomial = |key: &[u8], i: usize, group: [u8; 5]| {
        let mut k = key.to_vec();
        for chunk in k[32 + 320 * i..32 + 320 * (i + 1)].as_chunks_mut::<5>().0 {
            chunk.copy_from_slice(&group);
        }
        k
    };
    let random_account = [pseudo_random(b"key/well-formed account", 2592), t1.to_vec()].concat();
    let random_session = [pseudo_random(b"key/well-formed session", 1952), t2.to_vec()].concat();

    let mut specs: Vec<Spec> = vec![
        (
            "account key of composite/account-kat",
            "account",
            account.clone(),
            Ok(true),
            false,
        ),
        (
            "session key of composite/session-kat",
            "session",
            session.clone(),
            Ok(true),
            false,
        ),
        (
            "account key: ML-DSA part pseudo-random, Ed25519 part RFC 8032 TEST 1",
            "account",
            random_account.clone(),
            Ok(true),
            true,
        ),
        (
            "session key: ML-DSA part pseudo-random, Ed25519 part RFC 8032 TEST 2",
            "session",
            random_session.clone(),
            Ok(true),
            true,
        ),
        (
            "account key: ML-DSA part all zero (every t1 coefficient 0), Ed25519 part RFC 8032 TEST 1",
            "account",
            with_ed(2592, 0, &t1),
            Ok(false),
            true,
        ),
        (
            "session key: ML-DSA part all ff (every t1 coefficient 1023), Ed25519 part RFC 8032 TEST 2",
            "session",
            with_ed(1952, 0xff, &t2),
            Ok(false),
            true,
        ),
        (
            "account key: ML-DSA part pseudo-random except polynomial 0 of t1, which alternates 0 and 1023",
            "account",
            with_polynomial(&random_account, 0, [0x00, 0xfc, 0x0f, 0xc0, 0xff]),
            Ok(false),
            true,
        ),
        (
            "session key: ML-DSA part pseudo-random except polynomial 5 of t1, which is zero",
            "session",
            with_polynomial(&random_session, 5, [0; 5]),
            Ok(false),
            true,
        ),
        (
            "account key: ML-DSA part pseudo-random except rho, which is zero",
            "account",
            {
                let mut k = random_account.clone();
                k[..32].fill(0);
                k
            },
            Ok(true),
            true,
        ),
    ];
    for (kind, key) in [("account", &account), ("session", &session)] {
        let ed: [u8; 32] = key[key.len() - 32..].try_into().unwrap();
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part of mixed order (the KAT point plus a point of order 8)"
            } else {
                "session key, Ed25519 part of mixed order (the KAT point plus a point of order 8)"
            },
            kind,
            replace_ed(key, &plus_torsion(&ed)),
            Ok(false),
            false,
        ));
        specs.push((
            if kind == "account" {
                "account key, Ed25519 part y = p + 3 (f0 ff..ff 7f)"
            } else {
                "session key, Ed25519 part y = p + 3 (f0 ff..ff 7f)"
            },
            kind,
            replace_ed(key, &p_plus_3()),
            Ok(false),
            false,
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
            false,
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
            false,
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
            false,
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
            false,
        ));
    }
    specs.push((
        "account key one byte short",
        "account",
        account[..2623].to_vec(),
        Err(CryptoError::InvalidLength),
        false,
    ));
    specs.push((
        "account key with a trailing byte",
        "account",
        [&account[..], &[0]].concat(),
        Err(CryptoError::InvalidLength),
        false,
    ));
    specs.push((
        "session key one byte short",
        "session",
        session[..1983].to_vec(),
        Err(CryptoError::InvalidLength),
        false,
    ));
    specs.push((
        "session-length key read as an account key",
        "account",
        session.clone(),
        Err(CryptoError::InvalidLength),
        false,
    ));

    let cases: Vec<Value> = specs
        .into_iter()
        .map(|(case, kind, bytes, want, full)| {
            assert_eq!(well_formed(kind, &bytes), want, "{case}");
            let (ml, ed) = bytes.split_at(bytes.len().saturating_sub(32));
            json!({
                "case": case,
                "kind": kind,
                "length": bytes.len(),
                "ml_dsa_part_sha3_256": niscoa_crypto::sha3_256(&[ml]).to_string(),
                "ml_dsa_part": full.then(|| hex(ml)),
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
                 composite/session-kat, or from a filled or pseudo-random ML-DSA part. Byte i of a pseudo-random \
                 part is the first byte of SHA-512 of the label and i as a big-endian u32. The ML-DSA part is \
                 stored in full (ml_dsa_part) unless it is the unchanged part of a KAT key, and always as its \
                 SHA3-256. The Ed25519 part is stored in full. A wrong length fails from_bytes. invalid_key: the \
                 Ed25519 part does not decode canonically or does not have order L, or some polynomial of t1 \
                 (FIPS 204 Algorithm 23) has only coefficients 0 and 1023.",
        "cross_checked_with": [
            "curve25519-dalek CompressedEdwardsY::decompress accepts f0 ff..ff 7f as a point that is not of small \
             order, so the canonical decoder is what refuses it (tests/keys.rs)",
            "Python: y = 2 gives no square root of (y^2 - 1) / (d y^2 + 1) mod p (tests/crosscheck/primitives.py)",
            "Python transcription of RFC 8032 decoding, edwards25519 arithmetic and FIPS 204 pkDecode: the \
             result of every case (tests/crosscheck/primitives.py)",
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

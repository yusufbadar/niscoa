//! Strict Ed25519 (PROTOCOL 3.3): RFC 8032 section 7.1, `ed25519/strict`, `ed25519/edge-cases`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use curve25519_dalek::edwards::CompressedEdwardsY;
use niscoa_crypto::ed25519_verify_strict;
use proptest::prelude::*;
use serde_json::{Value, json};

use common::{DATE, check_vector, data_json, hex, rfc8032, str_of, unhex, write_vector};

/// The group order L, little endian.
const L: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10,
];

fn add_le(a: &[u8], b: &[u8; 32]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let mut carry = 0u16;
    for i in 0..32 {
        let v = u16::from(a[i]) + u16::from(b[i]) + carry;
        out[i] = v as u8;
        carry = v >> 8;
    }
    assert_eq!(carry, 0);
    out
}

/// Verifies with byte strings of any length, as the composite and `SolanaRaw` verifiers do: a
/// wrong length is a rejection before any curve work.
fn verify_any(pk: &[u8], msg: &[u8], sig: &[u8]) -> bool {
    match (<&[u8; 32]>::try_from(pk), <&[u8; 64]>::try_from(sig)) {
        (Ok(pk), Ok(sig)) => ed25519_verify_strict(pk, msg, sig),
        _ => false,
    }
}

#[test]
fn rfc8032_section_7_1() {
    let cases = rfc8032::cases();
    let names: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["TEST 1", "TEST 2", "TEST 3", "TEST 1024", "TEST SHA(abc)"]
    );
    for c in &cases {
        assert!(
            ed25519_verify_strict(&c.public_key, &c.message, &c.signature),
            "{}",
            c.name
        );
        // ed25519-dalek derives the same public key and signature.
        let sk = ed25519_dalek::SigningKey::from_bytes(&c.secret_key);
        assert_eq!(sk.verifying_key().to_bytes(), c.public_key, "{}", c.name);
        use ed25519_dalek::Signer;
        assert_eq!(sk.sign(&c.message).to_bytes(), c.signature, "{}", c.name);
        let mut m = c.message.clone();
        m.push(0);
        assert!(
            !ed25519_verify_strict(&c.public_key, &m, &c.signature),
            "{}",
            c.name
        );
        let mut s = c.signature;
        s[63] ^= 0x01;
        assert!(
            !ed25519_verify_strict(&c.public_key, &c.message, &s),
            "{}",
            c.name
        );
    }
}

// ---- ed25519/strict --------------------------------------------------------------------------------

fn strict_vector() -> Value {
    let spec = data_json("speccheck/cases.json");
    let spec = spec.as_array().unwrap();
    let mut cases = Vec::new();
    let mut push = |case: &str, source: &str, pk: Vec<u8>, msg: Vec<u8>, sig: Vec<u8>, accept: bool| {
        assert_eq!(verify_any(&pk, &msg, &sig), accept, "{case}");
        cases.push(json!({
            "case": case,
            "source": source,
            "public_key": hex(&pk),
            "message": hex(&msg),
            "signature": hex(&sig),
            "expected": if accept { "accept" } else { "reject" },
        }));
    };
    for (i, what) in [
        (0, "small-order A and small-order R"),
        (1, "small-order A"),
        (2, "small-order R"),
        (6, "S not below L"),
        (7, "S far above L"),
        (8, "non-canonical R, reduced for the hash"),
        (9, "non-canonical R, not reduced for the hash"),
        (10, "non-canonical A, reduced for the hash"),
        (11, "non-canonical A, not reduced for the hash"),
    ] {
        let c = &spec[i];
        push(
            what,
            &format!("ed25519-speccheck cases.json case {i}"),
            unhex(str_of(c, "pub_key")),
            unhex(str_of(c, "message")),
            unhex(str_of(c, "signature")),
            false,
        );
    }
    let t1 = rfc8032::cases().into_iter().next().unwrap();
    push(
        "control: unchanged",
        "RFC 8032 section 7.1 TEST 1",
        t1.public_key.to_vec(),
        t1.message.clone(),
        t1.signature.to_vec(),
        true,
    );
    let mut s_plus_l = t1.signature.to_vec();
    let s = add_le(&t1.signature[32..], &L);
    s_plus_l[32..].copy_from_slice(&s);
    push(
        "S + L",
        "RFC 8032 section 7.1 TEST 1 with L added to S",
        t1.public_key.to_vec(),
        t1.message.clone(),
        s_plus_l,
        false,
    );
    let mut x0_sign = [0u8; 32];
    x0_sign[0] = 1;
    x0_sign[31] = 0x80;
    push(
        "A = 01 00..00 80: x = 0 with the sign bit set",
        "RFC 8032 section 7.1 TEST 1 signature",
        x0_sign.to_vec(),
        t1.message.clone(),
        t1.signature.to_vec(),
        false,
    );
    let mut p_plus_3 = [0xffu8; 32];
    p_plus_3[0] = 0xf0;
    p_plus_3[31] = 0x7f;
    push(
        "A = f0 ff..ff 7f: y = p + 3",
        "RFC 8032 section 7.1 TEST 1 signature",
        p_plus_3.to_vec(),
        t1.message.clone(),
        t1.signature.to_vec(),
        false,
    );
    json!({
        "name": "ed25519/strict",
        "protocol": "PROTOCOL 3.3 and 13",
        "source": "https://github.com/novifinancial/ed25519-speccheck (cases.json) and RFC 8032 section 7.1",
        "retrieved": DATE,
        "cross_checked_with": [
            "ed25519-speccheck README table: a verifier that refuses small order and non-canonical encodings \
             and checks S below L rejects cases 0 to 2 and 6 to 11 (the Dalek strict and LibSodium rows)",
        ],
        "cases": cases,
    })
}

#[test]
fn strict_frozen() {
    check_vector("ed25519/strict", &strict_vector());
}

// ---- ed25519/edge-cases ----------------------------------------------------------------------------

fn edge_cases_vector() -> Value {
    let mut cases = Vec::new();
    let mut differences = 0;
    let w = data_json("wycheproof/ed25519_test.json");
    for g in w["testGroups"].as_array().unwrap() {
        let pk = unhex(str_of(&g["publicKey"], "pk"));
        for t in g["tests"].as_array().unwrap() {
            let ok = verify_any(&pk, &unhex(str_of(t, "msg")), &unhex(str_of(t, "sig")));
            let upstream = str_of(t, "result");
            let flags: Vec<&str> = t["flags"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f.as_str().unwrap())
                .collect();
            let rule = rule_for(upstream, ok, &flags, &pk, str_of(t, "sig"));
            if rule.is_some() {
                differences += 1;
            }
            cases.push(json!({
                "id": format!("wycheproof tcId {}", t["tcId"]),
                "flags": flags,
                "upstream": upstream,
                "ours": if ok { "accept" } else { "reject" },
                "rule": rule,
            }));
        }
    }
    let spec = data_json("speccheck/cases.json");
    // The "Dalek strict" and "LibSodium" rows of the ed25519-speccheck README table accept case 3 only.
    let dalek_strict = speccheck_row("Dalek strict");
    assert_eq!(dalek_strict, speccheck_row("LibSodium"));
    assert_eq!(dalek_strict.len(), spec.as_array().unwrap().len());
    for (i, c) in spec.as_array().unwrap().iter().enumerate() {
        let ok = verify_any(
            &unhex(str_of(c, "pub_key")),
            &unhex(str_of(c, "message")),
            &unhex(str_of(c, "signature")),
        );
        let expected_strict = dalek_strict[i];
        assert_eq!(expected_strict, i == 3);
        assert_eq!(ok, expected_strict, "speccheck case {i}");
        cases.push(json!({
            "id": format!("speccheck case {i}"),
            "upstream": if expected_strict { "accept (Dalek strict and LibSodium rows)" } else { "reject (Dalek strict and LibSodium rows)" },
            "ours": if ok { "accept" } else { "reject" },
            "rule": null,
        }));
    }
    json!({
        "name": "ed25519/edge-cases",
        "protocol": "PROTOCOL 3.3 and 13",
        "source": [
            "https://github.com/C2SP/wycheproof testvectors_v1/ed25519_test.json (tests/data/wycheproof)",
            "https://github.com/novifinancial/ed25519-speccheck cases.json (tests/data/speccheck)",
        ],
        "retrieved": DATE,
        "note": "Bytes are in tests/data. Wrong signature lengths are rejected before any curve work, as the \
                 composite and SolanaRaw verifiers do. rule is set where our result differs from the upstream \
                 valid or invalid result, or where upstream says acceptable.",
        "differences": differences,
        "cases": cases,
    })
}

/// One library row of the results table in the ed25519-speccheck README: `V` accepts, `X` rejects.
fn speccheck_row(library: &str) -> Vec<bool> {
    let text = std::fs::read_to_string(common::data_path("speccheck/README.md")).unwrap();
    let line = text
        .lines()
        .find(|l| {
            l.strip_prefix('|')
                .is_some_and(|l| l.split('|').next().unwrap().trim() == library)
        })
        .unwrap();
    line.split('|')
        .skip(2)
        .filter(|c| !c.trim().is_empty())
        .map(|c| match c.trim() {
            "V" => true,
            "X" => false,
            other => panic!("{other}"),
        })
        .collect()
}

/// The PROTOCOL 3.3 rule that decides a case whose upstream result is not ours, or `None`.
fn rule_for(upstream: &str, ours: bool, flags: &[&str], pk: &[u8], sig_hex: &str) -> Option<String> {
    match (upstream, ours) {
        ("valid", true) | ("invalid", false) => None,
        ("invalid", true) => panic!("accepted an invalid case: {flags:?} {sig_hex}"),
        _ => {
            let pk: [u8; 32] = pk.try_into().ok()?;
            let decoded = CompressedEdwardsY(pk).decompress_rfc8032();
            let reason = match decoded {
                None => "A does not decode under RFC 8032 5.1.3".to_string(),
                Some(p) if p.is_small_order() => "A has small order".to_string(),
                Some(_) if !ours => {
                    "cofactorless equation [S]B = R + [k]A fails (or R has small order or does not decode)"
                        .to_string()
                }
                Some(_) => {
                    "A has mixed order; the cofactorless equation holds and PROTOCOL 3.3 has no torsion check"
                        .to_string()
                }
            };
            Some(format!(
                "upstream {upstream}, ours {}: {reason}",
                if ours { "accept" } else { "reject" }
            ))
        }
    }
}

#[test]
fn edge_cases_frozen() {
    check_vector("ed25519/edge-cases", &edge_cases_vector());
}

#[test]
#[ignore = "writes tests/vectors/ed25519.*.json when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    write_vector("ed25519/strict", &strict_vector());
    write_vector("ed25519/edge-cases", &edge_cases_vector());
}

#[test]
fn lax_decoding_would_accept_y_equal_p_plus_3() {
    let mut enc = [0xffu8; 32];
    enc[0] = 0xf0;
    enc[31] = 0x7f;
    let lax = CompressedEdwardsY(enc)
        .decompress()
        .expect("the lax decoder reduces y");
    assert!(!lax.is_small_order());
    assert!(CompressedEdwardsY(enc).decompress_rfc8032().is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn never_panics(
        pk in proptest::array::uniform32(any::<u8>()),
        r in proptest::array::uniform32(any::<u8>()),
        s in proptest::array::uniform32(any::<u8>()),
        msg in proptest::collection::vec(any::<u8>(), 0..300),
    ) {
        let mut sig = [0u8; 64];
        sig[..32].copy_from_slice(&r);
        sig[32..].copy_from_slice(&s);
        let _ = ed25519_verify_strict(&pk, &msg, &sig);
    }
}

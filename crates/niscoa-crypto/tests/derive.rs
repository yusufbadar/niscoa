//! Key derivation (PROTOCOL 6.1): the `derive/info` vector, the HKDF chain against an independent
//! HKDF, Wycheproof HKDF-SHA-512 through the pinned `hkdf`, and the reserved-label rule of
//! PROTOCOL 12. Also checks the upstream copies of the keys slice.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;
mod common_keys;

use hkdf::Hkdf;
use niscoa_crypto::derive::{
    LABEL_ED25519, LABEL_MLDSA87, LABEL_SLHDSA, account_secret, info, recovery_secret,
};
use niscoa_crypto::{AccountSecret, RecoverySecret};
use serde_json::{Value, json};
use sha2::Sha512;

use common::{DATE, check_vector, hex, write_vector};
use common_keys::{data_json, hkdf_sha512};

/// The two worked examples printed in PROTOCOL 6.1, copied from the text.
const PROTOCOL_EXAMPLE_0_0: &str = "6e6973636f612f76312f000000002f000000002f6d6c64736138372f7869";
const PROTOCOL_EXAMPLE_1_2: &str = "6e6973636f612f76312f000000012f000000022f656432353531392f73656564";

const SALT: &[u8] = b"NISCOA-KDF-V1";

/// (account_index, generation, label) triples of `derive/info`.
fn info_triples() -> Vec<(u32, u32, &'static str)> {
    vec![
        (0, 0, LABEL_MLDSA87),
        (1, 2, LABEL_ED25519),
        (0, 0, LABEL_ED25519),
        (0, 0, LABEL_SLHDSA),
        (0, 1, LABEL_MLDSA87),
        (1, 0, LABEL_SLHDSA),
        (0x0102_0304, 0x0506_0708, LABEL_MLDSA87),
        (0x7fff_ffff, 0x8000_0000, LABEL_ED25519),
        (0xffff_ffff, 0xffff_ffff, LABEL_MLDSA87),
        (0xffff_ffff, 0xffff_ffff, LABEL_ED25519),
        (0xffff_ffff, 0xffff_ffff, LABEL_SLHDSA),
    ]
}

fn info_vector() -> Value {
    let cases: Vec<Value> = info_triples()
        .into_iter()
        .map(|(index, generation, label)| {
            let bytes = info(index, generation, label);
            json!({
                "account_index": index,
                "generation": generation,
                "label": label,
                "length": bytes.len(),
                "info": hex(&bytes),
            })
        })
        .collect();
    json!({
        "name": "derive/info",
        "protocol": "PROTOCOL 6.1 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "the two worked examples printed in PROTOCOL 6.1",
            "Python struct.pack('>I', ...) (tests/crosscheck/keys.py)",
        ],
        "cases": cases,
    })
}

#[test]
fn info_frozen() {
    check_vector("derive/info", &info_vector());
}

#[test]
#[ignore = "writes tests/vectors/derive.info.json when NISCOA_WRITE_VECTORS=1"]
fn write_info() {
    write_vector("derive/info", &info_vector());
}

#[test]
fn info_matches_the_protocol_examples() {
    let a = info(0, 0, LABEL_MLDSA87);
    assert_eq!(hex(&a), PROTOCOL_EXAMPLE_0_0);
    assert_eq!(a.len(), 30);
    let b = info(1, 2, LABEL_ED25519);
    assert_eq!(hex(&b), PROTOCOL_EXAMPLE_1_2);
    assert_eq!(b.len(), 32);
    assert_eq!(info(0, 0, LABEL_SLHDSA).len(), 41);
}

#[test]
fn info_layout_by_hand() {
    // "niscoa/v1/" || index BE || "/" || generation BE || "/" || label. No other bytes.
    for (index, generation, label) in info_triples() {
        let mut expected = b"niscoa/v1/".to_vec();
        expected.extend_from_slice(&index.to_be_bytes());
        expected.push(b'/');
        expected.extend_from_slice(&generation.to_be_bytes());
        expected.push(b'/');
        expected.extend_from_slice(label.as_bytes());
        assert_eq!(info(index, generation, label), expected);
    }
}

#[test]
fn labels_are_the_protocol_strings() {
    assert_eq!(LABEL_MLDSA87, "mldsa87/xi");
    assert_eq!(LABEL_ED25519, "ed25519/seed");
    assert_eq!(LABEL_SLHDSA, "slhdsa-sha2-256s/seed");
}

/// A 64-byte seed `00 01 .. 3f`.
fn counting_seed() -> [u8; 64] {
    common::counting(0, 64).try_into().unwrap()
}

/// The account secret built from an HKDF that does not use the `hkdf` crate.
fn account_by_hand(seed: &[u8; 64], index: u32, generation: u32) -> AccountSecret {
    let mut secret = hkdf_sha512(SALT, seed, &info(index, generation, LABEL_MLDSA87), 32);
    secret.extend(hkdf_sha512(
        SALT,
        seed,
        &info(index, generation, LABEL_ED25519),
        32,
    ));
    AccountSecret::from_seed(&secret.try_into().unwrap())
}

fn recovery_by_hand(seed: &[u8; 64], index: u32, generation: u32) -> RecoverySecret {
    let secret = hkdf_sha512(SALT, seed, &info(index, generation, LABEL_SLHDSA), 96);
    RecoverySecret::from_seed(&secret.try_into().unwrap())
}

#[test]
fn account_secret_is_the_hkdf_chain_of_protocol_6_1() {
    let seeds = [counting_seed(), [0u8; 64], [0xff; 64]];
    for seed in &seeds {
        for (index, generation) in [(0, 0), (0, 1), (1, 0), (u32::MAX, u32::MAX)] {
            assert_eq!(
                account_secret(seed, index, generation).public_key(),
                account_by_hand(seed, index, generation).public_key(),
                "index {index}, generation {generation}"
            );
        }
    }
}

#[test]
fn recovery_secret_is_the_hkdf_chain_of_protocol_6_1() {
    let seed = counting_seed();
    for (index, generation) in [(0, 0), (0, 1), (7, 3)] {
        let derived = recovery_secret(&seed, index, generation);
        let by_hand = recovery_by_hand(&seed, index, generation);
        assert_eq!(derived.public_key(), by_hand.public_key());
        assert_eq!(derived.commitment(), by_hand.commitment());
    }
}

#[test]
fn every_input_changes_the_keys() {
    let seed = counting_seed();
    let mut other = seed;
    other[63] ^= 1;
    let base = account_secret(&seed, 0, 0).public_key();
    assert_eq!(account_secret(&seed, 0, 0).public_key(), base, "deterministic");
    for changed in [
        account_secret(&other, 0, 0).public_key(),
        account_secret(&seed, 1, 0).public_key(),
        account_secret(&seed, 0, 1).public_key(),
    ] {
        assert_ne!(changed, base);
    }
    let base = recovery_secret(&seed, 0, 0).public_key();
    for changed in [
        recovery_secret(&other, 0, 0).public_key(),
        recovery_secret(&seed, 1, 0).public_key(),
        recovery_secret(&seed, 0, 1).public_key(),
    ] {
        assert_ne!(changed, base);
    }
}

#[test]
fn the_two_account_halves_are_separate_outputs() {
    // PROTOCOL 11: the ML-DSA and Ed25519 keys come from separate HKDF outputs, so a leak of one
    // does not reveal the other. The halves of the public key must equal keys built from those
    // outputs alone.
    let seed = counting_seed();
    let xi = hkdf_sha512(SALT, &seed, &info(0, 0, LABEL_MLDSA87), 32);
    let ed = hkdf_sha512(SALT, &seed, &info(0, 0, LABEL_ED25519), 32);
    assert_ne!(xi, ed);
    let pk = account_secret(&seed, 0, 0).public_key();
    let ed_pk = ed25519_dalek::SigningKey::from_bytes(&ed.clone().try_into().unwrap())
        .verifying_key()
        .to_bytes();
    assert_eq!(&pk.as_bytes()[2592..], &ed_pk[..]);
    let mut zero_ed = xi.clone();
    zero_ed.extend_from_slice(&[0u8; 32]);
    let ml_only = AccountSecret::from_seed(&zero_ed.try_into().unwrap()).public_key();
    assert_eq!(&pk.as_bytes()[..2592], &ml_only.as_bytes()[..2592]);
}

#[test]
fn debug_of_derived_secrets_is_the_type_name() {
    let seed = counting_seed();
    assert_eq!(format!("{:?}", account_secret(&seed, 0, 0)), "AccountSecret");
    assert_eq!(format!("{:#?}", recovery_secret(&seed, 0, 0)), "RecoverySecret");
}

/// Wycheproof `hkdf_sha512_test.json` through the pinned `hkdf` and through the independent HKDF
/// of `common_keys`, so the second implementation is itself checked against published data.
#[test]
fn wycheproof_hkdf_sha512() {
    let file = data_json("wycheproof/hkdf_sha512_test.json");
    assert_eq!(file["algorithm"], "HKDF-SHA-512");
    let mut valid = 0;
    let mut invalid = 0;
    for group in file["testGroups"].as_array().unwrap() {
        for t in group["tests"].as_array().unwrap() {
            let id = &t["tcId"];
            let ikm = common::hex_of(t, "ikm");
            let salt = common::hex_of(t, "salt");
            let info = common::hex_of(t, "info");
            let size = usize::try_from(t["size"].as_u64().unwrap()).unwrap();
            let hk = Hkdf::<Sha512>::new(Some(&salt), &ikm);
            let mut okm = vec![0u8; size];
            match t["result"].as_str().unwrap() {
                "valid" => {
                    hk.expand(&info, &mut okm).unwrap();
                    assert_eq!(hex(&okm), t["okm"].as_str().unwrap(), "tcId {id}");
                    assert_eq!(hkdf_sha512(&salt, &ikm, &info, size), okm, "tcId {id}");
                    valid += 1;
                }
                "invalid" => {
                    assert!(hk.expand(&info, &mut okm).is_err(), "tcId {id}");
                    invalid += 1;
                }
                other => panic!("tcId {id}: result {other}"),
            }
        }
    }
    assert_eq!((valid, invalid), (80, 3));
    assert_eq!(file["numberOfTests"], valid + invalid);
}

/// PROTOCOL 12 reserves the HKDF label of the X-Wing KEM. Nothing in this crate derives with it,
/// and the crate has no KEM dependency (ARCHITECTURE 3.2, MUST NOT).
#[test]
fn no_reserved_label_and_no_kem() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let derive = std::fs::read_to_string(root.join("src/derive.rs")).unwrap();
    for word in ["xwing", "x-wing", "kem"] {
        assert!(
            !derive.to_lowercase().contains(word),
            "src/derive.rs mentions {word}"
        );
    }
    let manifest: Vec<String> = std::fs::read_to_string(root.join("Cargo.toml"))
        .unwrap()
        .lines()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.starts_with('#'))
        .collect();
    for dep in ["ml-kem", "x-wing", "kem ", "kem=", "x25519-dalek"] {
        assert!(
            !manifest.iter().any(|l| l.starts_with(dep)),
            "Cargo.toml declares {dep}"
        );
    }
}

#[test]
fn upstream_copies_of_the_keys_slice_are_unchanged() {
    common_keys::check_upstream_copies();
}

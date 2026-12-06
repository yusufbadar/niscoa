//! The recovery key (PROTOCOL 4, 5): the public side of `recovery/kat` and `recovery/reject`. The
//! signer side is checked in `src/kat_tests.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use niscoa_crypto::{RecoveryPublicKey, RecoverySecret, recovery_commit, sha3_256};
use serde_json::Value;
use slh_dsa::{Sha2_256s, Signature, VerifyingKey};

use common::{data_json, hex_of, kat_messages, load_vector, str_of, unhex};

fn slh_verify(pk: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    let Ok(vk) = VerifyingKey::<Sha2_256s>::try_from(pk) else {
        return false;
    };
    let Ok(sig) = Signature::<Sha2_256s>::try_from(sig) else {
        return false;
    };
    vk.try_verify_with_context(msg, ctx, &sig).is_ok()
}

fn keygen_case(tc_id: u64) -> Value {
    let f = data_json("acvp-slhdsa/keyGen.json");
    f["testGroups"][0]["tests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tcId"] == tc_id)
        .unwrap()
        .clone()
}

#[test]
fn kat_public_side() {
    let v = load_vector("recovery/kat");
    let c = &v["cases"][0];
    let acvp = keygen_case(81);
    let seed: [u8; 96] = hex_of(c, "seed").try_into().unwrap();
    assert_eq!(seed[..32], hex_of(&acvp, "skSeed")[..]);
    assert_eq!(seed[32..64], hex_of(&acvp, "skPrf")[..]);
    assert_eq!(seed[64..], hex_of(&acvp, "pkSeed")[..]);
    let secret = RecoverySecret::from_seed(&seed);
    let pk = secret.public_key();
    assert_eq!(pk.as_bytes(), &hex_of(c, "public_key")[..]);
    assert_eq!(
        pk.as_bytes(),
        &hex_of(&acvp, "pk")[..],
        "the published ACVP public key"
    );
    assert_eq!(secret.commitment().to_string(), str_of(c, "recovery_commit"));
    assert_eq!(recovery_commit(&pk), secret.commitment());
    assert_eq!(recovery_commit(&pk), sha3_256(&[b"NISCOA-REC-V1", pk.as_bytes()]));
    assert_eq!(format!("{secret:?}"), "RecoverySecret");

    let account_pk = hex_of(&load_vector("composite/account-kat")["cases"][0], "public_key");
    let msg = hex_of(c, "message");
    assert_eq!(
        msg,
        kat_messages::recovery_rotate_body(&account_pk),
        "hand-built NCE"
    );
    let sig = hex_of(c, "signature");
    assert_eq!(sig.len(), 29792);
    assert_eq!(str_of(c, "ctx"), "niscoa/recover/v1");
    assert!(slh_verify(pk.as_bytes(), &msg, b"niscoa/recover/v1", &sig));
    assert!(!slh_verify(pk.as_bytes(), &msg, b"", &sig));
}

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
    out
}

#[test]
fn reject_public_side() {
    let kat = load_vector("recovery/kat");
    let k = &kat["cases"][0];
    let (pk, msg, sig) = (
        hex_of(k, "public_key"),
        hex_of(k, "message"),
        hex_of(k, "signature"),
    );
    let v = load_vector("recovery/reject");
    let cases = v["cases"].as_array().unwrap();
    for c in cases {
        let pk = mutate(&pk, &c["public_key"]);
        let sig = mutate(&sig, &c["signature"]);
        assert!(
            !slh_verify(&pk, &msg, str_of(c, "ctx").as_bytes(), &sig),
            "{}",
            str_of(c, "case")
        );
        assert_eq!(c["verify"], false);
    }
    let names: Vec<&str> = cases.iter().map(|c| str_of(c, "case")).collect();
    for kind in [
        "wrong signature length",
        "wrong key length",
        "tampered signature",
        "wrong ctx",
    ] {
        assert!(names.iter().any(|n| n.starts_with(kind)), "{kind}");
    }
    // The commitment case: the other key is the ACVP key of tcId 82, and its commitment differs.
    let m = &v["commitment_mismatch"];
    let other = RecoveryPublicKey::from_bytes(&hex_of(m, "recovery_pk")).unwrap();
    assert_eq!(other.as_bytes(), &hex_of(&keygen_case(82), "pk")[..]);
    assert_eq!(
        recovery_commit(&other).to_string(),
        str_of(m, "recovery_commit_of_pk")
    );
    assert_eq!(str_of(m, "stored_recovery_commit"), str_of(k, "recovery_commit"));
    assert_ne!(
        str_of(m, "recovery_commit_of_pk"),
        str_of(m, "stored_recovery_commit")
    );
}

//! NIST ACVP conformance of the pinned `ml-dsa` and `slh-dsa`, on the external, pure interface with a
//! context string, which is the interface PROTOCOL 3 and 4 use. The data are copied subsets of the
//! ACVP-Server JSON files (`tests/data/acvp-*`, `tests/data/sources.json`). PROTOCOL 13 does not name
//! ACVP: these tests are dependency conformance data that anchor the KAT keys.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, MlDsa65, MlDsa87, MlDsaParams, Signature,
    VerifyingKey,
};
use niscoa_crypto::{AccountSecret, RecoverySecret, SessionSecret};
use serde_json::Value;
use slh_dsa::Sha2_256s;

use common::{data_json, hex_of, str_of};

/// A generator that hands out one fixed `rnd`, as the randomized ACVP tests give it.
struct FixedRnd([u8; 32]);

impl rand_core::TryRng for FixedRnd {
    type Error = core::convert::Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        unreachable!("ml-dsa draws rnd with try_fill_bytes")
    }
    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        unreachable!("ml-dsa draws rnd with try_fill_bytes")
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        dst.copy_from_slice(&self.0);
        Ok(())
    }
}

impl rand_core::TryCryptoRng for FixedRnd {}

fn groups(rel: &str) -> Vec<Value> {
    data_json(rel)["testGroups"].as_array().unwrap().clone()
}

fn tests(g: &Value) -> Vec<Value> {
    g["tests"].as_array().unwrap().clone()
}

// ---- ML-DSA --------------------------------------------------------------------------------------

#[allow(deprecated)] // to_expanded: the ACVP keyGen files give the expanded secret key
fn mldsa_keygen<P: MlDsaParams>(t: &Value) {
    let seed: [u8; 32] = hex_of(t, "seed").try_into().unwrap();
    let sk = ExpandedSigningKey::<P>::from_seed(&seed.into());
    assert_eq!(
        sk.verifying_key().encode().as_slice(),
        &hex_of(t, "pk")[..],
        "tcId {}",
        t["tcId"]
    );
    assert_eq!(
        sk.to_expanded().as_slice(),
        &hex_of(t, "sk")[..],
        "tcId {}",
        t["tcId"]
    );
}

#[test]
fn mldsa_keygen_vectors() {
    let mut n = 0;
    for g in groups("acvp-mldsa/keyGen.json") {
        for t in tests(&g) {
            let seed = hex_of(&t, "seed");
            let mut composite = [0x5au8; 64];
            composite[..32].copy_from_slice(&seed);
            match str_of(&g, "parameterSet") {
                "ML-DSA-65" => {
                    mldsa_keygen::<MlDsa65>(&t);
                    let pk = SessionSecret::from_seed(&composite).public_key();
                    assert_eq!(pk.as_bytes()[..1952], hex_of(&t, "pk")[..]);
                }
                "ML-DSA-87" => {
                    mldsa_keygen::<MlDsa87>(&t);
                    let pk = AccountSecret::from_seed(&composite).public_key();
                    assert_eq!(pk.as_bytes()[..2592], hex_of(&t, "pk")[..]);
                }
                other => panic!("{other}"),
            }
            n += 1;
        }
    }
    assert_eq!(n, 6);
}

fn mldsa_siggen<P: MlDsaParams>(g: &Value, t: &Value) {
    assert_eq!(str_of(g, "signatureInterface"), "external");
    assert_eq!(str_of(g, "preHash"), "pure");
    let seed: [u8; 32] = hex_of(t, "seed").try_into().unwrap();
    let sk = ExpandedSigningKey::<P>::from_seed(&seed.into());
    assert_eq!(sk.verifying_key().encode().as_slice(), &hex_of(t, "pk")[..]);
    // The deterministic variant is the randomized one with rnd = 32 zero bytes (FIPS 204 Algorithm 2).
    let rnd: [u8; 32] = if g["deterministic"] == true {
        [0; 32]
    } else {
        hex_of(t, "rnd").try_into().unwrap()
    };
    let sig = sk
        .sign_randomized(&hex_of(t, "message"), &hex_of(t, "context"), &mut FixedRnd(rnd))
        .unwrap();
    assert_eq!(
        sig.encode().as_slice(),
        &hex_of(t, "signature")[..],
        "tcId {}",
        t["tcId"]
    );
}

#[test]
fn mldsa_siggen_vectors() {
    let mut n = 0;
    for g in groups("acvp-mldsa/sigGen-tr1.json") {
        for t in tests(&g) {
            match str_of(&g, "parameterSet") {
                "ML-DSA-65" => mldsa_siggen::<MlDsa65>(&g, &t),
                "ML-DSA-87" => mldsa_siggen::<MlDsa87>(&g, &t),
                other => panic!("{other}"),
            }
            n += 1;
        }
    }
    assert_eq!(n, 12);
}

fn mldsa_sigver<P: MlDsaParams>(t: &Value) -> bool {
    let pk = hex_of(t, "pk");
    let sig = hex_of(t, "signature");
    let Ok(pk) = <&EncodedVerifyingKey<P>>::try_from(&pk[..]) else {
        return false;
    };
    let Ok(sig) = <&EncodedSignature<P>>::try_from(&sig[..]) else {
        return false;
    };
    let Some(sig) = Signature::<P>::decode(sig) else {
        return false;
    };
    VerifyingKey::<P>::decode(pk).verify_with_context(&hex_of(t, "message"), &hex_of(t, "context"), &sig)
}

#[test]
fn mldsa_sigver_vectors() {
    let mut n = 0;
    for g in groups("acvp-mldsa/sigVer.json") {
        for t in tests(&g) {
            let ok = match str_of(&g, "parameterSet") {
                "ML-DSA-65" => mldsa_sigver::<MlDsa65>(&t),
                "ML-DSA-87" => mldsa_sigver::<MlDsa87>(&t),
                other => panic!("{other}"),
            };
            assert_eq!(
                ok,
                t["testPassed"] == true,
                "tcId {} ({})",
                t["tcId"],
                str_of(&t, "reason")
            );
            n += 1;
        }
    }
    assert_eq!(n, 10);
}

// ---- SLH-DSA-SHA2-256s ---------------------------------------------------------------------------

#[test]
fn slhdsa_keygen_vectors() {
    let g = &groups("acvp-slhdsa/keyGen.json")[0];
    assert_eq!(str_of(g, "parameterSet"), "SLH-DSA-SHA2-256s");
    let all = tests(g);
    assert_eq!(all.len(), 10);
    for t in &all {
        let sk = slh_dsa::SigningKey::<Sha2_256s>::slh_keygen_internal(
            &hex_of(t, "skSeed"),
            &hex_of(t, "skPrf"),
            &hex_of(t, "pkSeed"),
        );
        assert_eq!(
            sk.to_bytes().as_slice(),
            &hex_of(t, "sk")[..],
            "tcId {}",
            t["tcId"]
        );
        let vk: &slh_dsa::VerifyingKey<Sha2_256s> = sk.as_ref();
        assert_eq!(
            vk.to_bytes().as_slice(),
            &hex_of(t, "pk")[..],
            "tcId {}",
            t["tcId"]
        );
    }
    // Through the crate: RecoverySecret takes SK.seed || SK.prf || PK.seed.
    for t in all.iter().take(3) {
        let mut seed = [0u8; 96];
        seed[..32].copy_from_slice(&hex_of(t, "skSeed"));
        seed[32..64].copy_from_slice(&hex_of(t, "skPrf"));
        seed[64..].copy_from_slice(&hex_of(t, "pkSeed"));
        assert_eq!(
            RecoverySecret::from_seed(&seed).public_key().as_bytes(),
            &hex_of(t, "pk")[..]
        );
    }
}

#[test]
fn slhdsa_siggen_vectors() {
    let g = &groups("acvp-slhdsa/sigGen.json")[0];
    assert_eq!(str_of(g, "parameterSet"), "SLH-DSA-SHA2-256s");
    assert_eq!(g["deterministic"], false);
    assert_eq!(str_of(g, "signatureInterface"), "external");
    assert_eq!(str_of(g, "preHash"), "pure");
    for t in tests(g) {
        let sk = slh_dsa::SigningKey::<Sha2_256s>::try_from(&hex_of(&t, "sk")[..]).unwrap();
        let addrnd = hex_of(&t, "additionalRandomness");
        let sig = sk
            .try_sign_with_context(&hex_of(&t, "message"), &hex_of(&t, "context"), Some(&addrnd))
            .unwrap();
        assert_eq!(sig.to_vec(), hex_of(&t, "signature"), "tcId {}", t["tcId"]);
    }
}

#[test]
fn slhdsa_sigver_vectors() {
    let g = &groups("acvp-slhdsa/sigVer.json")[0];
    assert_eq!(str_of(g, "parameterSet"), "SLH-DSA-SHA2-256s");
    let all = tests(g);
    assert_eq!(all.len(), 7);
    for t in all {
        let vk = slh_dsa::VerifyingKey::<Sha2_256s>::try_from(&hex_of(&t, "pk")[..]).unwrap();
        let ok = slh_dsa::Signature::<Sha2_256s>::try_from(&hex_of(&t, "signature")[..]).is_ok_and(|sig| {
            vk.try_verify_with_context(&hex_of(&t, "message"), &hex_of(&t, "context"), &sig)
                .is_ok()
        });
        assert_eq!(
            ok,
            t["testPassed"] == true,
            "tcId {} ({})",
            t["tcId"],
            str_of(&t, "reason")
        );
    }
}

//! Differential tests against the second implementations `fips204` and `fips205` (ARCHITECTURE 3.2):
//! the same seed gives the same public key, a signature made by one verifies in the other in both
//! directions, the same randomness gives the same bytes, and malformed keys and signatures are
//! rejected by both. Covers ML-DSA-87, ML-DSA-65 and SLH-DSA-SHA2-256s, the frozen KATs, and the
//! Wycheproof ML-DSA verification vectors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
#![allow(deprecated)] // fips205 sign_internal and verify_internal: the hand-built FIPS 205 prefix

mod common;

use fips204::traits::{KeyGen as _, SerDes as _, Signer as _, Verifier as _};
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, MlDsa65, MlDsa87, MlDsaParams, Signature,
    VerifyingKey,
};
use niscoa_crypto::{MlDsaSet, composite_verify};
use slh_dsa::Sha2_256s;

use common::{data_json, hex_of, load_vector, str_of, unhex};

/// One fixed `rnd` for ml-dsa.
struct FixedRnd([u8; 32]);

impl rand_core::TryRng for FixedRnd {
    type Error = core::convert::Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        unreachable!()
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        dst.copy_from_slice(&self.0);
        Ok(())
    }
}

impl rand_core::TryCryptoRng for FixedRnd {}

/// Fixed bytes for fips205 (rand_core 0.6, re-exported by fips205).
struct Fixed6(Vec<u8>);

impl fips205::RngCore for Fixed6 {
    fn next_u32(&mut self) -> u32 {
        unreachable!()
    }
    fn next_u64(&mut self) -> u64 {
        unreachable!()
    }
    fn fill_bytes(&mut self, dst: &mut [u8]) {
        self.try_fill_bytes(dst).unwrap();
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), fips205::RngError> {
        let rest = self.0.split_off(dst.len());
        dst.copy_from_slice(&self.0);
        self.0 = rest;
        Ok(())
    }
}

impl fips205::CryptoRng for Fixed6 {}

fn ml_verify<P: MlDsaParams>(pk: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    let Ok(pk) = <&EncodedVerifyingKey<P>>::try_from(pk) else {
        return false;
    };
    let Ok(sig) = <&EncodedSignature<P>>::try_from(sig) else {
        return false;
    };
    let Some(sig) = Signature::<P>::decode(sig) else {
        return false;
    };
    VerifyingKey::<P>::decode(pk).verify_with_context(msg, ctx, &sig)
}

macro_rules! fips204_verify {
    ($module:ident, $pk:expr, $msg:expr, $ctx:expr, $sig:expr) => {{
        use fips204::$module as m;
        match (
            <[u8; m::PK_LEN]>::try_from($pk),
            <[u8; m::SIG_LEN]>::try_from($sig),
        ) {
            (Ok(pk), Ok(sig)) => m::PublicKey::try_from_bytes(pk).is_ok_and(|pk| pk.verify($msg, &sig, $ctx)),
            _ => false,
        }
    }};
}

// ---- ML-DSA: key generation, signing with the same rnd, both directions ---------------------------

macro_rules! mldsa_round_trip {
    ($name:ident, $module:ident, $P:ty) => {
        #[test]
        fn $name() {
            use fips204::$module as m;
            for i in 0u8..4 {
                let xi = [i.wrapping_mul(37).wrapping_add(1); 32];
                let rnd = [i.wrapping_add(0x70); 32];
                let msg = vec![i; 100 + usize::from(i)];
                let ctx = b"NISCOA-V1-test-label-of-32-bytes";
                let (fpk, fsk) = m::KG::keygen_from_seed(&xi);
                let sk = ExpandedSigningKey::<$P>::from_seed(&xi.into());
                let pk = sk.verifying_key().encode();
                assert_eq!(
                    pk.as_slice(),
                    &fpk.clone().into_bytes()[..],
                    "same public key"
                );
                let ours = sk
                    .sign_randomized(&msg, ctx, &mut FixedRnd(rnd))
                    .unwrap()
                    .encode();
                let theirs = fsk.try_sign_with_seed(&rnd, &msg, ctx).unwrap();
                assert_eq!(ours.as_slice(), &theirs[..], "same rnd, same signature");
                assert!(
                    fips204_verify!($module, &pk[..], &msg, ctx, &ours[..]),
                    "ml-dsa signature verifies in fips204"
                );
                assert!(
                    ml_verify::<$P>(&pk, &msg, ctx, &theirs),
                    "fips204 signature verifies in ml-dsa"
                );
                // Malformed signatures: both reject.
                for (k, sig) in malformed(&ours).into_iter().enumerate() {
                    assert!(!ml_verify::<$P>(&pk, &msg, ctx, &sig), "case {k}");
                    assert!(
                        !fips204_verify!($module, &pk[..], &msg, ctx, &sig[..]),
                        "case {k}"
                    );
                }
                // A changed key: both reject.
                let mut bad_pk = pk.to_vec();
                bad_pk[40] ^= 1;
                assert!(!ml_verify::<$P>(&bad_pk, &msg, ctx, &ours));
                assert!(!fips204_verify!($module, &bad_pk[..], &msg, ctx, &ours[..]));
                assert!(!ml_verify::<$P>(&pk[..pk.len() - 1], &msg, ctx, &ours));
                assert!(!fips204_verify!(
                    $module,
                    &pk[..pk.len() - 1],
                    &msg,
                    ctx,
                    &ours[..]
                ));
            }
        }
    };
}

/// Truncated, extended and bit-flipped copies of a signature (c_tilde, z, hint and the last byte).
fn malformed(sig: &[u8]) -> Vec<Vec<u8>> {
    let n = sig.len();
    let mut out = vec![sig[..n - 1].to_vec(), [sig, &[0]].concat(), Vec::new()];
    for i in [0, 40, n / 2, n - 90, n - 1] {
        let mut s = sig.to_vec();
        s[i] ^= 0x01;
        out.push(s);
    }
    // The hint counters at the end set out of order.
    let mut s = sig.to_vec();
    s[n - 1] = 0xff;
    out.push(s);
    out
}

mldsa_round_trip!(mldsa87_both_directions, ml_dsa_87, MlDsa87);
mldsa_round_trip!(mldsa65_both_directions, ml_dsa_65, MlDsa65);

// ---- The frozen composite KATs: fips204 gives the same ML-DSA half --------------------------------

fn kat_against_fips204(name: &str) {
    let v = load_vector(name);
    let c = &v["cases"][0];
    let xi: [u8; 32] = hex_of(c, "xi").try_into().unwrap();
    let rnd: [u8; 32] = hex_of(c, "rnd").try_into().unwrap();
    let mp = hex_of(c, "m_prime");
    let label = str_of(c, "label").as_bytes();
    let pk = hex_of(c, "public_key");
    let sig = hex_of(c, "signature");
    match label {
        common::LABEL_ACCOUNT => {
            use fips204::ml_dsa_87 as m;
            let (fpk, fsk) = m::KG::keygen_from_seed(&xi);
            assert_eq!(&fpk.into_bytes()[..], &pk[..2592]);
            assert_eq!(
                &fsk.try_sign_with_seed(&rnd, &mp, label).unwrap()[..],
                &sig[..4627]
            );
            assert!(fips204_verify!(ml_dsa_87, &pk[..2592], &mp, label, &sig[..4627]));
        }
        common::LABEL_SESSION => {
            use fips204::ml_dsa_65 as m;
            let (fpk, fsk) = m::KG::keygen_from_seed(&xi);
            assert_eq!(&fpk.into_bytes()[..], &pk[..1952]);
            assert_eq!(
                &fsk.try_sign_with_seed(&rnd, &mp, label).unwrap()[..],
                &sig[..3309]
            );
            assert!(fips204_verify!(ml_dsa_65, &pk[..1952], &mp, label, &sig[..3309]));
        }
        _ => panic!("label"),
    }
}

#[test]
fn account_kat_against_fips204() {
    kat_against_fips204("composite/account-kat");
}

#[test]
fn session_kat_against_fips204() {
    kat_against_fips204("composite/session-kat");
}

#[test]
fn reject_vector_ml_dsa_halves_fail_in_fips204() {
    let kat = load_vector("composite/account-kat");
    let k = &kat["cases"][0];
    let (pk, mp, sig) = (
        hex_of(k, "public_key"),
        hex_of(k, "m_prime"),
        hex_of(k, "signature"),
    );
    let v = load_vector("composite/reject");
    let mut checked = 0;
    let mut valid = 0;
    let mut session = 0;
    for c in v["cases"].as_array().unwrap() {
        let op = &c["signature"];
        if str_of(c, "set") == "MlDsa65" {
            // A valid signature by the composite/session-kat key under the session label and a ctx
            // that is not a session row. Both implementations accept its ML-DSA-65 half under its
            // own M'. Only the closed list of PROTOCOL 3.2 refuses it.
            let skat = load_vector("composite/session-kat");
            let spk = hex_of(&skat["cases"][0], "public_key");
            assert_eq!(
                c["public_key"]["replace_from"]["hex"].as_str().unwrap(),
                common::hex(&spk)
            );
            let s = unhex(op["replace_from"]["hex"].as_str().unwrap());
            let label = str_of(c, "label").as_bytes();
            assert_eq!(label, common::LABEL_SESSION);
            let own = common::m_prime(label, str_of(c, "ctx").as_bytes(), &hex_of(k, "message"));
            assert!(fips204_verify!(ml_dsa_65, &spk[..1952], &own, label, &s[..3309]));
            assert!(ml_verify::<MlDsa65>(&spk[..1952], &own, label, &s[..3309]));
            session += 1;
            continue;
        }
        let touches_ml = op.get("xor").is_some_and(|x| x["index"].as_u64().unwrap() < 4627)
            || op.get("replace_from").is_some_and(|r| r["index"] == 0);
        if !touches_ml {
            continue;
        }
        let mut s = sig.clone();
        if let Some(x) = op.get("xor") {
            s[x["index"].as_u64().unwrap() as usize] ^= x["mask"].as_u64().unwrap() as u8;
        }
        if let Some(r) = op.get("replace_from") {
            let bytes = unhex(r["hex"].as_str().unwrap());
            s[..bytes.len()].copy_from_slice(&bytes);
        }
        assert!(
            !fips204_verify!(ml_dsa_87, &pk[..2592], &mp, common::LABEL_ACCOUNT, &s[..4627]),
            "{}",
            str_of(c, "case")
        );
        assert!(!ml_verify::<MlDsa87>(
            &pk[..2592],
            &mp,
            common::LABEL_ACCOUNT,
            &s[..4627]
        ));
        let label = str_of(c, "label").as_bytes();
        if label != common::LABEL_ACCOUNT
            && op["replace_from"]["hex"].as_str().map(str::len) == Some(2 * 4691)
        {
            // A valid signature under a label outside the list: both implementations accept its
            // ML-DSA half under its own M'. Only the closed list of PROTOCOL 3.2 refuses it.
            let own = common::m_prime(label, str_of(c, "ctx").as_bytes(), &hex_of(k, "message"));
            assert!(fips204_verify!(ml_dsa_87, &pk[..2592], &own, label, &s[..4627]));
            assert!(ml_verify::<MlDsa87>(&pk[..2592], &own, label, &s[..4627]));
            valid += 1;
        }
        checked += 1;
    }
    assert_eq!((checked, valid, session), (5, 2, 1));
}

// ---- Wycheproof ML-DSA verification vectors through both implementations -------------------------

fn wycheproof_mldsa<P: MlDsaParams>(file: &str, both: impl Fn(&[u8], &[u8], &[u8], &[u8]) -> bool) {
    let w = data_json(file);
    let mut counts = [0usize; 2];
    for g in w["testGroups"].as_array().unwrap() {
        let pk = unhex(str_of(g, "publicKey"));
        for t in g["tests"].as_array().unwrap() {
            let msg = unhex(str_of(t, "msg"));
            let ctx = t
                .get("ctx")
                .map(|c| unhex(c.as_str().unwrap()))
                .unwrap_or_default();
            let sig = unhex(str_of(t, "sig"));
            let ours = ml_verify::<P>(&pk, &msg, &ctx, &sig);
            let theirs = both(&pk, &msg, &ctx, &sig);
            let want = match str_of(t, "result") {
                "valid" => true,
                "invalid" => false,
                other => panic!("{other}"),
            };
            assert_eq!(ours, want, "{file} tcId {} {}", t["tcId"], str_of(t, "comment"));
            assert_eq!(
                theirs,
                want,
                "fips204: {file} tcId {} {}",
                t["tcId"],
                str_of(t, "comment")
            );
            counts[usize::from(want)] += 1;
        }
    }
    assert!(counts[0] > 10 && counts[1] > 10, "{counts:?}");
}

#[test]
fn wycheproof_mldsa65() {
    wycheproof_mldsa::<MlDsa65>("wycheproof/mldsa_65_verify_test.json", |pk, msg, ctx, sig| {
        fips204_verify!(ml_dsa_65, pk, msg, ctx, sig)
    });
}

#[test]
fn wycheproof_mldsa87() {
    wycheproof_mldsa::<MlDsa87>("wycheproof/mldsa_87_verify_test.json", |pk, msg, ctx, sig| {
        fips204_verify!(ml_dsa_87, pk, msg, ctx, sig)
    });
}

#[test]
fn composite_verify_follows_the_ml_dsa_half_on_wycheproof_signatures() {
    // A composite whose ML-DSA half is a Wycheproof signature over M': composite_verify can accept
    // only if the ML-DSA half is valid. Here the Ed25519 half is junk, so every case must fail.
    let w = data_json("wycheproof/mldsa_65_verify_test.json");
    let g = &w["testGroups"][0];
    let mut pk = unhex(str_of(g, "publicKey"));
    pk.extend_from_slice(&[0x11; 32]);
    for t in g["tests"].as_array().unwrap() {
        let mut sig = unhex(str_of(t, "sig"));
        sig.extend_from_slice(&[0; 64]);
        assert!(!composite_verify(
            MlDsaSet::MlDsa65,
            b"COMPSIG-MLDSA65-Ed25519-SHA512",
            b"",
            &pk,
            b"m",
            &sig
        ));
    }
}

// ---- SLH-DSA-SHA2-256s ---------------------------------------------------------------------------

fn slh_verify(pk: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    let Ok(vk) = slh_dsa::VerifyingKey::<Sha2_256s>::try_from(pk) else {
        return false;
    };
    let Ok(sig) = slh_dsa::Signature::<Sha2_256s>::try_from(sig) else {
        return false;
    };
    vk.try_verify_with_context(msg, ctx, &sig).is_ok()
}

fn fips205_verify(pk: &[u8], msg: &[u8], ctx: &[u8], sig: &[u8]) -> bool {
    use fips205::slh_dsa_sha2_256s as m;
    use fips205::traits::{SerDes as _, Verifier as _};
    match (<[u8; m::PK_LEN]>::try_from(pk), <[u8; m::SIG_LEN]>::try_from(sig)) {
        (Ok(pk), Ok(sig)) => m::PublicKey::try_from_bytes(pk).is_ok_and(|pk| pk.verify(msg, &sig, ctx)),
        _ => false,
    }
}

/// `0x00 || len(ctx) || ctx || M`: the FIPS 205 Algorithm 22 prefix, built by hand.
fn fips205_prefix(ctx: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut m = vec![0x00, u8::try_from(ctx.len()).unwrap()];
    m.extend_from_slice(ctx);
    m.extend_from_slice(msg);
    m
}

#[test]
fn recovery_kat_against_fips205() {
    use fips205::slh_dsa_sha2_256s as m;
    use fips205::traits::{KeyGen as _, SerDes as _, Signer as _};
    let v = load_vector("recovery/kat");
    let c = &v["cases"][0];
    let seed = hex_of(c, "seed");
    let (sk_seed, rest) = seed.split_at(32);
    let (sk_prf, pk_seed) = rest.split_at(32);
    let (fpk, fsk) = m::KG::keygen_from_seed::<32>(
        &sk_seed.try_into().unwrap(),
        &sk_prf.try_into().unwrap(),
        &pk_seed.try_into().unwrap(),
    );
    let pk = hex_of(c, "public_key");
    assert_eq!(&fpk.clone().into_bytes()[..], &pk[..], "same public key");
    let msg = hex_of(c, "message");
    let addrnd = hex_of(c, "addrnd");
    let sig = hex_of(c, "signature");
    let ctx = str_of(c, "ctx").as_bytes();
    // fips205 external interface with the same addrnd.
    let ext = fsk
        .try_sign_with_rng(&mut Fixed6(addrnd.clone()), &msg, ctx, true)
        .unwrap();
    assert_eq!(&ext[..], &sig[..], "external interface, same addrnd");
    // fips205 internal interface over the hand-built prefix.
    let int = fsk
        .sign_internal(&mut Fixed6(addrnd), &fips205_prefix(ctx, &msg), true)
        .unwrap();
    assert_eq!(
        &int[..],
        &sig[..],
        "internal interface over 0x00 || 0x11 || ctx || M"
    );
    assert!(fips205_verify(&pk, &msg, ctx, &sig));
    assert!(fpk.verify_internal(&fips205_prefix(ctx, &msg), &int));
    assert!(slh_verify(&pk, &msg, ctx, &sig));
}

#[test]
fn slhdsa_both_directions_and_malformed() {
    use fips205::slh_dsa_sha2_256s as m;
    use fips205::traits::{KeyGen as _, SerDes as _, Signer as _};
    let (sk_seed, sk_prf, pk_seed) = ([0x31u8; 32], [0x32u8; 32], [0x33u8; 32]);
    let (fpk, fsk) = m::KG::keygen_from_seed::<32>(&sk_seed, &sk_prf, &pk_seed);
    let sk = slh_dsa::SigningKey::<Sha2_256s>::slh_keygen_internal(&sk_seed, &sk_prf, &pk_seed);
    let vk: &slh_dsa::VerifyingKey<Sha2_256s> = sk.as_ref();
    let pk = vk.to_bytes().to_vec();
    assert_eq!(&fpk.into_bytes()[..], &pk[..]);
    let msg = b"recovery message";
    let ctx = b"niscoa/recover/v1";
    let addrnd = [0x77u8; 32];
    let ours = sk
        .try_sign_with_context(msg, ctx, Some(&addrnd))
        .unwrap()
        .to_vec();
    let theirs = fsk
        .try_sign_with_rng(&mut Fixed6(addrnd.to_vec()), msg, ctx, true)
        .unwrap();
    assert_eq!(ours, theirs.to_vec(), "same addrnd, same signature");
    assert!(fips205_verify(&pk, msg, ctx, &ours));
    assert!(slh_verify(&pk, msg, ctx, &theirs));
    let n = ours.len();
    let mut cases = vec![ours[..n - 1].to_vec(), [&ours[..], &[0]].concat()];
    for i in [0, 31, 32, 1000, 8000, n - 1] {
        let mut s = ours.clone();
        s[i] ^= 0x01;
        cases.push(s);
    }
    for (k, s) in cases.iter().enumerate() {
        assert!(!slh_verify(&pk, msg, ctx, s), "case {k}");
        assert!(!fips205_verify(&pk, msg, ctx, s), "case {k}");
    }
    assert!(!slh_verify(&pk, msg, b"niscoa/tx/v1", &ours));
    assert!(!fips205_verify(&pk, msg, b"niscoa/tx/v1", &ours));
    let mut bad_pk = pk.clone();
    bad_pk[63] ^= 1;
    assert!(!slh_verify(&bad_pk, msg, ctx, &ours));
    assert!(!fips205_verify(&bad_pk, msg, ctx, &ours));
}

#[test]
fn recovery_reject_vector_fails_in_fips205() {
    let kat = load_vector("recovery/kat");
    let k = &kat["cases"][0];
    let (pk, msg, sig) = (
        hex_of(k, "public_key"),
        hex_of(k, "message"),
        hex_of(k, "signature"),
    );
    let v = load_vector("recovery/reject");
    for c in v["cases"].as_array().unwrap() {
        let mut p = pk.clone();
        let mut s = sig.clone();
        for (bytes, op) in [(&mut p, &c["public_key"]), (&mut s, &c["signature"])] {
            if let Some(n) = op.get("truncate_to") {
                bytes.truncate(n.as_u64().unwrap() as usize);
            }
            if let Some(h) = op.get("append") {
                bytes.extend_from_slice(&unhex(h.as_str().unwrap()));
            }
            if let Some(x) = op.get("xor") {
                bytes[x["index"].as_u64().unwrap() as usize] ^= x["mask"].as_u64().unwrap() as u8;
            }
        }
        assert!(
            !fips205_verify(&p, &msg, str_of(c, "ctx").as_bytes(), &s),
            "{}",
            str_of(c, "case")
        );
    }
}

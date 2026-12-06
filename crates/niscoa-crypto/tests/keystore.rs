//! The keystore file (PROTOCOL 6.4): `keystore/decrypt`, `keystore/reject`,
//! `keystore/password-nfkc`, the writer rules, and the upstream data for its primitives (RFC 9106
//! section 5.3, draft-irtf-cfrg-xchacha-03, Wycheproof XChaCha20-Poly1305, Unicode 18.0
//! normalisation tests).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;
mod common_keys;

use argon2::{Algorithm, Argon2, AssociatedData, Params, ParamsBuilder, Version};
use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce, Tag, XChaCha20Poly1305, XNonce};
use niscoa_crypto::OsEntropy;
use niscoa_crypto::keystore::{
    Argon2Params, FILE_LEN, KeystoreError, KeystorePayload, ReaderLimits, open, seal,
};
use niscoa_crypto::nce::{self, NceError};
use proptest::prelude::*;
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use common::{
    DATE, FailingEntropy, FixedEntropy, OddFailingEntropy, check_vector, counting, hex, unhex, write_vector,
};
use common_keys::{chacha20_block, data_json, data_text, hchacha20, hex_block_after};

// ---- the fixed keystore of keystore/decrypt --------------------------------------------------

/// The reader minimum, so that the vectors are fast to check.
const KAT_PARAMS: Argon2Params = Argon2Params {
    m_kib: 19_456,
    t: 2,
    p: 1,
};
const KAT_PASSWORD: &str = "correct horse battery staple";
const KAT_INDEX: u32 = 7;

fn kat_entropy() -> [u8; 32] {
    counting(0xa0, 32).try_into().unwrap()
}

fn kat_salt() -> Vec<u8> {
    counting(0x10, 16)
}

fn kat_nonce() -> Vec<u8> {
    counting(0x40, 24)
}

fn payload(entropy: [u8; 32], account_index: u32) -> KeystorePayload {
    KeystorePayload {
        version: 1,
        entropy: Zeroizing::new(entropy),
        account_index,
    }
}

fn kat_payload() -> KeystorePayload {
    payload(kat_entropy(), KAT_INDEX)
}

/// Salt, then nonce: the order in which `seal` draws them.
fn salt_and_nonce(salt: &[u8], nonce: &[u8]) -> FixedEntropy {
    let mut bytes = salt.to_vec();
    bytes.extend_from_slice(nonce);
    FixedEntropy::new(&bytes)
}

fn kat_file() -> [u8; FILE_LEN] {
    let mut rng = salt_and_nonce(&kat_salt(), &kat_nonce());
    let file = seal(&kat_payload(), KAT_PASSWORD, KAT_PARAMS, &mut rng).unwrap();
    assert_eq!(rng.left(), 0, "seal draws exactly 16 + 24 bytes");
    file
}

/// Argon2id through the pinned crate directly (PROTOCOL 6.4: no secret, no associated data).
fn argon2id_key(password: &[u8], salt: &[u8], params: Argon2Params) -> [u8; 32] {
    let p = Params::new(params.m_kib, params.t, params.p, Some(32)).unwrap();
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(password, salt, &mut key)
        .unwrap();
    key
}

/// Decrypts a v1 file with a known key, without `open`.
fn decrypt_with_key(file: &[u8], key: &[u8; 32]) -> Option<Vec<u8>> {
    let nonce = XNonce::try_from(&file[40..64]).unwrap();
    let tag = Tag::try_from(&file[105..121]).unwrap();
    let mut buf = file[68..105].to_vec();
    XChaCha20Poly1305::new(&Key::from(*key))
        .decrypt_inout_detached(&nonce, &file[..68], buf.as_mut_slice().into(), &tag)
        .ok()?;
    Some(buf)
}

fn assert_kat_payload(p: &KeystorePayload) {
    assert_eq!(p.version, 1);
    assert_eq!(*p.entropy, kat_entropy());
    assert_eq!(p.account_index, KAT_INDEX);
}

fn plaintext_by_hand(version: u8, entropy: &[u8; 32], index: u32) -> Vec<u8> {
    let mut out = vec![version];
    out.extend_from_slice(entropy);
    out.extend_from_slice(&index.to_be_bytes());
    out
}

fn decrypt_vector() -> Value {
    let file = kat_file();
    let key = argon2id_key(KAT_PASSWORD.as_bytes(), &kat_salt(), KAT_PARAMS);
    let plaintext = decrypt_with_key(&file, &key).expect("the KAT file decrypts under its key");
    assert_eq!(
        plaintext,
        plaintext_by_hand(1, &kat_entropy(), KAT_INDEX),
        "NCE(KeystorePayload)"
    );
    json!({
        "name": "keystore/decrypt",
        "protocol": "PROTOCOL 6.4 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "OpenSSL 4.1.1 kdf ARGON2ID (argon2id_key)",
            "Node 26.14.0 crypto.argon2Sync (argon2id_key)",
            "Python transcription of HChaCha20 from draft-irtf-cfrg-xchacha-03 section 2.2, then Node 26.14.0 chacha20-poly1305 with the subkey and nonce 00000000 || nonce[16..24] (plaintext)",
            "Python check of the 121-byte layout and of NCE(KeystorePayload)",
            "tests/crosscheck/keys.py",
        ],
        "cases": [{
            "password": KAT_PASSWORD,
            "password_nfkc_utf8": hex(KAT_PASSWORD.as_bytes()),
            "m_kib": KAT_PARAMS.m_kib,
            "t": KAT_PARAMS.t,
            "p": KAT_PARAMS.p,
            "salt": hex(&kat_salt()),
            "nonce": hex(&kat_nonce()),
            "argon2id_key": hex(&key),
            "plaintext": hex(&plaintext),
            "file": hex(&file),
            "payload": {
                "version": 1,
                "entropy": hex(&kat_entropy()),
                "account_index": KAT_INDEX,
            },
        }],
    })
}

#[test]
fn decrypt_frozen() {
    let v = decrypt_vector();
    check_vector("keystore/decrypt", &v);
    let file = unhex(v["cases"][0]["file"].as_str().unwrap());
    assert_eq!(file.len(), FILE_LEN);
    for limits in [ReaderLimits::Native, ReaderLimits::Browser] {
        assert_kat_payload(&open(&file, KAT_PASSWORD, limits).unwrap());
    }
}

#[test]
#[ignore = "writes tests/vectors/keystore.*.json when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    write_vector("keystore/decrypt", &decrypt_vector());
    write_vector("keystore/reject", &reject_vector());
    write_vector("keystore/password-nfkc", &nfkc_vector());
}

#[test]
fn layout_of_the_kat_file() {
    let file = kat_file();
    assert_eq!(&file[..9], b"NISCOA-KS");
    assert_eq!(file[9], 1, "version");
    assert_eq!(file[10], 1, "kdf Argon2id");
    assert_eq!(&file[11..15], &19_456u32.to_be_bytes());
    assert_eq!(&file[15..19], &2u32.to_be_bytes());
    assert_eq!(&file[19..23], &1u32.to_be_bytes());
    assert_eq!(&file[23..39], &kat_salt()[..]);
    assert_eq!(file[39], 1, "aead XChaCha20-Poly1305");
    assert_eq!(&file[40..64], &kat_nonce()[..]);
    assert_eq!(&file[64..68], &37u32.to_be_bytes());
}

// ---- keystore/reject ---------------------------------------------------------------------------

fn error_name(e: KeystoreError) -> &'static str {
    match e {
        KeystoreError::EmptyPassword => "EmptyPassword",
        KeystoreError::NotAKeystore => "NotAKeystore",
        KeystoreError::Unsupported => "Unsupported",
        KeystoreError::ParamsOutOfRange => "ParamsOutOfRange",
        KeystoreError::BadLength => "BadLength",
        KeystoreError::OutOfMemory => "OutOfMemory",
        KeystoreError::WrongPasswordOrDamaged => "WrongPasswordOrDamaged",
        KeystoreError::Entropy => "Entropy",
    }
}

fn limits_name(l: ReaderLimits) -> &'static str {
    match l {
        ReaderLimits::Native => "Native",
        ReaderLimits::Browser => "Browser",
    }
}

fn limits_of(name: &str) -> ReaderLimits {
    match name {
        "Native" => ReaderLimits::Native,
        "Browser" => ReaderLimits::Browser,
        other => panic!("limits {other}"),
    }
}

fn set_u32(file: &mut [u8], offset: usize, v: u32) {
    file[offset..offset + 4].copy_from_slice(&v.to_be_bytes());
}

struct Case {
    name: &'static str,
    rule: &'static str,
    file: Vec<u8>,
    password: &'static str,
    limits: ReaderLimits,
    error: KeystoreError,
}

const M: usize = 11;
const T: usize = 15;
const P: usize = 19;
const CT_LEN: usize = 64;

/// One case per reader rule of PROTOCOL 6.4, the order of the rules, and a wrong password.
/// The reader checks the file in this order: magic, version, header length, kdf and aead,
/// parameters, `ct_len` and file length, password, then the decryption.
fn reject_cases() -> Vec<Case> {
    use KeystoreError::*;
    use ReaderLimits::*;
    let kat = kat_file().to_vec();
    let with = |f: &dyn Fn(&mut Vec<u8>)| {
        let mut file = kat.clone();
        f(&mut file);
        file
    };
    let case = |name, rule, file, password, limits, error| Case {
        name,
        rule,
        file,
        password,
        limits,
        error,
    };
    let pw = KAT_PASSWORD;
    // A payload of version 2, encrypted under the right key, nonce and AAD.
    let wrong_payload_version = {
        let key = argon2id_key(pw.as_bytes(), &kat_salt(), KAT_PARAMS);
        let mut file = kat.clone();
        let mut buf = plaintext_by_hand(2, &kat_entropy(), KAT_INDEX);
        let nonce = XNonce::try_from(&file[40..64]).unwrap();
        let tag = XChaCha20Poly1305::new(&Key::from(key))
            .encrypt_inout_detached(&nonce, &file[..68], buf.as_mut_slice().into())
            .unwrap();
        file[68..105].copy_from_slice(&buf);
        file[105..].copy_from_slice(&tag);
        file
    };
    vec![
        case("empty file", "magic", vec![], pw, Native, NotAKeystore),
        case(
            "8 bytes of the magic",
            "magic",
            kat[..8].to_vec(),
            pw,
            Native,
            NotAKeystore,
        ),
        case(
            "wrong magic",
            "magic",
            with(&|f| f[0] = b'M'),
            pw,
            Native,
            NotAKeystore,
        ),
        case(
            "lower-case magic",
            "magic",
            with(&|f| f[..9].copy_from_slice(b"niscoa-ks")),
            pw,
            Native,
            NotAKeystore,
        ),
        case(
            "not a keystore and too short",
            "magic before length",
            b"NISCOA".to_vec(),
            pw,
            Native,
            NotAKeystore,
        ),
        case(
            "magic only",
            "file length",
            kat[..9].to_vec(),
            pw,
            Native,
            BadLength,
        ),
        case(
            "version 0",
            "version",
            with(&|f| f[9] = 0),
            pw,
            Native,
            Unsupported,
        ),
        case(
            "version 2",
            "version",
            with(&|f| f[9] = 2),
            pw,
            Native,
            Unsupported,
        ),
        case(
            "version 2 on a 10-byte file",
            "version before length",
            {
                let mut f = kat[..10].to_vec();
                f[9] = 2;
                f
            },
            pw,
            Native,
            Unsupported,
        ),
        case(
            "version 2 with a bad ct_len",
            "version before ct_len",
            with(&|f| {
                f[9] = 2;
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            Unsupported,
        ),
        case(
            "header of 67 bytes",
            "file length",
            kat[..67].to_vec(),
            pw,
            Native,
            BadLength,
        ),
        case("kdf 0", "kdf", with(&|f| f[10] = 0), pw, Native, Unsupported),
        case("kdf 2", "kdf", with(&|f| f[10] = 2), pw, Native, Unsupported),
        case("aead 0", "aead", with(&|f| f[39] = 0), pw, Native, Unsupported),
        case("aead 2", "aead", with(&|f| f[39] = 2), pw, Native, Unsupported),
        case(
            "aead 2 with m_kib 0",
            "aead before parameters",
            with(&|f| {
                f[39] = 2;
                set_u32(f, M, 0)
            }),
            pw,
            Native,
            Unsupported,
        ),
        case(
            "m_kib 19455",
            "m_kib below 19456",
            with(&|f| set_u32(f, M, 19_455)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "m_kib 0",
            "m_kib below 19456",
            with(&|f| set_u32(f, M, 0)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "m_kib 1048577",
            "m_kib above 1048576",
            with(&|f| set_u32(f, M, 1_048_577)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "m_kib u32::MAX",
            "m_kib above 1048576",
            with(&|f| set_u32(f, M, u32::MAX)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "m_kib 1048576 is in range natively",
            "m_kib upper bound inclusive",
            with(&|f| {
                set_u32(f, M, 1_048_576);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            BadLength,
        ),
        case(
            "m_kib 262145 in a browser",
            "browser m_kib cap",
            with(&|f| set_u32(f, M, 262_145)),
            pw,
            Browser,
            ParamsOutOfRange,
        ),
        case(
            "m_kib 1048576 in a browser",
            "browser m_kib cap",
            with(&|f| set_u32(f, M, 1_048_576)),
            pw,
            Browser,
            ParamsOutOfRange,
        ),
        case(
            "m_kib 262145 is in range natively",
            "browser m_kib cap is browser only",
            with(&|f| {
                set_u32(f, M, 262_145);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            BadLength,
        ),
        case(
            "m_kib 262144 is in range in a browser",
            "browser m_kib cap inclusive",
            with(&|f| {
                set_u32(f, M, 262_144);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Browser,
            BadLength,
        ),
        case(
            "t 1",
            "t below 2",
            with(&|f| set_u32(f, T, 1)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "t 0",
            "t below 2",
            with(&|f| set_u32(f, T, 0)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "t 17",
            "t above 16",
            with(&|f| set_u32(f, T, 17)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "t 16 is in range",
            "t upper bound inclusive",
            with(&|f| {
                set_u32(f, T, 16);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            BadLength,
        ),
        case(
            "p 0",
            "p outside 1 to 4",
            with(&|f| set_u32(f, P, 0)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "p 5",
            "p outside 1 to 4",
            with(&|f| set_u32(f, P, 5)),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "p 4 is in range",
            "p upper bound inclusive",
            with(&|f| {
                set_u32(f, P, 4);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            BadLength,
        ),
        case(
            "t 1 with a bad ct_len",
            "parameters before ct_len",
            with(&|f| {
                set_u32(f, T, 1);
                set_u32(f, CT_LEN, 36)
            }),
            pw,
            Native,
            ParamsOutOfRange,
        ),
        case(
            "ct_len 36",
            "ct_len not 37",
            with(&|f| set_u32(f, CT_LEN, 36)),
            pw,
            Native,
            BadLength,
        ),
        case(
            "ct_len 38",
            "ct_len not 37",
            with(&|f| set_u32(f, CT_LEN, 38)),
            pw,
            Native,
            BadLength,
        ),
        case(
            "ct_len 0",
            "ct_len not 37",
            with(&|f| set_u32(f, CT_LEN, 0)),
            pw,
            Native,
            BadLength,
        ),
        case(
            "file of 120 bytes",
            "file length not 121",
            kat[..120].to_vec(),
            pw,
            Native,
            BadLength,
        ),
        case(
            "file of 122 bytes",
            "file length not 121",
            with(&|f| f.push(0)),
            pw,
            Native,
            BadLength,
        ),
        case(
            "header only",
            "file length not 121",
            kat[..68].to_vec(),
            pw,
            Native,
            BadLength,
        ),
        case(
            "empty password",
            "writer and reader refuse an empty password",
            kat.clone(),
            "",
            Native,
            EmptyPassword,
        ),
        case(
            "empty password on a bad file",
            "file checks before the password",
            with(&|f| f[9] = 2),
            "",
            Native,
            Unsupported,
        ),
        case(
            "wrong password",
            "wrong password",
            kat.clone(),
            "correct horse battery stapler",
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "password in another case",
            "NFKC does not fold case",
            kat.clone(),
            "Correct horse battery staple",
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "tampered tag",
            "authentication",
            with(&|f| f[120] ^= 1),
            pw,
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "tampered ciphertext",
            "authentication",
            with(&|f| f[68] ^= 1),
            pw,
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "tampered nonce",
            "authentication of the AAD",
            with(&|f| f[63] ^= 1),
            pw,
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "tampered salt",
            "authentication of the AAD",
            with(&|f| f[23] ^= 1),
            pw,
            Native,
            WrongPasswordOrDamaged,
        ),
        case(
            "m_kib 19457",
            "authentication of the AAD",
            with(&|f| set_u32(f, M, 19_457)),
            pw,
            Browser,
            WrongPasswordOrDamaged,
        ),
        case(
            "payload of version 2",
            "payload decodes under PROTOCOL 7.4",
            wrong_payload_version,
            pw,
            Native,
            WrongPasswordOrDamaged,
        ),
    ]
}

fn reject_vector() -> Value {
    let cases: Vec<Value> = reject_cases()
        .into_iter()
        .map(|c| {
            json!({
                "name": c.name,
                "rule": c.rule,
                "file": hex(&c.file),
                "password": c.password,
                "limits": limits_name(c.limits),
                "error": error_name(c.error),
            })
        })
        .collect();
    json!({
        "name": "keystore/reject",
        "protocol": "PROTOCOL 6.4 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "none beyond keystore/decrypt: each file is the keystore/decrypt file with the change the case names",
            "Python check that each file differs from keystore/decrypt only where its name says (tests/crosscheck/keys.py)",
        ],
        "order": "magic, version, header length, kdf and aead, m_kib t p, ct_len and file length, password, decryption and payload",
        "cases": cases,
    })
}

#[test]
fn reject_frozen() {
    let v = reject_vector();
    check_vector("keystore/reject", &v);
    for c in v["cases"].as_array().unwrap() {
        let file = unhex(c["file"].as_str().unwrap());
        let got = open(
            &file,
            c["password"].as_str().unwrap(),
            limits_of(c["limits"].as_str().unwrap()),
        );
        let err = got.map(|_| ()).expect_err(c["name"].as_str().unwrap());
        assert_eq!(error_name(err), c["error"], "{}", c["name"]);
    }
}

#[test]
fn reject_covers_every_reader_rule() {
    let names: Vec<&str> = reject_cases().iter().map(|c| c.error).map(error_name).collect();
    for e in [
        "NotAKeystore",
        "Unsupported",
        "ParamsOutOfRange",
        "BadLength",
        "EmptyPassword",
        "WrongPasswordOrDamaged",
    ] {
        assert!(names.contains(&e), "{e}");
    }
}

// ---- keystore/password-nfkc --------------------------------------------------------------------

/// Spellings of one password that NFKC maps to the same bytes. Every character is assigned in
/// Unicode 13.0, so Python's `unicodedata` can check them too.
fn nfkc_groups() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("ligature fi (U+FB01)", vec!["\u{FB01}sh tank", "fish tank"]),
        (
            "full-width letters, digit and ideographic space",
            vec!["\u{FF30}\u{FF41}\u{FF53}\u{FF53}\u{3000}\u{FF11}", "Pass 1"],
        ),
        (
            "ANGSTROM SIGN, precomposed and decomposed A with ring, o with diaeresis",
            vec![
                "\u{212B}ngstr\u{00F6}m",
                "\u{00C5}ngstr\u{00F6}m",
                "A\u{030A}ngstro\u{0308}m",
            ],
        ),
        (
            "decomposed and precomposed e with acute",
            vec!["cafe\u{0301} au lait", "caf\u{00E9} au lait"],
        ),
        (
            "OHM SIGN and GREEK CAPITAL OMEGA",
            vec!["\u{2126}mega", "\u{03A9}mega"],
        ),
        ("SUPERSCRIPT TWO", vec!["x\u{00B2}", "x2"]),
        (
            "Hangul conjoining jamo and syllable",
            vec!["\u{1100}\u{1161}", "\u{AC00}"],
        ),
        ("circled digits", vec!["\u{2460}\u{2461}", "12"]),
        (
            "half-width katakana with voiced mark",
            vec!["\u{FF76}\u{FF9E}", "\u{30AC}"],
        ),
    ]
}

fn nfkc(s: &str) -> String {
    s.nfkc().collect()
}

fn nfkc_vector() -> Value {
    let mut cases = Vec::new();
    for (i, (name, spellings)) in nfkc_groups().into_iter().enumerate() {
        let normalised = nfkc(spellings[0]);
        for s in &spellings {
            assert_eq!(nfkc(s), normalised, "{name}");
        }
        for (a, b) in spellings.iter().zip(spellings.iter().skip(1)) {
            assert_ne!(a.as_bytes(), b.as_bytes(), "{name}: spellings differ as bytes");
        }
        let start = u8::try_from(i).unwrap() * 2;
        let salt = counting(start, 16);
        let nonce = counting(start.wrapping_add(0x80), 24);
        let mut rng = salt_and_nonce(&salt, &nonce);
        let file = seal(&kat_payload(), spellings[0], KAT_PARAMS, &mut rng).unwrap();
        cases.push(json!({
            "name": name,
            "spellings": spellings,
            "spellings_utf8": spellings.iter().map(|s| hex(s.as_bytes())).collect::<Vec<_>>(),
            "nfkc_utf8": hex(normalised.as_bytes()),
            "salt": hex(&salt),
            "nonce": hex(&nonce),
            "file": hex(&file),
        }));
    }
    json!({
        "name": "keystore/password-nfkc",
        "protocol": "PROTOCOL 6.4 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "unicode": "18.0.0 (unicode-normalization 0.1.26)",
        "cross_checked_with": [
            "Node 26.14.0 String.prototype.normalize('NFKC'), ICU 79.1, Unicode 18.0",
            "Python 3.9 unicodedata.normalize('NFKC'), Unicode 13.0",
            "Node 26.14.0 crypto.argon2Sync and chacha20-poly1305: every file opens under its normalised password",
            "tests/crosscheck/keys.py",
        ],
        "payload": "the payload of keystore/decrypt",
        "m_kib": KAT_PARAMS.m_kib,
        "t": KAT_PARAMS.t,
        "p": KAT_PARAMS.p,
        "cases": cases,
    })
}

#[test]
fn password_nfkc_frozen() {
    let v = nfkc_vector();
    check_vector("keystore/password-nfkc", &v);
    for c in v["cases"].as_array().unwrap() {
        let file = unhex(c["file"].as_str().unwrap());
        for s in c["spellings"].as_array().unwrap() {
            let p = open(&file, s.as_str().unwrap(), ReaderLimits::Browser)
                .unwrap_or_else(|e| panic!("{}: {s}: {e}", c["name"]));
            assert_kat_payload(&p);
        }
    }
}

/// `tests/data_keys/unicode-18`: every kept line of the Unicode 18.0 conformance file satisfies
/// `c4 == NFKC(c1) == NFKC(c2) == NFKC(c3) == NFKC(c4) == NFKC(c5)` under the pinned crate, and
/// the file covers every non-ASCII code point of `keystore/password-nfkc`.
#[test]
fn unicode_18_normalization_subset() {
    assert_eq!(unicode_normalization::UNICODE_VERSION, (18, 0, 0));
    let text = data_text("unicode-18/NormalizationTest-18.0.0-subset.txt");
    assert!(text.starts_with("# NormalizationTest-18.0.0.txt"));
    let mut part1 = std::collections::BTreeSet::new();
    let mut in_part1 = false;
    let mut lines = 0;
    for line in text.lines() {
        if line.starts_with("@Part1") {
            in_part1 = true;
        }
        if line.starts_with('#') || line.starts_with('@') || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<String> = line
            .split(';')
            .take(5)
            .map(|col| {
                col.split_whitespace()
                    .map(|cp| char::from_u32(u32::from_str_radix(cp, 16).unwrap()).unwrap())
                    .collect()
            })
            .collect();
        assert_eq!(cols.len(), 5, "{line}");
        for c in &cols {
            assert_eq!(nfkc(c), cols[3], "{line}");
        }
        if in_part1 {
            part1.extend(cols[0].chars());
        }
        lines += 1;
    }
    // All 46 lines of Part 0 and the 18 kept lines of Part 1.
    assert_eq!(lines, 46 + 18);
    for (name, spellings) in nfkc_groups() {
        for ch in spellings.iter().flat_map(|s| s.chars()) {
            // Combining marks and jamo are covered through the decomposition columns.
            if !ch.is_ascii()
                && !matches!(
                    ch,
                    '\u{0301}' | '\u{0308}' | '\u{030A}' | '\u{1100}' | '\u{1161}' | '\u{03A9}'
                )
            {
                assert!(part1.contains(&ch), "{name}: U+{:04X} has no line", ch as u32);
            }
        }
    }
}

// ---- writer rules ------------------------------------------------------------------------------

#[test]
fn params_constants() {
    assert_eq!(
        (
            Argon2Params::NATIVE.m_kib,
            Argon2Params::NATIVE.t,
            Argon2Params::NATIVE.p
        ),
        (262_144, 3, 1)
    );
    assert_eq!(
        (
            Argon2Params::BROWSER.m_kib,
            Argon2Params::BROWSER.t,
            Argon2Params::BROWSER.p
        ),
        (65_536, 3, 1)
    );
    assert_eq!(FILE_LEN, 121);
}

#[test]
fn seal_refuses_parameters_a_reader_rejects_before_drawing_randomness() {
    let bad = [
        (19_455, 2, 1),
        (0, 2, 1),
        (1_048_577, 2, 1),
        // A browser reader rejects m_kib above 262 144, and files must open in every reader.
        (262_145, 3, 1),
        (1_048_576, 3, 1),
        (19_456, 1, 1),
        (19_456, 17, 1),
        (19_456, 2, 0),
        (19_456, 2, 5),
    ];
    for (m_kib, t, p) in bad {
        let mut rng = salt_and_nonce(&kat_salt(), &kat_nonce());
        let got = seal(
            &kat_payload(),
            KAT_PASSWORD,
            Argon2Params { m_kib, t, p },
            &mut rng,
        );
        assert_eq!(
            got.err(),
            Some(KeystoreError::ParamsOutOfRange),
            "{m_kib} {t} {p}"
        );
        assert_eq!(rng.left(), 40, "no randomness drawn for {m_kib} {t} {p}");
    }
}

#[test]
fn seal_refuses_an_empty_password() {
    let mut rng = salt_and_nonce(&kat_salt(), &kat_nonce());
    assert_eq!(
        seal(&kat_payload(), "", KAT_PARAMS, &mut rng).err(),
        Some(KeystoreError::EmptyPassword)
    );
    assert_eq!(rng.left(), 40);
}

#[test]
fn seal_refuses_a_payload_that_does_not_encode() {
    let mut p = kat_payload();
    p.version = 2;
    let mut rng = salt_and_nonce(&kat_salt(), &kat_nonce());
    assert_eq!(
        seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut rng).err(),
        Some(KeystoreError::Unsupported)
    );
    assert_eq!(rng.left(), 40);
}

#[test]
fn seal_fails_closed_when_the_generator_fails() {
    let p = kat_payload();
    assert_eq!(
        seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut FailingEntropy).err(),
        Some(KeystoreError::Entropy)
    );
    assert_eq!(
        seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut OddFailingEntropy).err(),
        Some(KeystoreError::Entropy)
    );
    // The salt comes out and the nonce does not.
    let mut short = FixedEntropy::new(&kat_salt());
    assert_eq!(
        seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut short).err(),
        Some(KeystoreError::Entropy)
    );
}

#[test]
fn salt_and_nonce_are_fresh_on_every_write() {
    let p = kat_payload();
    let a = seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut OsEntropy).unwrap();
    let b = seal(&p, KAT_PASSWORD, KAT_PARAMS, &mut OsEntropy).unwrap();
    assert_ne!(a[23..39], b[23..39], "salt");
    assert_ne!(a[40..64], b[40..64], "nonce");
    for file in [a, b] {
        assert_kat_payload(&open(&file, KAT_PASSWORD, ReaderLimits::Browser).unwrap());
    }
}

/// The two writer settings of PROTOCOL 6.4. NATIVE costs 256 MiB once.
#[test]
fn native_and_browser_round_trips() {
    let p = payload([0x5a; 32], 0);
    for (params, name) in [
        (Argon2Params::BROWSER, "BROWSER"),
        (Argon2Params::NATIVE, "NATIVE"),
    ] {
        let file = seal(&p, "a native and browser password", params, &mut OsEntropy).unwrap();
        assert_eq!(&file[11..15], &params.m_kib.to_be_bytes(), "{name}");
        // Both readers open both files: the browser cap is 262 144.
        let back = open(&file, "a native and browser password", ReaderLimits::Browser).unwrap();
        assert_eq!(*back.entropy, [0x5a; 32], "{name}");
        assert_eq!(back.account_index, 0, "{name}");
        if name == "BROWSER" {
            let back = open(&file, "a native and browser password", ReaderLimits::Native).unwrap();
            assert_eq!(*back.entropy, [0x5a; 32]);
        }
    }
}

#[test]
fn payload_debug_is_the_type_name() {
    let p = kat_payload();
    assert_eq!(format!("{p:?}"), "KeystorePayload");
    assert_eq!(format!("{p:#?}"), "KeystorePayload");
}

#[test]
fn payload_nce() {
    let p = kat_payload();
    let bytes = nce::to_bytes(&p).unwrap();
    assert_eq!(bytes, plaintext_by_hand(1, &kat_entropy(), KAT_INDEX));
    assert_eq!(bytes.len(), 37);
    let back: KeystorePayload = nce::from_bytes(&bytes).unwrap();
    assert_kat_payload(&back);

    let mut v2 = kat_payload();
    v2.version = 2;
    assert_eq!(nce::to_bytes(&v2).err(), Some(NceError::UnsupportedVersion));
    let wrong = plaintext_by_hand(2, &kat_entropy(), KAT_INDEX);
    assert_eq!(
        nce::from_bytes::<KeystorePayload>(&wrong).err(),
        Some(NceError::UnsupportedVersion)
    );
    assert_eq!(
        nce::from_bytes::<KeystorePayload>(&bytes[..36]).err(),
        Some(NceError::UnexpectedEnd)
    );
    let mut long = bytes.clone();
    long.push(0);
    assert_eq!(
        nce::from_bytes::<KeystorePayload>(&long).err(),
        Some(NceError::TrailingBytes)
    );
    assert_eq!(
        nce::from_bytes::<KeystorePayload>(&[]).err(),
        Some(NceError::UnexpectedEnd)
    );
}

// ---- hostile files -----------------------------------------------------------------------------

/// The frozen `keystore/decrypt` file, read without running Argon2.
fn frozen_kat_file() -> Vec<u8> {
    let v = common::load_vector("keystore/decrypt");
    unhex(v["cases"][0]["file"].as_str().unwrap())
}

fn any_limits() -> impl Strategy<Value = ReaderLimits> {
    prop_oneof![Just(ReaderLimits::Native), Just(ReaderLimits::Browser)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Arbitrary bytes, and bytes behind a valid magic and version, never panic `open`. With an
    /// empty password `open` stops before Argon2, so a refusal here comes from the bytes alone.
    #[test]
    fn open_never_panics(
        tail in proptest::collection::vec(any::<u8>(), 0..200),
        prefixed in any::<bool>(),
        limits in any_limits(),
    ) {
        let mut file = if prefixed { b"NISCOA-KS\x01".to_vec() } else { Vec::new() };
        file.extend_from_slice(&tail);
        let err = open(&file, "", limits).map(|_| ()).unwrap_err();
        prop_assert!(!matches!(
            err,
            KeystoreError::OutOfMemory | KeystoreError::WrongPasswordOrDamaged | KeystoreError::Entropy
        ));
    }

    /// One changed header byte of a valid file: either a structural refusal, or the file still
    /// passes every byte check and the empty password is what stops it.
    #[test]
    fn a_changed_header_byte(pos in 0usize..68, x in 1u8..=255, limits in any_limits()) {
        let mut file = frozen_kat_file();
        file[pos] ^= x;
        let err = open(&file, "", limits).map(|_| ()).unwrap_err();
        let header_still_valid = &file[..9] == b"NISCOA-KS"
            && file[9] == 1
            && file[10] == 1
            && file[39] == 1
            && (19_456..=1_048_576).contains(&u32::from_be_bytes(file[11..15].try_into().unwrap()))
            && (limits == ReaderLimits::Native
                || u32::from_be_bytes(file[11..15].try_into().unwrap()) <= 262_144)
            && (2..=16).contains(&u32::from_be_bytes(file[15..19].try_into().unwrap()))
            && (1..=4).contains(&u32::from_be_bytes(file[19..23].try_into().unwrap()))
            && u32::from_be_bytes(file[64..68].try_into().unwrap()) == 37;
        prop_assert_eq!(err == KeystoreError::EmptyPassword, header_still_valid);
    }
}

// ---- upstream data for the primitives ------------------------------------------------------------

/// RFC 9106 section 5.3 through the pinned `argon2` directly. The vector uses a secret, associated
/// data and 32 KiB, which the keystore never uses, so it tests the dependency and not `open`.
#[test]
fn rfc9106_argon2id() {
    let text = data_text("rfc9106/section-5.3.txt");
    assert!(text.contains("Memory: 32 KiB, Passes: 3,"));
    assert!(text.contains("Parallelism: 4 lanes, Tag length: 32 bytes"));
    assert!(text.contains("Argon2id version number 19"));
    let password = common_keys::spaced_hex_field(&text, "Password[32]:", 32);
    let salt = common_keys::spaced_hex_field(&text, "Salt[16]:", 16);
    let secret = common_keys::spaced_hex_field(&text, "Secret[8]:", 8);
    let ad = common_keys::spaced_hex_field(&text, "Associated data[12]:", 12);
    let tag = common_keys::spaced_hex_field(&text, "Tag:", 32);
    assert_eq!(
        hex(&tag),
        "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659"
    );
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .data(AssociatedData::new(&ad).unwrap())
        .output_len(32)
        .build()
        .unwrap();
    let a = Argon2::new_with_secret(&secret, Algorithm::Argon2id, Version::V0x13, params).unwrap();
    let mut out = [0u8; 32];
    a.hash_password_into(&password, &salt, &mut out).unwrap();
    assert_eq!(out.to_vec(), tag);
}

/// draft-irtf-cfrg-xchacha-03 section 2.2.1 through a test-side HChaCha20, then appendix A.3.1
/// through the pinned `XChaCha20Poly1305` and through the construction of section 2.3 on the
/// pinned IETF `ChaCha20Poly1305`.
#[test]
fn xchacha_draft_03() {
    let text = data_text("xchacha-draft-03/sections-2.2.1-A.3.1.txt");
    assert!(text.contains("draft-irtf-cfrg-xchacha-03"));

    // 2.2.1: the key and nonce are colon-separated, the subkey is in 32-bit groups.
    let key: [u8; 32] = std::array::from_fn(|i| u8::try_from(i).unwrap());
    assert!(text.contains("Key = 00:01:02:03:04:05:06:07:08:09:0a:0b:0c:0d:0e:0f:10:11:12:13:"));
    assert!(text.contains("14:15:16:17:18:19:1a:1b:1c:1d:1e:1f."));
    let nonce_text = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("o  Nonce = ("))
        .unwrap()
        .trim_end_matches(')');
    let nonce: [u8; 16] = unhex(&nonce_text.replace(':', "")).try_into().unwrap();
    let subkey_lines: String = text
        .lines()
        .skip_while(|l| !l.contains("resulting in the following 256-bit key:"))
        .skip(1)
        .take_while(|l| !l.contains("Resultant HChaCha20 subkey"))
        .collect::<Vec<_>>()
        .join("");
    let subkey = unhex(&subkey_lines.replace(' ', ""));
    assert_eq!(hchacha20(&key, &nonce).to_vec(), subkey);

    // A.3.1.
    let plaintext = hex_block_after(&text, "Plaintext:");
    let aad = hex_block_after(&text, "AAD:");
    let key: [u8; 32] = hex_block_after(&text, "Key:").try_into().unwrap();
    let iv = hex_block_after(&text, "IV:");
    let fixed = hex_block_after(&text, "32-bit fixed-common part:");
    let poly_key = hex_block_after(&text, "Poly1305 Key:");
    let ciphertext = hex_block_after(&text, "Ciphertext:");
    let tag = hex_block_after(&text, "Tag:");
    assert_eq!((iv.len(), fixed, tag.len()), (24, vec![0, 0, 0, 0], 16));
    assert_eq!(plaintext.len(), ciphertext.len());

    let xnonce = XNonce::try_from(&iv[..]).unwrap();
    let mut buf = plaintext.clone();
    let got_tag = XChaCha20Poly1305::new(&Key::from(key))
        .encrypt_inout_detached(&xnonce, &aad, buf.as_mut_slice().into())
        .unwrap();
    assert_eq!(buf, ciphertext);
    assert_eq!(got_tag.to_vec(), tag);
    let tag_arr = Tag::try_from(&tag[..]).unwrap();
    XChaCha20Poly1305::new(&Key::from(key))
        .decrypt_inout_detached(&xnonce, &aad, buf.as_mut_slice().into(), &tag_arr)
        .unwrap();
    assert_eq!(buf, plaintext);

    // Section 2.3: subkey from the first 16 nonce bytes, then ChaCha20-Poly1305 with
    // 00000000 || the last 8 nonce bytes.
    let sub = hchacha20(&key, &iv[..16].try_into().unwrap());
    let mut n12 = [0u8; 12];
    n12[4..].copy_from_slice(&iv[16..]);
    assert_eq!(chacha20_block(&sub, 0, &n12)[..32].to_vec(), poly_key);
    let mut buf = plaintext.clone();
    let ietf_tag = ChaCha20Poly1305::new(&Key::from(sub))
        .encrypt_inout_detached(&Nonce::from(n12), &aad, buf.as_mut_slice().into())
        .unwrap();
    assert_eq!(buf, ciphertext);
    assert_eq!(ietf_tag.to_vec(), tag);
}

/// Wycheproof `xchacha20_poly1305_test.json` through the pinned crate. A nonce of another length
/// than 24 bytes cannot be expressed, which is the rejection the file expects.
#[test]
fn wycheproof_xchacha20_poly1305() {
    let file = data_json("wycheproof/xchacha20_poly1305_test.json");
    assert_eq!(file["algorithm"], "XCHACHA20-POLY1305");
    let (mut valid, mut invalid) = (0, 0);
    for group in file["testGroups"].as_array().unwrap() {
        for t in group["tests"].as_array().unwrap() {
            let id = &t["tcId"];
            let key: [u8; 32] = common::hex_of(t, "key").try_into().unwrap();
            let iv = common::hex_of(t, "iv");
            let aad = common::hex_of(t, "aad");
            let msg = common::hex_of(t, "msg");
            let ct = common::hex_of(t, "ct");
            let tag = common::hex_of(t, "tag");
            let cipher = XChaCha20Poly1305::new(&Key::from(key));
            let expect_valid = match t["result"].as_str().unwrap() {
                "valid" => true,
                "invalid" => false,
                other => panic!("tcId {id}: {other}"),
            };
            let Ok(nonce) = XNonce::try_from(&iv[..]) else {
                assert!(!expect_valid, "tcId {id}: nonce of {} bytes", iv.len());
                invalid += 1;
                continue;
            };
            let tag_arr = Tag::try_from(&tag[..]).unwrap();
            let mut buf = ct.clone();
            let opened = cipher
                .decrypt_inout_detached(&nonce, &aad, buf.as_mut_slice().into(), &tag_arr)
                .is_ok();
            assert_eq!(opened, expect_valid, "tcId {id}");
            if expect_valid {
                assert_eq!(buf, msg, "tcId {id}");
                let mut enc = msg.clone();
                let t2 = cipher
                    .encrypt_inout_detached(&nonce, &aad, enc.as_mut_slice().into())
                    .unwrap();
                assert_eq!((enc, t2.to_vec()), (ct.clone(), tag.clone()), "tcId {id}");
                valid += 1;
            } else {
                invalid += 1;
            }
        }
    }
    assert_eq!((valid, invalid), (246, 69));
    assert_eq!(file["numberOfTests"], valid + invalid);
}

//! BIP-39 through the pinned `bip39` (a dev-dependency). Turning a phrase into a seed is the job of
//! niscoa-wallet (ARCHITECTURE 3.2 and 3.3), so this crate has no phrase API. These tests check
//! only the `bip39` pin. The official Trezor vectors use the passphrase `TREZOR`. The
//! empty-passphrase seed of PROTOCOL 6.1 is checked against an independent PBKDF2-HMAC-SHA-512.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;

use bip39::{Language, Mnemonic};

use common::keys::pbkdf2_hmac_sha512;
use common::{data_json, hex, unhex};

/// The English entries of the official vectors: `[entropy, mnemonic, seed, xprv]`.
fn english() -> Vec<(Vec<u8>, String, Vec<u8>)> {
    let file = data_json("trezor-bip39/vectors.json");
    file["english"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let e = e.as_array().unwrap();
            assert_eq!(e.len(), 4);
            (
                unhex(e[0].as_str().unwrap()),
                e[1].as_str().unwrap().to_owned(),
                unhex(e[2].as_str().unwrap()),
            )
        })
        .collect()
}

#[test]
fn official_english_vectors_with_passphrase_trezor() {
    let entries = english();
    assert_eq!(entries.len(), 24);
    for (entropy, words, seed) in &entries {
        let m = Mnemonic::from_entropy_in(Language::English, entropy).unwrap();
        assert_eq!(&m.to_string(), words);
        let parsed = Mnemonic::parse_in(Language::English, words.as_str()).unwrap();
        assert_eq!(&parsed.to_entropy(), entropy);
        assert_eq!(parsed.to_seed("TREZOR").to_vec(), *seed, "{words}");
    }
}

/// The entries a Niscoa phrase looks like: 32 bytes of entropy, 24 words.
#[test]
fn the_24_word_entries() {
    let entries: Vec<_> = english()
        .into_iter()
        .filter(|(entropy, _, _)| entropy.len() == 32)
        .collect();
    assert_eq!(entries.len(), 8);
    for (entropy, words, seed) in &entries {
        assert_eq!(words.split(' ').count(), 24);
        let m = Mnemonic::parse_in(Language::English, words.as_str()).unwrap();
        assert_eq!(m.word_count(), 24);
        assert_eq!(&m.to_entropy(), entropy);
        // The BIP-39 seed is PBKDF2-HMAC-SHA-512(words, "mnemonic" || passphrase, 2048, 64).
        let by_hand = pbkdf2_hmac_sha512(words.as_bytes(), b"mnemonicTREZOR", 2048, 64);
        assert_eq!(&by_hand, seed);
    }
}

/// PROTOCOL 6.1 uses no passphrase: salt `"mnemonic"`. The pinned crate and the PBKDF2 of
/// `common::keys` (on `sha2`, not on `bitcoin_hashes`) agree for every 24-word phrase, and one
/// seed equals the value Python's `hashlib.pbkdf2_hmac` gives (tests/crosscheck/keys.py).
#[test]
fn empty_passphrase_seed() {
    for (_, words, _) in english().into_iter().filter(|(e, _, _)| e.len() == 32) {
        let m = Mnemonic::parse_in(Language::English, words.as_str()).unwrap();
        let seed = m.to_seed("");
        assert_eq!(
            seed.to_vec(),
            pbkdf2_hmac_sha512(words.as_bytes(), b"mnemonic", 2048, 64),
            "{words}"
        );
    }
    let zero = Mnemonic::from_entropy(&[0u8; 32]).unwrap();
    assert_eq!(
        zero.to_string(),
        "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
         abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
         abandon art"
    );
    assert_eq!(hex(&zero.to_seed("")), EMPTY_PASSPHRASE_SEED_OF_ZERO_ENTROPY);
}

/// `hashlib.pbkdf2_hmac("sha512", b"abandon ... art", b"mnemonic", 2048, 64)` in Python 3.9.6,
/// printed by tests/crosscheck/keys.py.
const EMPTY_PASSPHRASE_SEED_OF_ZERO_ENTROPY: &str = "408b285c123836004f4b8842c89324c1f01382450c0d439af345ba7fc49acf705489c6fc77dbd4e3dc1dd8cc6bc9f043db8ada1e243c4a0eafb290d399480840";

#[test]
fn checksum_and_word_list_are_enforced() {
    let words = english().into_iter().find(|(e, _, _)| e.len() == 32).unwrap().1;
    // Swapping two words breaks the checksum.
    let mut list: Vec<&str> = words.split(' ').collect();
    list.swap(0, 23);
    if list.join(" ") != words {
        assert!(Mnemonic::parse_in(Language::English, list.join(" ")).is_err());
    }
    // A word outside the English list.
    let mut list: Vec<&str> = words.split(' ').collect();
    list[5] = "niscoa";
    assert!(Mnemonic::parse_in(Language::English, list.join(" ")).is_err());
}

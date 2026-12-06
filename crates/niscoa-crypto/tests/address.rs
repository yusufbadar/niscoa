//! Addresses (PROTOCOL 5): `address/zero-payload`, `address/reject`, the BIP-350 vectors through the
//! pinned `bech32`, and property tests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use bech32::{Bech32, Bech32m, ByteIterExt, Fe32, Fe32IterExt, Hrp};
use niscoa_crypto::{Address, AddressError, HRP, SUITE_S1};
use proptest::prelude::*;
use serde_json::{Value, json};

use common::{DATE, check_vector, hex, write_vector};

/// The text PROTOCOL 9.3 and API 2.1 print for suite `0x01` and a zero commitment.
const ZERO_TEXT: &str = "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha";

fn zero_payload() -> [u8; 33] {
    let mut p = [0u8; 33];
    p[0] = SUITE_S1;
    p
}

/// bech32m or bech32 text of `payload`, made with the `bech32` crate, not with `Address`.
fn encode_with<Ck: bech32::Checksum>(hrp: &str, payload: &[u8]) -> String {
    bech32::encode_lower::<Ck>(Hrp::parse(hrp).unwrap(), payload).unwrap()
}

/// The zero payload with the one padding bit of the last data symbol set, under a valid bech32m
/// checksum.
fn non_zero_padding() -> String {
    let mut fes: Vec<Fe32> = zero_payload().iter().copied().bytes_to_fes().collect();
    assert_eq!(fes.len(), 53);
    let last = fes.pop().unwrap();
    fes.push(Fe32::try_from(last.to_u8() | 1).unwrap());
    let hrp = Hrp::parse(HRP).unwrap();
    fes.into_iter().with_checksum::<Bech32m>(&hrp).chars().collect()
}

fn change_char(text: &str, index: usize, to: char) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    assert_ne!(chars[index], to);
    chars[index] = to;
    chars.into_iter().collect()
}

fn error_name(e: AddressError) -> &'static str {
    match e {
        AddressError::NotBech32m => "NotBech32m",
        AddressError::NotLowerCase => "NotLowerCase",
        AddressError::WrongHrp => "WrongHrp",
        AddressError::WrongLength => "WrongLength",
        AddressError::NonZeroPadding => "NonZeroPadding",
        AddressError::UnknownSuite => "UnknownSuite",
    }
}

fn zero_payload_vector() -> Value {
    let a = Address::from_payload(zero_payload()).unwrap();
    let text = a.to_string();
    assert_eq!(text, ZERO_TEXT, "PROTOCOL 9.3 and API 2.1 print this string");
    assert_eq!(text.len(), 64);
    json!({
        "name": "address/zero-payload",
        "protocol": "PROTOCOL 5, 9.3 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "Python transcription of the BIP-350 reference checksum code (tests/crosscheck/primitives.py)",
            "the string printed in PROTOCOL 9.3 and API 2.1",
        ],
        "cases": [{ "payload": hex(a.payload()), "address": text }],
    })
}

fn reject_vector() -> Value {
    let mut sus2 = zero_payload();
    sus2[0] = 0x02;
    let mut sus0 = zero_payload();
    sus0[0] = 0x00;
    let mut short = vec![SUITE_S1];
    short.extend_from_slice(&[0; 31]);
    let mut long = vec![SUITE_S1];
    long.extend_from_slice(&[0; 33]);
    let specs: Vec<(&str, String, AddressError)> = vec![
        ("upper case", ZERO_TEXT.to_uppercase(), AddressError::NotLowerCase),
        (
            "mixed case: one upper-case data character",
            change_char(ZERO_TEXT, 10, 'Q'),
            AddressError::NotLowerCase,
        ),
        (
            "mixed case: upper-case hrp",
            ZERO_TEXT.replacen("tnis", "TNIS", 1),
            AddressError::NotLowerCase,
        ),
        (
            "original bech32 checksum (constant 1)",
            encode_with::<Bech32>(HRP, &zero_payload()),
            AddressError::NotBech32m,
        ),
        (
            "one changed data character",
            change_char(ZERO_TEXT, 20, 'p'),
            AddressError::NotBech32m,
        ),
        (
            "one changed checksum character",
            change_char(ZERO_TEXT, 63, 'q'),
            AddressError::NotBech32m,
        ),
        (
            "no separator",
            ZERO_TEXT.replacen('1', "", 1),
            AddressError::NotBech32m,
        ),
        ("empty", String::new(), AddressError::NotBech32m),
        (
            "wrong hrp: tnix",
            encode_with::<Bech32m>("tnix", &zero_payload()),
            AddressError::WrongHrp,
        ),
        (
            "nis hrp (63 characters)",
            encode_with::<Bech32m>("nis", &zero_payload()),
            AddressError::WrongHrp,
        ),
        (
            "wrong length: 32-byte payload",
            encode_with::<Bech32m>(HRP, &short),
            AddressError::WrongLength,
        ),
        (
            "wrong length: 34-byte payload",
            encode_with::<Bech32m>(HRP, &long),
            AddressError::WrongLength,
        ),
        (
            "wrong length: a trailing character",
            format!("{ZERO_TEXT}q"),
            AddressError::WrongLength,
        ),
        (
            "non-zero padding bit",
            non_zero_padding(),
            AddressError::NonZeroPadding,
        ),
        (
            "unknown suite id 0x02",
            encode_with::<Bech32m>(HRP, &sus2),
            AddressError::UnknownSuite,
        ),
        (
            "unknown suite id 0x00",
            encode_with::<Bech32m>(HRP, &sus0),
            AddressError::UnknownSuite,
        ),
    ];
    let cases: Vec<Value> = specs
        .into_iter()
        .map(|(case, text, want)| {
            assert_eq!(text.parse::<Address>(), Err(want), "{case}: {text}");
            json!({ "case": case, "text": text, "error": error_name(want) })
        })
        .collect();
    json!({
        "name": "address/reject",
        "protocol": "PROTOCOL 5 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "note": "Every case MUST be rejected. The error kind is informative, and so is the order below, which \
                 is the reference order of niscoa-crypto (PROTOCOL 5). Decoding is bech32m only (BIP-350).",
        "order": "checks run in this order: longer than 64 bytes (WrongLength), any upper-case character \
                  (NotLowerCase), bech32m checksum (NotBech32m), hrp (WrongHrp), length other than 64 \
                  (WrongLength), padding (NonZeroPadding), suite id (UnknownSuite)",
        "cross_checked_with": [
            "Python transcription of the BIP-350 reference checksum code builds every text from its case \
             description (tests/crosscheck/primitives.py)",
        ],
        "cases": cases,
    })
}

#[test]
fn zero_payload_frozen() {
    check_vector("address/zero-payload", &zero_payload_vector());
}

#[test]
fn reject_frozen() {
    check_vector("address/reject", &reject_vector());
}

#[test]
#[ignore = "writes tests/vectors/address.*.json when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    write_vector("address/zero-payload", &zero_payload_vector());
    write_vector("address/reject", &reject_vector());
}

#[test]
fn display_is_lower_case_and_64_characters() {
    let a = Address::from_payload([0xff; 33]);
    assert_eq!(a, Err(AddressError::UnknownSuite));
    let mut p = [0xffu8; 33];
    p[0] = SUITE_S1;
    let text = Address::from_payload(p).unwrap().to_string();
    assert_eq!(text.len(), 64);
    assert!(text.starts_with("tnis1"));
    assert!(!text.bytes().any(|b| b.is_ascii_uppercase()));
}

#[test]
fn ord_is_payload_order() {
    let mut a = zero_payload();
    let mut b = zero_payload();
    a[32] = 1;
    b[1] = 1;
    assert!(Address::from_payload(a).unwrap() < Address::from_payload(b).unwrap());
}

// ---- BIP-350: the pinned bech32 crate --------------------------------------------------------------

/// The strings between `<tt>` and `</tt>` of one list in the BIP-350 excerpt, with the byte the
/// list item prefixes (for example `0x20 + <tt>1xj0phk</tt>`).
fn bip350_list(after: &str) -> Vec<String> {
    let text = std::fs::read_to_string(common::data_path("bip350/test-vectors-bech32m.mediawiki")).unwrap();
    let start = text.find(after).unwrap() + after.len();
    let mut out = Vec::new();
    for line in text[start..].lines().skip(1) {
        let Some(item) = line.strip_prefix("* ") else {
            break;
        };
        let open = item.find("<tt>").unwrap();
        let close = item.find("</tt>").unwrap();
        let mut s = String::new();
        if let Some(prefix) = item[..open].strip_suffix(" + ") {
            let byte = u32::from_str_radix(prefix.trim_start_matches("0x"), 16).unwrap();
            s.push(char::from_u32(byte).unwrap());
        }
        s.push_str(&item[open + 4..close]);
        out.push(s);
    }
    out
}

#[test]
fn bip350_valid_strings_pass_the_bech32m_check() {
    let valid = bip350_list("The following strings are valid Bech32m:");
    assert_eq!(valid.len(), 7);
    for s in &valid {
        let checked = bech32::primitives::decode::CheckedHrpstring::new::<Bech32m>(s);
        assert!(checked.is_ok(), "{s}");
        // Bech32m and original bech32 never both accept a string.
        assert!(
            bech32::primitives::decode::CheckedHrpstring::new::<Bech32>(s).is_err(),
            "{s}"
        );
        // None of them is a Niscoa address.
        assert!(s.parse::<Address>().is_err(), "{s}");
    }
}

#[test]
fn bip350_invalid_strings_fail_the_bech32m_check_or_the_address_rules() {
    let invalid = bip350_list("The following string are not valid Bech32m (with reason for invalidity):");
    assert_eq!(invalid.len(), 14);
    for s in &invalid {
        let checked = bech32::primitives::decode::CheckedHrpstring::new::<Bech32m>(s);
        if s.len() > 90 {
            // The 90-character limit is a segwit rule. CheckedHrpstring does not apply it, and the
            // address decoder refuses anything longer than 64 bytes first.
            assert_eq!(s.parse::<Address>(), Err(AddressError::WrongLength), "{s}");
            continue;
        }
        if s == "M1VUXWEZ" {
            // Upper case: refused by the address decoder before any checksum.
            assert_eq!(s.parse::<Address>(), Err(AddressError::NotLowerCase));
            assert!(checked.is_err(), "{s}");
            continue;
        }
        assert!(checked.is_err(), "{s}");
        assert!(s.parse::<Address>().is_err(), "{s}");
    }
}

// ---- properties ------------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn text_round_trip(commitment in proptest::array::uniform32(any::<u8>())) {
        let mut p = [0u8; 33];
        p[0] = SUITE_S1;
        p[1..].copy_from_slice(&commitment);
        let a = Address::from_payload(p).unwrap();
        let text = a.to_string();
        prop_assert_eq!(text.len(), 64);
        prop_assert_eq!(text.parse::<Address>(), Ok(a));
        let json = serde_json::to_string(&a).unwrap();
        prop_assert_eq!(serde_json::from_str::<Address>(&json).unwrap(), a);
    }

    #[test]
    fn one_changed_character_is_rejected(
        commitment in proptest::array::uniform32(any::<u8>()),
        index in 0usize..64,
        replacement in proptest::sample::select(
            "qpzry9x8gf2tvdw0s3jn54khce6mua7lQPZRY9X8GF2TVDW0S3JN54KHCE6MUA7Lbio1 -".chars().collect::<Vec<_>>()
        ),
    ) {
        let mut p = [0u8; 33];
        p[0] = SUITE_S1;
        p[1..].copy_from_slice(&commitment);
        let text = Address::from_payload(p).unwrap().to_string();
        let mut chars: Vec<char> = text.chars().collect();
        prop_assume!(chars[index] != replacement);
        chars[index] = replacement;
        let changed: String = chars.into_iter().collect();
        prop_assert!(changed.parse::<Address>().is_err(), "{} accepted", changed);
    }

    #[test]
    fn arbitrary_text_never_panics(s in "\\PC{0,80}") {
        let _ = s.parse::<Address>();
    }
}

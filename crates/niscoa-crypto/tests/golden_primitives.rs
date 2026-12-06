//! JSON golden files of the primitives slice (ARCHITECTURE 3, "JSON golden files"; API 1.9, 2.1),
//! the JSON of `proto::Reason`, and the integrity of the upstream copies in `tests/data`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use niscoa_crypto::proto::Reason;
use niscoa_crypto::{Address, Hash32, sha3_256};
use sha2::{Digest, Sha256};

use common::{check_golden, data_json, data_path, hex, str_of, write_golden};

/// SHA3-256 of the empty string.
fn hash32_example() -> Hash32 {
    sha3_256(&[])
}

/// The "another user" address of API 1.9: suite `0x01`, then 32 bytes `11`.
fn address_example() -> Address {
    let mut payload = [0x11u8; 33];
    payload[0] = 0x01;
    Address::from_payload(payload).unwrap()
}

#[test]
fn hash32_golden() {
    let h = hash32_example();
    // FIPS 202 SHA3-256 of the empty message (also Python hashlib.sha3_256(b"")).
    assert_eq!(
        h.to_string(),
        "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
    );
    check_golden("Hash32", &h);
}

#[test]
fn address_golden() {
    let a = address_example();
    assert_eq!(
        a.to_string(),
        "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459"
    );
    check_golden("Address", &a);
}

#[test]
#[ignore = "writes tests/golden/{Hash32,Address}.json when NISCOA_WRITE_VECTORS=1"]
fn write_goldens() {
    write_golden("Hash32", &hash32_example());
    write_golden("Address", &address_example());
}

#[test]
fn hash32_json_is_strict() {
    let zero = format!("\"{}\"", "0".repeat(64));
    assert_eq!(serde_json::from_str::<Hash32>(&zero).unwrap(), Hash32([0; 32]));
    for bad in [
        format!("\"{}\"", "A".repeat(64)),
        format!("\"{}\"", "0".repeat(63)),
        format!("\"{}\"", "0".repeat(65)),
        format!("\"0x{}\"", "0".repeat(62)),
        format!("\"{}g\"", "0".repeat(63)),
        "\"\"".to_string(),
        "null".to_string(),
        "0".to_string(),
    ] {
        assert!(serde_json::from_str::<Hash32>(&bad).is_err(), "{bad}");
    }
    assert!("A".repeat(64).parse::<Hash32>().is_err());
}

/// Every example address of API 1.9: suite `0x01`, then 32 equal bytes.
#[test]
fn api_example_addresses() {
    let table = [
        (
            0x00,
            "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha",
        ),
        (
            0x11,
            "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459",
        ),
        (
            0x22,
            "tnis1qy3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zykkakmj",
        ),
        (
            0x33,
            "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2",
        ),
        (
            0x44,
            "tnis1q9zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygcjrgs8",
        ),
    ];
    for (byte, text) in table {
        let mut payload = [byte; 33];
        payload[0] = 0x01;
        let a: Address = text.parse().unwrap();
        assert_eq!(a.payload(), &payload, "{text}");
        assert_eq!(a.to_string(), text);
        assert_eq!(serde_json::to_string(&a).unwrap(), format!("\"{text}\""));
        assert_eq!(
            serde_json::from_str::<Address>(&format!("\"{text}\"")).unwrap(),
            a
        );
        assert!(serde_json::from_str::<Address>(&format!("\"{}\"", text.to_uppercase())).is_err());
    }
}

// ---- proto::Reason ---------------------------------------------------------------------------------

#[test]
fn reason_json_is_its_protocol_spelling() {
    let mut seen = BTreeSet::new();
    for r in Reason::ALL {
        let text = r.as_str();
        assert!(seen.insert(text), "{text} twice");
        assert!(
            !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
            "{text}"
        );
        assert_eq!(r.to_string(), text);
        assert_eq!(serde_json::to_string(&r).unwrap(), format!("\"{text}\""));
        assert_eq!(serde_json::from_str::<Reason>(&format!("\"{text}\"")).unwrap(), r);
    }
    assert_eq!(seen.len(), 57);
    // Ruling 44: expiry_too_far follows key_unchanged, the other rotation rule.
    let at = |r: Reason| Reason::ALL.iter().position(|x| *x == r).unwrap();
    assert_eq!(at(Reason::ExpiryTooFar), at(Reason::KeyUnchanged) + 1);
    assert_eq!(Reason::ExpiryTooFar.as_str(), "expiry_too_far");
    assert_eq!(
        serde_json::from_str::<Reason>("\"expiry_too_far\"").unwrap(),
        Reason::ExpiryTooFar
    );
    assert!(serde_json::from_str::<Reason>("\"Malformed\"").is_err());
    assert!(
        serde_json::from_str::<Reason>("\"not_found\"").is_err(),
        "a service error is not a protocol reason"
    );
}

// ---- tests/data ------------------------------------------------------------------------------------

/// The one integrity check of the upstream copies (ruling 46). Every file in `tests/data` is listed
/// in `sources.json` with the SHA-256 it was written with, and nothing else is there. Every entry
/// records the SHA-256 of the upstream file. A whole copy has that same SHA-256. A filtered copy
/// says which upstream file it is a subset of. A file from a git repository names the commit and
/// its URL pins it. A file from the RFC Editor, the IETF draft archive or unicode.org has no commit.
#[test]
fn upstream_copies_are_unchanged() {
    let sources = data_json("sources.json");
    assert_eq!(str_of(&sources, "retrieved"), common::DATE);
    let mut listed = BTreeSet::new();
    for f in sources["files"].as_array().unwrap() {
        let rel = str_of(f, "file");
        for key in ["url", "retrieved", "upstream_sha256", "selection", "sha256"] {
            assert!(f[key].as_str().is_some_and(|s| !s.is_empty()), "{rel}: {key}");
        }
        assert!(
            f.get("licence")
                .is_none_or(|l| l.as_str().is_some_and(|s| !s.is_empty())),
            "{rel}: licence"
        );
        let url = str_of(f, "url");
        if url.starts_with("https://raw.githubusercontent.com/") {
            assert_eq!(str_of(f, "commit").len(), 40, "{rel}");
            assert!(
                url.contains(str_of(f, "commit")),
                "{rel}: the URL pins the commit"
            );
        } else {
            assert!(
                url.starts_with("https://www.rfc-editor.org/")
                    || url.starts_with("https://www.ietf.org/archive/id/")
                    || url.starts_with("https://www.unicode.org/Public/"),
                "{rel}: unexpected source {url}"
            );
            assert!(f["commit"].is_null(), "{rel}");
        }
        let upstream = str_of(f, "upstream_sha256");
        assert!(
            upstream.len() == 64
                && upstream
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "{rel}: upstream_sha256"
        );
        let bytes = std::fs::read(data_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let sha256 = hex(&Sha256::digest(&bytes));
        assert_eq!(sha256, str_of(f, "sha256"), "{rel} changed");
        let selection = str_of(f, "selection");
        if sha256 == upstream {
            assert!(
                selection.starts_with("whole file, byte for byte"),
                "{rel}: {selection}"
            );
        } else {
            let subset =
                format!("subset of upstream file {url} (sha256 {upstream}), entries copied verbatim");
            assert!(
                selection.starts_with(&subset),
                "{rel}: the selection starts with {subset:?}"
            );
        }
        assert!(listed.insert(rel.to_string()), "{rel} is listed twice");
    }
    let mut present = BTreeSet::new();
    collect(&data_path(""), "", &mut present);
    present.remove("sources.json");
    assert_eq!(present, listed);
}

fn collect(dir: &Path, prefix: &str, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if entry.file_type().unwrap().is_dir() {
            collect(&entry.path(), &rel, out);
        } else {
            out.insert(rel);
        }
    }
}

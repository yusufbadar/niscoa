//! Helpers of the keys slice: the upstream copies in `tests/data_keys`, their integrity check, and
//! small parsers for the RFC and Internet-Draft text. `tests/common` stays as the primitives slice
//! wrote it.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The date every upstream file of this slice was fetched.
pub const RETRIEVED: &str = "2026-12-06";

/// `tests/data_keys/<rel>`.
pub fn data_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data_keys")
        .join(rel)
}

/// `tests/data_keys/<rel>` as text.
pub fn data_text(rel: &str) -> String {
    std::fs::read_to_string(data_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `tests/data_keys/<rel>` parsed as JSON.
pub fn data_json(rel: &str) -> Value {
    serde_json::from_str(&data_text(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Every file in `tests/data_keys` is listed in its `sources.json` with the SHA-256 it was written
/// with, and nothing else is there. A file from a git repository names the commit, and its URL
/// pins that commit. A file from the RFC Editor, the IETF draft archive or unicode.org has no
/// commit.
pub fn check_upstream_copies() {
    let sources = data_json("sources.json");
    assert_eq!(sources["retrieved"], RETRIEVED);
    let mut listed = BTreeSet::new();
    for f in sources["files"].as_array().unwrap() {
        let rel = f["file"].as_str().unwrap();
        for key in [
            "url",
            "retrieved",
            "upstream_sha256",
            "selection",
            "licence",
            "sha256",
        ] {
            assert!(f[key].as_str().is_some_and(|s| !s.is_empty()), "{rel}: {key}");
        }
        let url = f["url"].as_str().unwrap();
        if url.starts_with("https://raw.githubusercontent.com/") {
            let commit = f["commit"].as_str().unwrap();
            assert_eq!(commit.len(), 40, "{rel}");
            assert!(url.contains(commit), "{rel}: the URL pins the commit");
        } else {
            assert!(
                url.starts_with("https://www.rfc-editor.org/")
                    || url.starts_with("https://www.ietf.org/archive/id/")
                    || url.starts_with("https://www.unicode.org/Public/"),
                "{rel}: unexpected source {url}"
            );
            assert!(f["commit"].is_null(), "{rel}");
        }
        let bytes = std::fs::read(data_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(
            hex::encode(Sha256::digest(&bytes)),
            f["sha256"].as_str().unwrap(),
            "{rel} changed"
        );
        if f["selection"].as_str().unwrap().starts_with("whole file") {
            assert_eq!(f["sha256"], f["upstream_sha256"], "{rel}");
        }
        listed.insert(rel.to_string());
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

/// Bytes written as two-digit hex tokens (`01 02 ..`), possibly over several lines.
///
/// Finds the first line whose trimmed text starts with `label`, takes the tokens after the label,
/// and continues on the following lines until `n` bytes are read.
pub fn spaced_hex_field(text: &str, label: &str, n: usize) -> Vec<u8> {
    let mut lines = text.lines().skip_while(|l| !l.trim_start().starts_with(label));
    let first = lines
        .next()
        .unwrap_or_else(|| panic!("no line starts with {label}"));
    let mut out = Vec::new();
    let take = |out: &mut Vec<u8>, s: &str| {
        for token in s.split_whitespace() {
            if out.len() == n {
                break;
            }
            assert_eq!(token.len(), 2, "{label}: token {token}");
            out.push(u8::from_str_radix(token, 16).unwrap());
        }
    };
    take(&mut out, &first.trim_start()[label.len()..]);
    for line in lines {
        if out.len() == n {
            break;
        }
        take(&mut out, line);
    }
    assert_eq!(out.len(), n, "{label}");
    out
}

/// The hex block under a heading such as `Plaintext:` in the "developer-friendly" appendix of
/// draft-irtf-cfrg-xchacha-03: every non-blank line after the heading up to the next heading,
/// with white space removed.
pub fn hex_block_after(text: &str, heading: &str) -> Vec<u8> {
    let mut lines = text.lines().skip_while(|l| l.trim() != heading);
    assert!(lines.next().is_some(), "no heading {heading}");
    let mut hex = String::new();
    for line in lines {
        let t = line.trim();
        if t.ends_with(':') {
            break;
        }
        hex.extend(t.chars().filter(|c| !c.is_whitespace()));
    }
    hex::decode(&hex).unwrap_or_else(|e| panic!("{heading}: {e}"))
}

/// ChaCha20 quarter round (RFC 8439 section 2.1).
fn quarter_round(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]);
    s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_left(7);
}

/// 20 rounds: 10 column rounds interleaved with 10 diagonal rounds.
fn rounds(s: &mut [u32; 16]) {
    for _ in 0..10 {
        quarter_round(s, 0, 4, 8, 12);
        quarter_round(s, 1, 5, 9, 13);
        quarter_round(s, 2, 6, 10, 14);
        quarter_round(s, 3, 7, 11, 15);
        quarter_round(s, 0, 5, 10, 15);
        quarter_round(s, 1, 6, 11, 12);
        quarter_round(s, 2, 7, 8, 13);
        quarter_round(s, 3, 4, 9, 14);
    }
}

fn words_le(bytes: &[u8]) -> impl Iterator<Item = u32> + '_ {
    bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c))
}

/// The ChaCha state: constants, key, then `input` (16 bytes) as little-endian words.
fn state(key: &[u8; 32], input: &[u8; 16]) -> [u32; 16] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for (o, w) in s[4..12].iter_mut().zip(words_le(key)) {
        *o = w;
    }
    for (o, w) in s[12..].iter_mut().zip(words_le(input)) {
        *o = w;
    }
    s
}

/// HChaCha20, transcribed from draft-irtf-cfrg-xchacha-03 section 2.2: the ChaCha20 state with
/// the 16-byte input in place of counter and nonce, 20 rounds, no final addition, then the first
/// and last rows in little-endian order.
pub fn hchacha20(key: &[u8; 32], input: &[u8; 16]) -> [u8; 32] {
    let mut s = state(key, input);
    rounds(&mut s);
    let mut out = [0u8; 32];
    for (o, w) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(s[..4].iter().chain(s[12..].iter()))
    {
        *o = w.to_le_bytes();
    }
    out
}

/// One ChaCha20 block (RFC 8439 section 2.3) with a 32-bit counter and a 12-byte nonce.
pub fn chacha20_block(key: &[u8; 32], counter: u32, nonce: &[u8; 12]) -> [u8; 64] {
    let mut input = [0u8; 16];
    input[..4].copy_from_slice(&counter.to_le_bytes());
    input[4..].copy_from_slice(nonce);
    let start = state(key, &input);
    let mut s = start;
    rounds(&mut s);
    let mut out = [0u8; 64];
    for ((o, w), x) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(s.iter())
        .zip(start.iter())
    {
        *o = w.wrapping_add(*x).to_le_bytes();
    }
    out
}

/// HMAC-SHA-512 (RFC 2104) built here from `sha2`, independently of `hmac` and of `bitcoin_hashes`.
pub fn hmac_sha512(key: &[u8], message: &[u8]) -> [u8; 64] {
    use sha2::Sha512;
    let mut k = [0u8; 128];
    if key.len() > 128 {
        k[..64].copy_from_slice(&Sha512::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let inner = Sha512::new().chain_update(&ipad).chain_update(message).finalize();
    Sha512::new()
        .chain_update(&opad)
        .chain_update(inner)
        .finalize()
        .into()
}

/// PBKDF2-HMAC-SHA-512 (RFC 8018 section 5.2) for one or more 64-byte blocks.
pub fn pbkdf2_hmac_sha512(password: &[u8], salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut block = 1u32;
    while out.len() < len {
        let mut s = salt.to_vec();
        s.extend_from_slice(&block.to_be_bytes());
        let mut u = hmac_sha512(password, &s);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha512(password, &u);
            for (a, b) in t.iter_mut().zip(u.iter()) {
                *a ^= b;
            }
        }
        out.extend_from_slice(&t);
        block += 1;
    }
    out.truncate(len);
    out
}

/// HKDF-SHA-512 (RFC 5869) built on [`hmac_sha512`], independently of the `hkdf` crate.
pub fn hkdf_sha512(salt: &[u8], ikm: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let prk = hmac_sha512(salt, ikm);
    let mut out = Vec::new();
    let mut t: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while out.len() < len {
        let mut m = t.clone();
        m.extend_from_slice(info);
        m.push(counter);
        t = hmac_sha512(&prk, &m).to_vec();
        out.extend_from_slice(&t);
        // After block 255 the loop ends, so the wrap is never used.
        counter = counter.wrapping_add(1);
    }
    out.truncate(len);
    out
}

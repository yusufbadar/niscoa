//! Shared helpers for the integration tests: paths, hex and base64, test entropy, and the vector
//! loader. `keys` holds the text parsers and second implementations of the keys slice, `encoding`
//! the fixtures of the encoding slice.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::path::PathBuf;

use niscoa_crypto::{CryptoError, Entropy};
use serde_json::Value;

/// The date every upstream file was fetched and every Niscoa KAT was created.
pub const DATE: &str = "2026-12-06";

/// `tests/data/<rel>`.
pub fn data_path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(rel)
}

/// `tests/data/<rel>` as text.
pub fn data_text(rel: &str) -> String {
    std::fs::read_to_string(data_path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `tests/data/<rel>` parsed as JSON.
pub fn data_json(rel: &str) -> Value {
    serde_json::from_str(&data_text(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `tests/vectors/<name with / replaced by .>.json`.
pub fn vector_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors")
        .join(format!("{}.json", name.replace('/', ".")))
}

/// `tests/golden/<file>`.
pub fn golden_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(file)
}

/// Compares a recomputed vector with its frozen file.
///
/// A missing file fails the test. `write_vector` creates it.
pub fn check_vector(name: &str, recomputed: &Value) {
    let path = vector_path(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("vector {name} is not frozen yet: run the ignored writer test with NISCOA_WRITE_VECTORS=1")
    });
    let frozen: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        &frozen,
        recomputed,
        "vector {name} differs from its frozen file {}",
        path.display()
    );
}

/// Writes a vector file when `NISCOA_WRITE_VECTORS=1` and the file does not exist. Never
/// overwrites a frozen vector.
pub fn write_vector(name: &str, value: &Value) {
    if std::env::var("NISCOA_WRITE_VECTORS").as_deref() != Ok("1") {
        eprintln!("set NISCOA_WRITE_VECTORS=1 to write {name}");
        return;
    }
    let path = vector_path(name);
    if path.exists() {
        eprintln!("{} exists; not overwritten", path.display());
        return;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = serde_json::to_string_pretty(value).unwrap();
    text.push('\n');
    std::fs::write(&path, text).unwrap();
    eprintln!("wrote {}", path.display());
}

/// Compares the JSON of `value` with `tests/golden/<name>.json` and reads the file back
/// (ARCHITECTURE 3, "JSON golden files"). A missing file fails the test. `write_golden` creates it.
pub fn check_golden<T>(name: &str, value: &T)
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let path = golden_path(&format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!("golden {name} is not written yet: run the ignored writer test with NISCOA_WRITE_VECTORS=1")
    });
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file, serde_json::to_value(value).unwrap(), "golden {name}");
    assert_eq!(
        &serde_json::from_str::<T>(&text).unwrap(),
        value,
        "golden {name} read back"
    );
}

/// Writes `tests/golden/<name>.json` when `NISCOA_WRITE_VECTORS=1` and the file does not exist.
/// Never overwrites one.
pub fn write_golden<T: serde::Serialize>(name: &str, value: &T) {
    if std::env::var("NISCOA_WRITE_VECTORS").as_deref() != Ok("1") {
        eprintln!("set NISCOA_WRITE_VECTORS=1 to write golden {name}");
        return;
    }
    let path = golden_path(&format!("{name}.json"));
    if path.exists() {
        eprintln!("{} exists; not overwritten", path.display());
        return;
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = serde_json::to_string_pretty(value).unwrap();
    text.push('\n');
    std::fs::write(&path, text).unwrap();
    eprintln!("wrote {}", path.display());
}

/// The frozen vector `name`.
pub fn load_vector(name: &str) -> Value {
    let text = std::fs::read_to_string(vector_path(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// Hex of `bytes`, lower case.
pub fn hex(bytes: &[u8]) -> String {
    ::hex::encode(bytes)
}

/// Bytes of a hex string in either case (upstream files use both).
pub fn unhex(text: &str) -> Vec<u8> {
    ::hex::decode(text).unwrap_or_else(|e| panic!("bad hex {text:.20}: {e}"))
}

/// `N` bytes of a hex string.
pub fn unhex_array<const N: usize>(text: &str) -> [u8; N] {
    unhex(text)
        .try_into()
        .unwrap_or_else(|v: Vec<u8>| panic!("expected {N} bytes, got {}", v.len()))
}

/// The string at `key` of a JSON object.
pub fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_else(|| panic!("no string at {key}"))
}

/// Bytes of the hex string at `key`.
pub fn hex_of(v: &Value, key: &str) -> Vec<u8> {
    unhex(str_of(v, key))
}

/// Standard base64 with padding (RFC 4648 section 4), strict.
pub fn unbase64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = text.as_bytes();
    assert_eq!(bytes.len() % 4, 0, "base64 length");
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for (n, chunk) in bytes.chunks(4).enumerate() {
        let last = n + 1 == bytes.len() / 4;
        let mut acc = 0u32;
        let mut pad = 0;
        for &c in chunk {
            acc <<= 6;
            if c == b'=' {
                assert!(last, "padding inside base64");
                pad += 1;
            } else {
                assert_eq!(pad, 0, "data after padding");
                acc |= ALPHABET.iter().position(|&a| a == c).expect("base64 character") as u32;
            }
        }
        let b = acc.to_be_bytes();
        out.extend_from_slice(&b[1..4 - pad]);
    }
    out
}

/// Hands out fixed bytes in order. Fails when they run out.
pub struct FixedEntropy {
    bytes: Vec<u8>,
}

impl FixedEntropy {
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: bytes.to_vec(),
        }
    }

    /// Bytes not handed out yet.
    pub fn left(&self) -> usize {
        self.bytes.len()
    }
}

impl Entropy for FixedEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
        if out.len() > self.bytes.len() {
            return Err(CryptoError::Entropy);
        }
        let rest = self.bytes.split_off(out.len());
        out.copy_from_slice(&self.bytes);
        self.bytes = rest;
        Ok(())
    }
}

/// Hands out `bytes` to exactly one `fill` of the same length. Every other call fails.
pub struct OneShotEntropy {
    bytes: Option<Vec<u8>>,
}

impl OneShotEntropy {
    pub fn new(bytes: &[u8]) -> Self {
        Self {
            bytes: Some(bytes.to_vec()),
        }
    }

    /// Whether the bytes were handed out.
    pub fn used(&self) -> bool {
        self.bytes.is_none()
    }
}

impl Entropy for OneShotEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), CryptoError> {
        match self.bytes.take() {
            Some(b) if b.len() == out.len() => {
                out.copy_from_slice(&b);
                Ok(())
            }
            _ => Err(CryptoError::Entropy),
        }
    }
}

/// Always fails.
pub struct FailingEntropy;

impl Entropy for FailingEntropy {
    fn fill(&mut self, _out: &mut [u8]) -> Result<(), CryptoError> {
        Err(CryptoError::Entropy)
    }
}

/// Fails with an error other than `Entropy`.
pub struct OddFailingEntropy;

impl Entropy for OddFailingEntropy {
    fn fill(&mut self, _out: &mut [u8]) -> Result<(), CryptoError> {
        Err(CryptoError::InvalidLength)
    }
}

/// `0, 1, 2, ...` for `n` bytes starting at `start`.
pub fn counting(start: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| start.wrapping_add(i as u8)).collect()
}

/// The composite message representative, built here by hand from PROTOCOL 3.1 and RFC 10073,
/// independently of the crate.
pub fn m_prime(label: &[u8], ctx: &[u8], message: &[u8]) -> Vec<u8> {
    use sha2::Digest;
    let mut out = b"CompositeAlgorithmSignatures2025".to_vec();
    out.extend_from_slice(label);
    out.push(u8::try_from(ctx.len()).unwrap());
    out.extend_from_slice(ctx);
    out.extend_from_slice(&sha2::Sha512::digest(message));
    out
}

pub const LABEL_ACCOUNT: &[u8] = b"NISCOA-V1-MLDSA87-Ed25519-SHA512";
pub const LABEL_SESSION: &[u8] = b"NISCOA-V1-MLDSA65-Ed25519-SHA512";

pub mod encoding;
pub mod kat_messages;
pub mod keys;
pub mod rfc8032;

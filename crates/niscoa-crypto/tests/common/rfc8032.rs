//! A reader for the verbatim text of RFC 8032 section 7.1 in `tests/data/rfc8032/section-7.1.txt`.
//!
//! Shared by the integration tests and the unit tests in `src/kat_tests.rs`.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

/// One `-----TEST` block.
pub struct Case {
    pub name: String,
    pub secret_key: [u8; 32],
    pub public_key: [u8; 32],
    pub message: Vec<u8>,
    pub signature: [u8; 64],
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    None,
    Algorithm,
    Secret,
    Public,
    Message,
    Signature,
}

fn is_hex_line(line: &str) -> bool {
    !line.is_empty() && line.len().is_multiple_of(2) && line.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses every test of the section. Page footers, headers and form feeds are skipped. The stated
/// message length is checked.
pub fn parse(text: &str) -> Vec<Case> {
    struct Building {
        name: String,
        algorithm: String,
        hex: [String; 4],
        declared_len: usize,
    }
    let mut out = Vec::new();
    let mut cur: Option<Building> = None;
    let mut field = Field::None;

    let finish = |b: Building, out: &mut Vec<Case>| {
        assert_eq!(b.algorithm, "Ed25519", "{}", b.name);
        let message = hex::decode(&b.hex[2]).unwrap();
        assert_eq!(message.len(), b.declared_len, "{}", b.name);
        out.push(Case {
            name: b.name,
            secret_key: hex::decode(&b.hex[0]).unwrap().try_into().unwrap(),
            public_key: hex::decode(&b.hex[1]).unwrap().try_into().unwrap(),
            message,
            signature: hex::decode(&b.hex[3]).unwrap().try_into().unwrap(),
        });
    };

    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("-----") {
            if let Some(b) = cur.take() {
                finish(b, &mut out);
            }
            if let Some(name) = rest.strip_prefix("TEST ") {
                cur = Some(Building {
                    name: format!("TEST {name}"),
                    algorithm: String::new(),
                    hex: Default::default(),
                    declared_len: 0,
                });
            }
            field = Field::None;
            continue;
        }
        let Some(b) = cur.as_mut() else { continue };
        if line == "ALGORITHM:" {
            field = Field::Algorithm;
        } else if line == "SECRET KEY:" {
            field = Field::Secret;
        } else if line == "PUBLIC KEY:" {
            field = Field::Public;
        } else if let Some(rest) = line.strip_prefix("MESSAGE (length ") {
            b.declared_len = rest.split(' ').next().unwrap().parse().unwrap();
            field = Field::Message;
        } else if line == "SIGNATURE:" {
            field = Field::Signature;
        } else if field == Field::Algorithm && !line.is_empty() {
            b.algorithm = line.to_string();
            field = Field::None;
        } else if is_hex_line(line) {
            let slot = match field {
                Field::Secret => 0,
                Field::Public => 1,
                Field::Message => 2,
                Field::Signature => 3,
                Field::None | Field::Algorithm => panic!("hex outside a field: {line}"),
            };
            b.hex[slot].push_str(line);
        }
    }
    assert!(cur.is_none(), "unterminated test");
    out
}

/// The tests of `tests/data/rfc8032/section-7.1.txt`.
pub fn cases() -> Vec<Case> {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rfc8032/section-7.1.txt");
    parse(&std::fs::read_to_string(path).unwrap())
}

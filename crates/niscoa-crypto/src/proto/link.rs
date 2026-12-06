//! Wallet links (PROTOCOL 9): the legacy identity, the link scheme, the live link record, and the
//! origin grammar of PROTOCOL 9.3.

use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Address;
use crate::hexfmt;
use crate::nce::{Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;

/// How a legacy wallet signed a link statement (PROTOCOL 7.3, 9.4). JSON: `"eip191"`,
/// `"bip322_simple"`, `"solana_raw"`.
///
/// NCE tags: `Eip191` 1, `Bip322Simple` 2, `SolanaRaw` 4. Tags 3 and 5 are reserved and do not
/// decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyScheme {
    /// EIP-191 `personal_sign` of the statement (EVM).
    Eip191,
    /// BIP-322 "simple" signature, P2WPKH only (Bitcoin).
    Bip322Simple,
    /// Raw Ed25519 over the statement bytes (Solana).
    SolanaRaw,
}

impl Canonical for LegacyScheme {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u8(match self {
            Self::Eip191 => 1,
            Self::Bip322Simple => 2,
            Self::SolanaRaw => 4,
        });
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            1 => Ok(Self::Eip191),
            2 => Ok(Self::Bip322Simple),
            4 => Ok(Self::SolanaRaw),
            _ => Err(NceError::InvalidTag),
        }
    }
}

/// A legacy account (PROTOCOL 9.2).
///
/// NCE: tag 1 `Evm` then 20 bytes, tag 2 `BitcoinP2wpkh` then 20 bytes, tag 3 `Solana` then 32
/// bytes. `Ord` is the byte order of that encoding, the order of the link index.
///
/// Display, FromStr and JSON use the normalised text and nothing else:
///
/// | Variant | Normalised text |
/// |---|---|
/// | `Evm` | `eip155:0x` then 40 lower-case hex digits |
/// | `BitcoinP2wpkh` | `bip122:` then the lower-case BIP-173 bech32 address, hrp `bc`, witness version 0 |
/// | `Solana` | `solana:` then the base58 public key (Bitcoin alphabet) |
///
/// FromStr is exact: it accepts the normalised text only. The other user spellings of PROTOCOL
/// 9.2 (no prefix, upper case, EIP-55) are converted by `niscoa-wallet`, which builds the
/// `LegacyId` from bytes and MUST NOT write the normalised text itself. This crate owns that text,
/// so the ledger, the wallet and JSON never disagree on an identity.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LegacyId {
    /// An EVM account: the 20-byte address.
    Evm {
        /// The address.
        address: [u8; 20],
    },
    /// A Bitcoin mainnet P2WPKH account: the 20-byte witness program.
    BitcoinP2wpkh {
        /// The witness program.
        program: [u8; 20],
    },
    /// A Solana account: the 32-byte Ed25519 public key.
    Solana {
        /// The public key.
        pubkey: [u8; 32],
    },
}

const EVM_PREFIX: &str = "eip155:0x";
const BITCOIN_PREFIX: &str = "bip122:";
const SOLANA_PREFIX: &str = "solana:";
/// A mainnet P2WPKH address is 42 characters (PROTOCOL 9.2).
const P2WPKH_TEXT_LEN: usize = 42;
/// Base58 of 32 bytes is at most 44 characters.
const SOLANA_TEXT_MAX: usize = 44;

impl LegacyId {
    /// The NCE tag of the variant.
    const fn tag(&self) -> u8 {
        match self {
            Self::Evm { .. } => 1,
            Self::BitcoinP2wpkh { .. } => 2,
            Self::Solana { .. } => 3,
        }
    }

    /// The identity bytes, without the tag.
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Evm { address } => address,
            Self::BitcoinP2wpkh { program } => program,
            Self::Solana { pubkey } => pubkey,
        }
    }

    /// The NCE length: one tag byte and the identity bytes.
    pub(crate) fn nce_len(&self) -> usize {
        self.bytes().len().saturating_add(1)
    }
}

/// The normalised text of PROTOCOL 9.2. The only writer of that text.
impl fmt::Display for LegacyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Evm { address } => {
                f.write_str(EVM_PREFIX)?;
                hexfmt::write(f, address)
            }
            Self::BitcoinP2wpkh { program } => {
                let text = bech32::segwit::encode_v0(bech32::hrp::BC, program).map_err(|_| fmt::Error)?;
                f.write_str(BITCOIN_PREFIX)?;
                f.write_str(&text)
            }
            Self::Solana { pubkey } => {
                f.write_str(SOLANA_PREFIX)?;
                f.write_str(&bs58::encode(pubkey).into_string())
            }
        }
    }
}

impl fmt::Debug for LegacyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LegacyId({self})")
    }
}

/// The text is not the normalised text of a legacy identity (PROTOCOL 9.2).
///
/// The error of the exact FromStr of [`LegacyId`]. It carries nothing and has no NCE.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not the normalised text of a legacy identity")]
pub struct ParseLegacyIdError;

fn parse_evm(hex_digits: &str) -> Option<LegacyId> {
    let mut address = [0u8; 20];
    hexfmt::decode_into(hex_digits, &mut address).then_some(LegacyId::Evm { address })
}

fn parse_bitcoin(text: &str) -> Option<LegacyId> {
    // The length is checked before the decoder allocates anything.
    if text.len() != P2WPKH_TEXT_LEN {
        return None;
    }
    let (hrp, version, program) = bech32::segwit::decode(text).ok()?;
    if hrp != bech32::hrp::BC || version != bech32::segwit::VERSION_0 {
        return None;
    }
    let program: [u8; 20] = program.try_into().ok()?;
    let id = LegacyId::BitcoinP2wpkh { program };
    // Exact match: the decoder also accepts upper case, the normalised text does not.
    (bech32::segwit::encode_v0(bech32::hrp::BC, &program).ok()? == text).then_some(id)
}

fn parse_solana(text: &str) -> Option<LegacyId> {
    if text.is_empty() || text.len() > SOLANA_TEXT_MAX {
        return None;
    }
    let pubkey: [u8; 32] = bs58::decode(text).into_vec().ok()?.try_into().ok()?;
    // Exact match: the text must re-encode to itself (PROTOCOL 9.2).
    (bs58::encode(pubkey).into_string() == text).then_some(LegacyId::Solana { pubkey })
}

/// Accepts the normalised text of PROTOCOL 9.2 only, so `parse` then `to_string` gives the input.
impl FromStr for LegacyId {
    type Err = ParseLegacyIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let id = if let Some(rest) = s.strip_prefix(EVM_PREFIX) {
            parse_evm(rest)
        } else if let Some(rest) = s.strip_prefix(BITCOIN_PREFIX) {
            parse_bitcoin(rest)
        } else if let Some(rest) = s.strip_prefix(SOLANA_PREFIX) {
            parse_solana(rest)
        } else {
            None
        };
        id.ok_or(ParseLegacyIdError)
    }
}

/// JSON is the normalised text of PROTOCOL 9.2, written by Display.
impl Serialize for LegacyId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// JSON is the normalised text of PROTOCOL 9.2, read by FromStr.
impl<'de> Deserialize<'de> for LegacyId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_str(hexfmt::StrVisitor {
            expecting: "the normalised text of a legacy identity",
            parse: |text: &str| text.parse().ok(),
        })
    }
}

impl Canonical for LegacyId {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u8(self.tag());
        enc.raw(self.bytes());
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            1 => Ok(Self::Evm { address: dec.raw()? }),
            2 => Ok(Self::BitcoinP2wpkh { program: dec.raw()? }),
            3 => Ok(Self::Solana { pubkey: dec.raw()? }),
            _ => Err(NceError::InvalidTag),
        }
    }
}

/// The origin grammar of PROTOCOL 9.3: a scheme, a host and an optional port, at most 128 bytes.
///
/// - The scheme is `https://` or `http://`. `http://` is allowed only when the host is
///   `localhost` or an IPv4 address in 127.0.0.0/8, a loopback host of W3C Secure Contexts.
/// - The host is a dotted-quad IPv4 address, four numbers from 0 to 255 without leading zeros, or
///   a DNS name of at most 253 bytes. Its labels are 1 to 63 bytes of `a-z`, `0-9` and `-`, none
///   starts or ends with `-`, and the last one starts with a letter.
/// - The port is `:` and a number from 1 to 65535 without a leading zero, and not the default
///   port of the scheme (80 for http, 443 for https).
/// - No path, no trailing slash.
///
/// Every origin then has one spelling, so string equality is origin equality, as the WHATWG URL
/// Standard serialises origins.
pub(crate) fn is_origin(text: &str) -> bool {
    if text.len() > super::MAX_ORIGIN_BYTES {
        return false;
    }
    let (secure, rest) = if let Some(rest) = text.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix("http://") {
        (false, rest)
    } else {
        return false;
    };
    let (host, port) = match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    let ipv4 = ipv4_octets(host);
    let host_ok = ipv4.is_some() || is_dns_name(host);
    let loopback = host == "localhost" || matches!(ipv4, Some([127, ..]));
    let default_port = if secure { 443 } else { 80 };
    let port_ok = port.is_none_or(|p| port_number(p).is_some_and(|n| n != default_port));
    host_ok && (secure || loopback) && port_ok
}

/// 1 to `max_digits` ASCII digits without a leading zero. A lone `0` is allowed.
fn decimal(text: &str, max_digits: usize) -> Option<u32> {
    let digits = !text.is_empty() && text.len() <= max_digits && text.bytes().all(|b| b.is_ascii_digit());
    if !digits || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    text.parse().ok()
}

/// A dotted-quad IPv4 address: four numbers from 0 to 255 without leading zeros.
fn ipv4_octets(host: &str) -> Option<[u8; 4]> {
    let mut out = [0u8; 4];
    let mut parts = host.split('.');
    for octet in &mut out {
        *octet = u8::try_from(decimal(parts.next()?, 3)?).ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// A port from 1 to 65535 without a leading zero.
fn port_number(text: &str) -> Option<u16> {
    u16::try_from(decimal(text, 5)?).ok().filter(|n| *n != 0)
}

/// A DNS name of at most 253 bytes. Labels of 1 to 63 bytes of `a-z`, `0-9` and `-`, none starts or
/// ends with `-`, and the last label starts with a letter.
fn is_dns_name(host: &str) -> bool {
    let labels_ok = host.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    });
    let last_ok = host
        .rsplit('.')
        .next()
        .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_lowercase()));
    (1..=253).contains(&host.len()) && labels_ok && last_ok
}

/// `string(128)` that is an origin: the length first (`TooLong`), then the grammar
/// (`InvalidText`).
pub(crate) fn encode_origin(enc: &mut Encoder, origin: &str) -> Result<(), NceError> {
    if origin.len() > super::MAX_ORIGIN_BYTES {
        return Err(NceError::TooLong);
    }
    if !is_origin(origin) {
        return Err(NceError::InvalidText);
    }
    enc.string(origin, wire::ORIGIN_BYTES)
}

/// Reads `string(128)` and checks the origin grammar.
pub(crate) fn decode_origin(dec: &mut Decoder<'_>) -> Result<String, NceError> {
    let origin = dec.string(wire::ORIGIN_BYTES)?;
    if is_origin(&origin) {
        Ok(origin)
    } else {
        Err(NceError::InvalidText)
    }
}

/// An origin as a list item: [`Canonical`] for `list<string(128)>` of `ChainParams.link_origins`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin(pub(crate) String);

impl Canonical for Origin {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_origin(enc, &self.0)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        decode_origin(dec).map(Self)
    }
}

/// The live link of one legacy identity (PROTOCOL 9.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkRecord {
    /// The legacy identity.
    pub legacy_id: LegacyId,
    /// The Niscoa account that sent the `Link`.
    pub account: Address,
    /// The scheme.
    pub scheme: LegacyScheme,
    /// The origin of the statement.
    pub origin: String,
    /// The link nonce.
    #[serde(with = "crate::hexfmt::array")]
    pub nonce: [u8; 16],
    /// When the statement was issued.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub issued_at_ms: u64,
    /// When the statement expires.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub expires_at_ms: u64,
    /// The raw legacy signature.
    #[serde(with = "crate::hexfmt::bytes")]
    pub legacy_sig: Vec<u8>,
    /// Height of the block that included the `Link`.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub height: u64,
    /// `time_ms` of that block.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub time_ms: u64,
}

impl Canonical for LinkRecord {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.legacy_id.encode(enc)?;
        self.account.encode(enc)?;
        self.scheme.encode(enc)?;
        encode_origin(enc, &self.origin)?;
        enc.raw(&self.nonce);
        enc.u64(self.issued_at_ms);
        enc.u64(self.expires_at_ms);
        enc.bytes(&self.legacy_sig, wire::LEGACY_SIG_BYTES)?;
        enc.u64(self.height);
        enc.u64(self.time_ms);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            legacy_id: LegacyId::decode(dec)?,
            account: Address::decode(dec)?,
            scheme: LegacyScheme::decode(dec)?,
            origin: decode_origin(dec)?,
            nonce: dec.raw()?,
            issued_at_ms: dec.u64()?,
            expires_at_ms: dec.u64()?,
            legacy_sig: dec.bytes(wire::LEGACY_SIG_BYTES)?,
            height: dec.u64()?,
            time_ms: dec.u64()?,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce::{from_bytes, to_bytes};

    // Public test values of PROTOCOL 9.3: the EIP-55 example address, the BIP-173 example P2WPKH
    // address and the Solana key of 32 zero bytes.
    const EVM: &str = "eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed";
    const BTC: &str = "bip122:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
    const SOL: &str = "solana:11111111111111111111111111111111";

    #[test]
    fn normalised_text_round_trip() {
        for text in [EVM, BTC, SOL] {
            let id: LegacyId = text.parse().unwrap();
            assert_eq!(id.to_string(), text);
            assert_eq!(format!("{id:?}"), format!("LegacyId({text})"));
            let json = serde_json::to_string(&id).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<LegacyId>(&json).unwrap(), id);
        }
        assert_eq!(
            BTC.parse::<LegacyId>().unwrap(),
            LegacyId::BitcoinP2wpkh {
                program: hex::decode("751e76e8199196d454941c45d1b3a323f1433bd6")
                    .unwrap()
                    .try_into()
                    .unwrap()
            }
        );
        assert_eq!(
            SOL.parse::<LegacyId>().unwrap(),
            LegacyId::Solana { pubkey: [0; 32] }
        );
    }

    #[test]
    fn only_the_normalised_text_is_accepted() {
        let rejected = [
            "",
            "eip155:0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", // EIP-55 form
            "eip155:0X5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
            "0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed", // no prefix
            "EIP155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
            "eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1bea",
            " eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
            "eip155:0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed ",
            "bip122:BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4", // upper case
            "bip122:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t5", // checksum
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
            // Taproot (witness version 1, BIP-350 example).
            "bip122:bc1p0xlxvlhemja6c4dqv22uapctqupfhlxm9h8z3k2e72q4k9hcz7vqzk5jj0",
            // Testnet P2WPKH (BIP-173 example).
            "bip122:tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx",
            "solana:1111111111111111111111111111111",   // 31 bytes
            "solana:111111111111111111111111111111111", // 33 bytes
            "solana:0OIl",
            "Solana:11111111111111111111111111111111",
        ];
        for text in rejected {
            assert_eq!(text.parse::<LegacyId>(), Err(ParseLegacyIdError), "{text}");
            assert!(
                serde_json::from_str::<LegacyId>(&format!("\"{text}\"")).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn nce_and_order() {
        let evm: LegacyId = EVM.parse().unwrap();
        let btc: LegacyId = BTC.parse().unwrap();
        let sol: LegacyId = SOL.parse().unwrap();
        let bytes = to_bytes(&evm).unwrap();
        assert_eq!(bytes.len(), 21);
        assert_eq!(bytes[0], 1);
        assert_eq!(to_bytes(&btc).unwrap()[0], 2);
        assert_eq!(to_bytes(&sol).unwrap(), [vec![3], vec![0; 32]].concat());
        for id in [evm, btc, sol] {
            assert_eq!(from_bytes::<LegacyId>(&to_bytes(&id).unwrap()), Ok(id));
            assert_eq!(id.nce_len(), to_bytes(&id).unwrap().len());
        }
        assert_eq!(from_bytes::<LegacyId>(&[0; 21]), Err(NceError::InvalidTag));
        assert_eq!(from_bytes::<LegacyId>(&[4; 33]), Err(NceError::InvalidTag));
        // Ord is the byte order of NCE.
        let mut ids = [sol, btc, evm, LegacyId::Evm { address: [0xff; 20] }];
        ids.sort();
        let mut encoded: Vec<Vec<u8>> = ids.iter().map(|i| to_bytes(i).unwrap()).collect();
        let sorted = encoded.clone();
        encoded.sort();
        assert_eq!(encoded, sorted);
    }

    #[test]
    fn schemes() {
        for (scheme, tag, text) in [
            (LegacyScheme::Eip191, 1u8, "\"eip191\""),
            (LegacyScheme::Bip322Simple, 2, "\"bip322_simple\""),
            (LegacyScheme::SolanaRaw, 4, "\"solana_raw\""),
        ] {
            assert_eq!(to_bytes(&scheme), Ok(vec![tag]));
            assert_eq!(from_bytes::<LegacyScheme>(&[tag]), Ok(scheme));
            assert_eq!(serde_json::to_string(&scheme).unwrap(), text);
        }
        for tag in [0u8, 3, 5, 6, 255] {
            assert_eq!(from_bytes::<LegacyScheme>(&[tag]), Err(NceError::InvalidTag));
        }
    }

    #[test]
    fn origin_grammar() {
        let label63 = format!("https://{}.example", "a".repeat(63));
        // 8 + 59 + 1 + 60 = 128 bytes, two labels below 64 bytes.
        let longest = format!("https://{}.{}", "a".repeat(59), "b".repeat(60));
        assert_eq!(longest.len(), 128);
        for ok in [
            // The devnet defaults (ChainParams::devnet and the node configuration).
            "http://127.0.0.1:8787",
            "http://localhost:5173",
            "http://localhost:8787",
            "http://localhost",
            "http://localhost:1",
            "http://localhost:443",
            "http://localhost:65535",
            "http://127.255.255.255",
            "https://niscoa.example",
            "https://niscoa.example:8443",
            "https://niscoa.example:80",
            "https://a",
            "https://x-1.y2.example",
            "https://1.2.3.4",
            "https://0.0.0.0",
            "https://255.255.255.255:1",
            "https://a1.b",
            label63.as_str(),
            longest.as_str(),
        ] {
            assert!(is_origin(ok), "{ok}");
        }
        let long = format!("https://{}.{}", "a".repeat(59), "b".repeat(61));
        assert_eq!(long.len(), 129);
        let label64 = format!("https://{}.example", "a".repeat(64));
        for bad in [
            "",
            "localhost:8787",
            "ftp://localhost",
            "HTTP://localhost",
            "http://Localhost",
            "http://localhost/",
            "http://localhost:8787/",
            "http://localhost/path",
            "http://",
            "https://",
            "http://:8787",
            "http://localhost:",
            "http://localhost:0",
            "http://localhost:08787",
            "http://localhost:123456",
            "http://localhost:99999",
            "http://localhost:65536",
            "http://127.0.0.1:80443",
            "http://localhost:87a7",
            "http://localhost:8787:1",
            "http://local_host",
            "http://localhost ",
            "http://user@localhost",
            // The default port of the scheme.
            "http://localhost:80",
            "http://127.0.0.1:80",
            "https://example.com:443",
            // http only on a loopback host.
            "http://a",
            "http://example.com",
            "http://niscoa.example:8787",
            "http://128.0.0.1",
            "http://10.0.0.1:8787",
            "http://localhost.example",
            "http://localhost.",
            // Labels.
            "https://example..com",
            "https://.example.com",
            "https://example.com.",
            "https://-a.example",
            "https://a-.example",
            "https://a.-b",
            label64.as_str(),
            // The last label starts with a letter unless the host is an IPv4 address.
            "https://127.1",
            "https://example.123",
            "https://example.1a",
            "https://1.2.3",
            "https://1.2.3.4.5",
            "https://256.1.1.1",
            "https://1.2.3.04",
            "https://01.2.3.4",
            "https://1.2.3.4.",
            "http://127.0.0.01:8787",
            long.as_str(),
        ] {
            assert!(!is_origin(bad), "{bad}");
        }
    }
}

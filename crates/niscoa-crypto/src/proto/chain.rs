//! Genesis and chain parameters (PROTOCOL 8.1, 8.2).
//!
//! Which rules are decode rules follows PROTOCOL 7.4 and ruling 42: a rule about one
//! field is a decode rule, and a rule that relates fields or objects, needs chain state or has its
//! own reason is checked after decoding. Both NCE paths enforce the rules that concern one field:
//! the version, the network name grammar, the network kind, the sorted lists and their maxima, the
//! origin grammar, `block_interval_ms`, `price_tick`, `qty_step` and `min_qty` at least 1, at least
//! one asset, and `link_sunset_height` none. The rules that relate several fields or need a key
//! check belong to [`Chain::new`]: the sequencer address, a well-formed sequencer key, market
//! assets present in `assets`, `min_qty` a multiple of `qty_step`, and `price_tick * qty_step` a
//! multiple of 10^8.

use core::fmt::Debug;
use core::str::FromStr;

use niscoa_types::{Amount, AssetId, MarketId};
use serde::{Deserialize, Serialize};

use crate::keys::AccountPublicKey;
use crate::nce::{self, Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;
use crate::proto::link::Origin;
use crate::proto::tx::{VERSION, encode_version};
use crate::proto::{ChainId, MAX_LINK_ORIGINS};
use crate::{Address, Hash32, sha3_256};

/// Hash tag of `chain_id` (PROTOCOL 7.6).
const TAG_CHAIN: &[u8] = b"NISCOA-CHAIN-V1";

/// Kind of network (PROTOCOL 7.3). JSON: `"testnet"`.
///
/// NCE: `Testnet` is tag 2. Tag 1 is reserved for a main network and does not decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkKind {
    /// Every testnet and devnet (hrp `tnis`).
    Testnet,
}

impl Canonical for NetworkKind {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        match self {
            Self::Testnet => enc.u8(2),
        }
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            2 => Ok(Self::Testnet),
            _ => Err(NceError::InvalidTag),
        }
    }
}

/// The network name grammar of PROTOCOL 8.1: 1 to 32 bytes of `a-z`, `0-9` and `-`. The first
/// and last byte are not `-`.
pub(crate) fn is_network_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes.first() != Some(&b'-')
        && bytes.last() != Some(&b'-')
}

/// The definition of a network (PROTOCOL 8.1). `chain_id` is the SHA3-256 of its NCE under tag
/// `NISCOA-CHAIN-V1`. [`Chain::new`] checks every rule and computes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenesisConfig {
    /// 1.
    pub version: u8,
    /// 1 to 32 bytes of `a-z0-9-`, not starting or ending with `-`.
    pub network_name: String,
    /// `Testnet`.
    pub network_kind: NetworkKind,
    /// When the network was created.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub created_at_ms: u64,
    /// Fresh random bytes.
    #[serde(with = "crate::hexfmt::array")]
    pub salt: [u8; 16],
    /// Address of the sequencer account.
    pub sequencer: Address,
    /// Account key of the sequencer.
    pub sequencer_account_pk: AccountPublicKey,
    /// Recovery commitment of the sequencer.
    pub sequencer_recovery_commit: Hash32,
    /// The chain parameters.
    pub params: ChainParams,
}

impl Canonical for GenesisConfig {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        if self.network_name.len() > 32 {
            return Err(NceError::TooLong);
        }
        if !is_network_name(&self.network_name) {
            return Err(NceError::InvalidText);
        }
        enc.string(&self.network_name, wire::NETWORK_NAME_BYTES)?;
        self.network_kind.encode(enc)?;
        enc.u64(self.created_at_ms);
        enc.raw(&self.salt);
        self.sequencer.encode(enc)?;
        self.sequencer_account_pk.encode(enc)?;
        self.sequencer_recovery_commit.encode(enc)?;
        self.params.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        let network_name = dec.string(wire::NETWORK_NAME_BYTES)?;
        if !is_network_name(&network_name) {
            return Err(NceError::InvalidText);
        }
        Ok(Self {
            version: VERSION,
            network_name,
            network_kind: NetworkKind::decode(dec)?,
            created_at_ms: dec.u64()?,
            salt: dec.raw()?,
            sequencer: Address::decode(dec)?,
            sequencer_account_pk: AccountPublicKey::decode(dec)?,
            sequencer_recovery_commit: Hash32::decode(dec)?,
            params: ChainParams::decode(dec)?,
        })
    }
}

/// The chain parameters (PROTOCOL 8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainParams {
    /// At least 1.
    pub block_interval_ms: u32,
    /// 1 to 32 assets, sorted by `asset`.
    pub assets: Vec<AssetSpec>,
    /// At most 64 markets, sorted by `market`.
    pub markets: Vec<MarketSpec>,
    /// At most 8 origins (PROTOCOL 9.3), sorted.
    pub link_origins: Vec<String>,
    /// Reserved. None in v1.
    #[serde(default, with = "niscoa_types::wire::option_u64_number")]
    pub link_sunset_height: Option<u64>,
}

/// Parses constant text of the devnet defaults. The test `devnet_params_are_valid` parses every
/// literal passed here.
#[allow(clippy::expect_used)]
fn constant<T>(text: &str) -> T
where
    T: FromStr,
    T::Err: Debug,
{
    text.parse().expect("a valid constant")
}

impl ChainParams {
    /// The devnet defaults of PROTOCOL 8.2: 1 000 ms blocks, `NIS` (faucet 1 000) and `USD`
    /// (faucet 10 000), market `NIS-USD` with tick 0.0001, step and minimum 0.01, three local
    /// link origins, no link sunset.
    pub fn devnet() -> Self {
        Self {
            block_interval_ms: 1_000,
            assets: vec![
                AssetSpec {
                    asset: constant("NIS"),
                    faucet_amount: Amount::from_raw(100_000_000_000),
                },
                AssetSpec {
                    asset: constant("USD"),
                    faucet_amount: Amount::from_raw(1_000_000_000_000),
                },
            ],
            markets: vec![MarketSpec {
                market: constant("NIS-USD"),
                price_tick: 10_000,
                qty_step: 1_000_000,
                min_qty: 1_000_000,
            }],
            link_origins: vec![
                "http://127.0.0.1:8787".to_owned(),
                "http://localhost:5173".to_owned(),
                "http://localhost:8787".to_owned(),
            ],
            link_sunset_height: None,
        }
    }

    /// The spec of `asset`, if the chain has it.
    pub fn asset(&self, asset: &AssetId) -> Option<&AssetSpec> {
        self.assets.iter().find(|spec| &spec.asset == asset)
    }

    /// The spec of `market`, if the chain has it.
    pub fn market(&self, market: &MarketId) -> Option<&MarketSpec> {
        self.markets.iter().find(|spec| &spec.market == market)
    }

    /// Every rule of PROTOCOL 8.2: the encoding rules, then the rules across fields.
    fn is_valid(&self) -> bool {
        nce::to_bytes(self).is_ok()
            && self.markets.iter().all(|m| {
                let base_known = self.asset(&m.market.base_asset()).is_some();
                let quote_known = self.asset(&m.market.quote_asset()).is_some();
                let step_divides_min = m.min_qty.checked_rem(m.qty_step) == Some(0);
                let exact_quote = u128::from(m.price_tick)
                    .checked_mul(u128::from(m.qty_step))
                    .and_then(|p| p.checked_rem(u128::from(niscoa_types::SCALE)))
                    == Some(0);
                base_known && quote_known && step_divides_min && exact_quote
            })
    }
}

fn asset_key(spec: &AssetSpec) -> Vec<u8> {
    spec.asset.as_str().as_bytes().to_vec()
}

fn market_key(spec: &MarketSpec) -> Vec<u8> {
    spec.market.as_str().as_bytes().to_vec()
}

fn origin_key(origin: &Origin) -> Vec<u8> {
    origin.0.as_bytes().to_vec()
}

impl Canonical for ChainParams {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        if self.block_interval_ms == 0 {
            return Err(NceError::OutOfRange);
        }
        enc.u32(self.block_interval_ms);
        enc.sorted_list(&self.assets, wire::ASSETS, asset_key)?;
        if self.assets.is_empty() {
            return Err(NceError::OutOfRange);
        }
        enc.sorted_list(&self.markets, wire::MARKETS, market_key)?;
        // The count is checked before the strings are copied into list items.
        if self.link_origins.len() > MAX_LINK_ORIGINS {
            return Err(NceError::TooLong);
        }
        let origins: Vec<Origin> = self.link_origins.iter().cloned().map(Origin).collect();
        enc.sorted_list(&origins, wire::LINK_ORIGINS, origin_key)?;
        if self.link_sunset_height.is_some() {
            return Err(NceError::OutOfRange);
        }
        enc.option::<u64>(&None)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let block_interval_ms = dec.u32()?;
        if block_interval_ms == 0 {
            return Err(NceError::OutOfRange);
        }
        let assets = dec.sorted_list(wire::ASSETS, asset_key)?;
        if assets.is_empty() {
            return Err(NceError::OutOfRange);
        }
        let markets = dec.sorted_list(wire::MARKETS, market_key)?;
        let link_origins = dec
            .sorted_list(wire::LINK_ORIGINS, origin_key)?
            .into_iter()
            .map(|o: Origin| o.0)
            .collect();
        if dec.option::<u64>()?.is_some() {
            return Err(NceError::OutOfRange);
        }
        Ok(Self {
            block_interval_ms,
            assets,
            markets,
            link_origins,
            link_sunset_height: None,
        })
    }
}

/// One asset of the chain (PROTOCOL 8.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetSpec {
    /// The asset.
    pub asset: AssetId,
    /// What one `Faucet` mints. 0 means no faucet.
    pub faucet_amount: Amount,
}

impl Canonical for AssetSpec {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.asset.encode(enc)?;
        self.faucet_amount.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            asset: AssetId::decode(dec)?,
            faucet_amount: Amount::decode(dec)?,
        })
    }
}

/// One market of the chain (PROTOCOL 8.2). The three numbers are raw counts of 10^-8. JSON writes
/// them as decimal strings in whole units (API 1.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketSpec {
    /// The market.
    pub market: MarketId,
    /// At least 1. Every order price is a multiple of it.
    #[serde(with = "whole_units")]
    pub price_tick: u64,
    /// At least 1. Every order quantity is a multiple of it.
    #[serde(with = "whole_units")]
    pub qty_step: u64,
    /// At least 1 and a multiple of `qty_step`.
    #[serde(with = "whole_units")]
    pub min_qty: u64,
}

/// A raw `u64` count of 10^-8 as a decimal string in whole units, as `Qty` writes and reads it.
mod whole_units {
    use niscoa_types::Qty;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(raw: &u64, s: S) -> Result<S::Ok, S::Error> {
        Qty::from_raw(*raw).serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        Qty::deserialize(d).map(Qty::raw)
    }
}

fn at_least_one(v: u64) -> Result<u64, NceError> {
    if v == 0 { Err(NceError::OutOfRange) } else { Ok(v) }
}

impl Canonical for MarketSpec {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.market.encode(enc)?;
        enc.u64(at_least_one(self.price_tick)?);
        enc.u64(at_least_one(self.qty_step)?);
        enc.u64(at_least_one(self.min_qty)?);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            market: MarketId::decode(dec)?,
            price_tick: at_least_one(dec.u64()?)?,
            qty_step: at_least_one(dec.u64()?)?,
            min_qty: at_least_one(dec.u64()?)?,
        })
    }
}

/// Why a `GenesisConfig` is refused (PROTOCOL 8.1, 8.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GenesisError {
    /// `version` is not 1.
    #[error("unsupported genesis version")]
    UnsupportedVersion,
    /// The network name breaks its grammar.
    #[error("invalid network name")]
    InvalidNetworkName,
    /// The sequencer key is not well-formed (PROTOCOL 3.4).
    #[error("the sequencer key is not well-formed")]
    InvalidKey,
    /// `sequencer` is not the address of the sequencer key and commitment.
    #[error("the sequencer address does not match its keys")]
    SequencerMismatch,
    /// The chain parameters break a rule of PROTOCOL 8.2.
    #[error("invalid chain parameters")]
    InvalidParams,
}

/// A validated `GenesisConfig` and its `chain_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    genesis: GenesisConfig,
    chain_id: ChainId,
}

impl Chain {
    /// Checks every rule of PROTOCOL 8.1 and 8.2 and computes
    /// `chain_id = SHA3-256("NISCOA-CHAIN-V1" || NCE(genesis))`.
    ///
    /// Order of the checks: version, network name, sequencer key, sequencer address, parameters.
    /// Five of them relate two fields and are checked after decoding, not by the decoder
    /// (PROTOCOL 7.4): the well-formed sequencer key (PROTOCOL 3.4), the sequencer address, the
    /// assets of every market, `min_qty` as a multiple of `qty_step`, and `price_tick * qty_step` as
    /// a multiple of 10^8.
    ///
    /// # Errors
    ///
    /// The first rule the genesis breaks.
    pub fn new(genesis: GenesisConfig) -> Result<Self, GenesisError> {
        if genesis.version != VERSION {
            return Err(GenesisError::UnsupportedVersion);
        }
        if !is_network_name(&genesis.network_name) {
            return Err(GenesisError::InvalidNetworkName);
        }
        if !genesis.sequencer_account_pk.is_well_formed() {
            return Err(GenesisError::InvalidKey);
        }
        let expected = Address::from_keys(&genesis.sequencer_account_pk, &genesis.sequencer_recovery_commit);
        if genesis.sequencer != expected {
            return Err(GenesisError::SequencerMismatch);
        }
        if !genesis.params.is_valid() {
            return Err(GenesisError::InvalidParams);
        }
        // Every encoding rule was checked above, so this does not fail.
        let bytes = nce::to_bytes(&genesis).map_err(|_| GenesisError::InvalidParams)?;
        let chain_id = sha3_256(&[TAG_CHAIN, &bytes]);
        Ok(Self { genesis, chain_id })
    }

    /// The genesis.
    pub fn genesis(&self) -> &GenesisConfig {
        &self.genesis
    }

    /// The chain id.
    pub fn chain_id(&self) -> &ChainId {
        &self.chain_id
    }

    /// The chain parameters.
    pub fn params(&self) -> &ChainParams {
        &self.genesis.params
    }

    /// The sequencer's address.
    pub fn sequencer(&self) -> &Address {
        &self.genesis.sequencer
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce::{from_bytes, to_bytes};
    use crate::proto::link::is_origin;

    #[test]
    fn devnet_params_are_valid() {
        let p = ChainParams::devnet();
        assert!(p.is_valid());
        let bytes = to_bytes(&p).unwrap();
        assert_eq!(from_bytes::<ChainParams>(&bytes), Ok(p.clone()));
        assert!(p.asset(&"NIS".parse().unwrap()).is_some());
        assert!(p.asset(&"BTC".parse().unwrap()).is_none());
        let m = p.market(&"NIS-USD".parse().unwrap()).unwrap();
        assert_eq!(
            (m.price_tick, m.qty_step, m.min_qty),
            (10_000, 1_000_000, 1_000_000)
        );
        for origin in &p.link_origins {
            assert!(is_origin(origin));
        }
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["markets"][0]["priceTick"], "0.0001");
        assert_eq!(json["markets"][0]["qtyStep"], "0.01");
        assert_eq!(json["assets"][0]["faucetAmount"], "1000");
        assert_eq!(json["assets"][1]["faucetAmount"], "10000");
        assert_eq!(json["linkSunsetHeight"], serde_json::Value::Null);
    }

    #[test]
    fn cross_field_rules_are_checked_by_chain_only() {
        let mut p = ChainParams::devnet();
        p.markets[0].min_qty = 1_500_000;
        assert!(to_bytes(&p).is_ok(), "an encoding rule does not cover it");
        assert!(!p.is_valid());

        let mut p = ChainParams::devnet();
        p.markets[0].price_tick = 1;
        assert!(to_bytes(&p).is_ok());
        assert!(!p.is_valid(), "tick * step not a multiple of 10^8");

        let mut p = ChainParams::devnet();
        p.markets[0].market = "BTC-USD".parse().unwrap();
        assert!(to_bytes(&p).is_ok());
        assert!(!p.is_valid(), "base asset not in assets");
    }

    /// A valid genesis with an honest sequencer key.
    fn genesis() -> GenesisConfig {
        let pk = crate::AccountSecret::from_seed(&[0x51; 64]).public_key();
        let commit = Hash32([0x52; 32]);
        GenesisConfig {
            version: 1,
            network_name: "niscoa-devnet".to_string(),
            network_kind: NetworkKind::Testnet,
            created_at_ms: 1_796_000_000_000,
            salt: [0x53; 16],
            sequencer: Address::from_keys(&pk, &commit),
            sequencer_account_pk: pk,
            sequencer_recovery_commit: commit,
            params: ChainParams::devnet(),
        }
    }

    /// `g` with another sequencer key and the address of that key, so only the key is wrong.
    fn with_key(mut g: GenesisConfig, bytes: &[u8]) -> GenesisConfig {
        g.sequencer_account_pk = AccountPublicKey::from_bytes(bytes).unwrap();
        g.sequencer = Address::from_keys(&g.sequencer_account_pk, &g.sequencer_recovery_commit);
        g
    }

    #[test]
    fn one_refusal_per_genesis_error() {
        assert!(Chain::new(genesis()).is_ok());
        let key = genesis().sequencer_account_pk.as_bytes().to_vec();

        let mut g = genesis();
        g.version = 2;
        assert_eq!(Chain::new(g).err(), Some(GenesisError::UnsupportedVersion));

        let mut g = genesis();
        g.network_name = "Niscoa".to_string();
        assert_eq!(Chain::new(g).err(), Some(GenesisError::InvalidNetworkName));

        // A mixed-order Ed25519 part: the honest point plus a point of order 8.
        let mut mixed = key.clone();
        let ed = curve25519_dalek::edwards::CompressedEdwardsY(mixed[2592..].try_into().unwrap())
            .decompress()
            .unwrap();
        let t = curve25519_dalek::constants::EIGHT_TORSION[1];
        mixed[2592..].copy_from_slice(&(ed + t).compress().0);
        assert_eq!(
            Chain::new(with_key(genesis(), &mixed)).err(),
            Some(GenesisError::InvalidKey)
        );

        // A degenerate ML-DSA part: polynomial 0 of t1 is zero.
        let mut degenerate = key.clone();
        degenerate[32..352].fill(0);
        assert_eq!(
            Chain::new(with_key(genesis(), &degenerate)).err(),
            Some(GenesisError::InvalidKey)
        );

        // The key is checked before the address.
        let mut g = with_key(genesis(), &degenerate);
        g.sequencer = genesis().sequencer;
        assert_eq!(Chain::new(g).err(), Some(GenesisError::InvalidKey));

        let mut g = genesis();
        g.sequencer_recovery_commit = Hash32([0x54; 32]);
        assert_eq!(Chain::new(g).err(), Some(GenesisError::SequencerMismatch));

        let params = |f: &dyn Fn(&mut ChainParams)| {
            let mut g = genesis();
            f(&mut g.params);
            Chain::new(g).err()
        };
        let invalid = Some(GenesisError::InvalidParams);
        assert_eq!(
            params(&|p| p.markets[0].market = "BTC-USD".parse().unwrap()),
            invalid
        );
        assert_eq!(
            params(&|p| p.markets[0].market = "NIS-EUR".parse().unwrap()),
            invalid
        );
        assert_eq!(params(&|p| p.markets[0].min_qty = 1_500_000), invalid);
        assert_eq!(params(&|p| p.markets[0].price_tick = 1), invalid);
        // A decode rule of the parameters, for completeness.
        assert_eq!(params(&|p| p.block_interval_ms = 0), invalid);
    }

    #[test]
    fn network_names() {
        for ok in ["niscoa-devnet", "a", "0", "a-b", &"a".repeat(32)] {
            assert!(is_network_name(ok), "{ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "-",
            "A",
            "niscoa_devnet",
            "niscoa devnet",
            &"a".repeat(33),
            "é",
        ] {
            assert!(!is_network_name(bad), "{bad}");
        }
    }

    #[test]
    fn network_kind_tags() {
        assert_eq!(to_bytes(&NetworkKind::Testnet), Ok(vec![2]));
        assert_eq!(from_bytes::<NetworkKind>(&[2]), Ok(NetworkKind::Testnet));
        for tag in [0u8, 1, 3, 255] {
            assert_eq!(from_bytes::<NetworkKind>(&[tag]), Err(NceError::InvalidTag));
        }
        assert_eq!(
            serde_json::to_string(&NetworkKind::Testnet).unwrap(),
            "\"testnet\""
        );
    }
}

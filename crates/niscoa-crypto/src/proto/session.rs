//! Sessions and orders (PROTOCOL 10).

use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side, Tif};
use serde::{Deserialize, Serialize};

use crate::keys::{AccountSignature, SessionPublicKey, SessionSignature};
use crate::nce::{self, Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;
use crate::proto::tx::{VERSION, encode_version};
use crate::proto::{ChainId, GrantId, MAX_GRANT_MS};
use crate::{Address, Hash32, sha3_256};

/// Hash tag of `grant_id` (PROTOCOL 7.6).
const TAG_GRANT: &[u8] = b"NISCOA-GRANT-V1";

/// The allow-list an account key gives to one session key (PROTOCOL 10.1).
///
/// Both NCE paths enforce the field rules of PROTOCOL 10.1 that step 1 of PROTOCOL 10.2 names
/// (`OutOfRange` unless stated):
///
/// - `expires_at_ms` is greater than `not_before_ms`, and at most [`MAX_GRANT_MS`] after it.
/// - `markets` is not empty and strictly ascending (`NotSorted`), at most 64.
/// - `budgets` is not empty and strictly ascending by `asset` (`NotSorted`), at most 32.
/// - Each budget has `limit` at least 1 and `per_order_max` from 1 to `limit`.
///
/// `session_pk` being well-formed is not a decode rule: it has its own reason, `invalid_key`
/// (PROTOCOL 10.2 step 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionGrant {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The account that grants.
    pub account: Address,
    /// The session key.
    pub session_pk: SessionPublicKey,
    /// Start of the grant.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub not_before_ms: u64,
    /// End of the grant.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub expires_at_ms: u64,
    /// Random bytes.
    #[serde(with = "crate::hexfmt::array")]
    pub salt: [u8; 16],
    /// The markets the session may trade, sorted.
    pub markets: Vec<MarketId>,
    /// The budgets, sorted by asset.
    pub budgets: Vec<Budget>,
}

impl SessionGrant {
    /// `grant_id = SHA3-256("NISCOA-GRANT-V1" || NCE(grant))`.
    ///
    /// # Errors
    ///
    /// The grant does not encode.
    pub fn grant_id(&self) -> Result<GrantId, NceError> {
        let bytes = nce::to_bytes(self)?;
        Ok(sha3_256(&[TAG_GRANT, &bytes]))
    }
}

fn check_grant_times(not_before_ms: u64, expires_at_ms: u64) -> Result<(), NceError> {
    match expires_at_ms.checked_sub(not_before_ms) {
        Some(span) if (1..=MAX_GRANT_MS).contains(&span) => Ok(()),
        _ => Err(NceError::OutOfRange),
    }
}

fn market_key(market: &MarketId) -> Vec<u8> {
    market.as_str().as_bytes().to_vec()
}

fn budget_key(budget: &Budget) -> Vec<u8> {
    budget.asset.as_str().as_bytes().to_vec()
}

/// A list the grant requires to be non-empty.
fn non_empty<T>(items: Vec<T>) -> Result<Vec<T>, NceError> {
    if items.is_empty() {
        Err(NceError::OutOfRange)
    } else {
        Ok(items)
    }
}

impl Canonical for SessionGrant {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.account.encode(enc)?;
        self.session_pk.encode(enc)?;
        enc.u64(self.not_before_ms);
        enc.u64(self.expires_at_ms);
        check_grant_times(self.not_before_ms, self.expires_at_ms)?;
        enc.raw(&self.salt);
        enc.sorted_list(&self.markets, wire::MARKETS, market_key)?;
        if self.markets.is_empty() {
            return Err(NceError::OutOfRange);
        }
        enc.sorted_list(&self.budgets, wire::ASSETS, budget_key)?;
        if self.budgets.is_empty() {
            return Err(NceError::OutOfRange);
        }
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        let chain_id = Hash32::decode(dec)?;
        let account = Address::decode(dec)?;
        let session_pk = SessionPublicKey::decode(dec)?;
        let not_before_ms = dec.u64()?;
        let expires_at_ms = dec.u64()?;
        check_grant_times(not_before_ms, expires_at_ms)?;
        Ok(Self {
            version: VERSION,
            chain_id,
            account,
            session_pk,
            not_before_ms,
            expires_at_ms,
            salt: dec.raw()?,
            markets: non_empty(dec.sorted_list(wire::MARKETS, market_key)?)?,
            budgets: non_empty(dec.sorted_list(wire::ASSETS, budget_key)?)?,
        })
    }
}

/// One budget of a grant (PROTOCOL 10.1). Both NCE paths require `limit` at least 1 and
/// `per_order_max` from 1 to `limit` (`OutOfRange`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    /// The asset an order gives up.
    pub asset: AssetId,
    /// The largest cumulative spend under the grant.
    pub limit: Amount,
    /// The largest spend of one order.
    pub per_order_max: Amount,
}

fn check_budget(limit: Amount, per_order_max: Amount) -> Result<(), NceError> {
    if limit.is_zero() || per_order_max.is_zero() || per_order_max > limit {
        return Err(NceError::OutOfRange);
    }
    Ok(())
}

impl Canonical for Budget {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.asset.encode(enc)?;
        self.limit.encode(enc)?;
        self.per_order_max.encode(enc)?;
        check_budget(self.limit, self.per_order_max)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let asset = AssetId::decode(dec)?;
        let limit = Amount::decode(dec)?;
        let per_order_max = Amount::decode(dec)?;
        check_budget(limit, per_order_max)?;
        Ok(Self {
            asset,
            limit,
            per_order_max,
        })
    }
}

/// A grant and the account key's signature over `NCE(grant)`, ctx `niscoa/grant/v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedGrant {
    /// The grant.
    pub grant: SessionGrant,
    /// The account key's signature.
    pub sig: AccountSignature,
}

impl Canonical for SignedGrant {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.grant.encode(enc)?;
        self.sig.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            grant: SessionGrant::decode(dec)?,
            sig: AccountSignature::decode(dec)?,
        })
    }
}

/// Proof that the opener holds the session key (PROTOCOL 10.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionOpen {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The grant to open.
    pub grant_id: GrantId,
    /// When the request was made.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub issued_at_ms: u64,
}

impl Canonical for SessionOpen {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.grant_id.encode(enc)?;
        enc.u64(self.issued_at_ms);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            grant_id: Hash32::decode(dec)?,
            issued_at_ms: dec.u64()?,
        })
    }
}

/// Revocation by the account key (PROTOCOL 10.4). `grant_id` none revokes every grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantRevoke {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The account.
    pub account: Address,
    /// The grant to revoke, or none for all.
    #[serde(default)]
    pub grant_id: Option<GrantId>,
    /// When the request was made.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub issued_at_ms: u64,
}

impl Canonical for GrantRevoke {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.account.encode(enc)?;
        enc.option(&self.grant_id)?;
        enc.u64(self.issued_at_ms);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            account: Address::decode(dec)?,
            grant_id: dec.option()?,
            issued_at_ms: dec.u64()?,
        })
    }
}

/// One limit order (PROTOCOL 10.5). `price` is 1 to 2^63 - 1, `qty` at least 1 and `tif` is
/// `Gtc` or `Ioc` on both NCE paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderIntent {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The grant's account.
    pub account: Address,
    /// The grant.
    pub grant_id: GrantId,
    /// The market.
    pub market: MarketId,
    /// Buy or sell.
    pub side: Side,
    /// The limit price.
    pub price: Price,
    /// The quantity.
    pub qty: Qty,
    /// Time in force.
    pub tif: Tif,
    /// Rest only, never take.
    pub post_only: bool,
    /// Random, unique within the grant.
    #[serde(with = "crate::hexfmt::array")]
    pub client_id: [u8; 16],
    /// The order stops existing at this time.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub expires_at_ms: u64,
}

impl Canonical for OrderIntent {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.account.encode(enc)?;
        self.grant_id.encode(enc)?;
        self.market.encode(enc)?;
        self.side.encode(enc)?;
        self.price.encode(enc)?;
        self.qty.encode(enc)?;
        self.tif.encode(enc)?;
        enc.bool(self.post_only);
        enc.raw(&self.client_id);
        enc.u64(self.expires_at_ms);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            account: Address::decode(dec)?,
            grant_id: Hash32::decode(dec)?,
            market: MarketId::decode(dec)?,
            side: Side::decode(dec)?,
            price: Price::decode(dec)?,
            qty: Qty::decode(dec)?,
            tif: Tif::decode(dec)?,
            post_only: dec.bool()?,
            client_id: dec.raw()?,
            expires_at_ms: dec.u64()?,
        })
    }
}

/// An order intent and the session key's signature over `NCE(intent)`, ctx `niscoa/order/v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedOrder {
    /// The intent.
    pub intent: OrderIntent,
    /// The session key's signature.
    pub sig: SessionSignature,
}

impl Canonical for SignedOrder {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.intent.encode(enc)?;
        self.sig.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            intent: OrderIntent::decode(dec)?,
            sig: SessionSignature::decode(dec)?,
        })
    }
}

/// Cancels one order (PROTOCOL 10.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelIntent {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The grant of the cancelling session.
    pub grant_id: GrantId,
    /// The order.
    pub order_id: OrderId,
    /// When the request was made.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub issued_at_ms: u64,
}

impl Canonical for CancelIntent {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.grant_id.encode(enc)?;
        self.order_id.encode(enc)?;
        enc.u64(self.issued_at_ms);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            grant_id: Hash32::decode(dec)?,
            order_id: OrderId::decode(dec)?,
            issued_at_ms: dec.u64()?,
        })
    }
}

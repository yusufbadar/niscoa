//! Transactions (PROTOCOL 8.3, 8.4): the body, the payloads, the auth and the signed transaction.

use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side};
use serde::{Deserialize, Serialize};

use crate::keys::{AccountPublicKey, AccountSignature, RecoveryPublicKey, RecoverySignature};
use crate::nce::{self, Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;
use crate::proto::link::{decode_origin, encode_origin};
use crate::proto::{ChainId, LegacyId, LegacyScheme, MAX_TX_BYTES, TxId};
use crate::{Address, Hash32, sha3_256};

/// Hash tag of `txid` (PROTOCOL 7.6).
const TAG_TX: &[u8] = b"NISCOA-TX-V1";

/// The only `version` of v1 objects.
pub(crate) const VERSION: u8 = 1;

/// Fixed part of `NCE(TxBody)`: version, chain id, account, nonce, `valid_until_ms`.
const BODY_FIXED_LEN: usize = 1 + 32 + 33 + 8 + 8;
/// `NCE(Fill)` is always 99 bytes.
pub(crate) const FILL_LEN: usize = 99;

/// Writes the version byte of an object. Anything but 1 is `UnsupportedVersion`, as on decode.
pub(crate) fn encode_version(enc: &mut Encoder, version: u8) -> Result<(), NceError> {
    if version != VERSION {
        return Err(NceError::UnsupportedVersion);
    }
    enc.u8(version);
    Ok(())
}

/// What a transaction signs (PROTOCOL 8.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TxBody {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// The sender.
    pub account: Address,
    /// The account nonce (`Composite`) or the recovery nonce (`Recovery`).
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub nonce: u64,
    /// 0 for no expiry.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub valid_until_ms: u64,
    /// The payload.
    pub payload: Payload,
}

impl TxBody {
    /// `txid = SHA3-256("NISCOA-TX-V1" || NCE(body))`.
    ///
    /// # Errors
    ///
    /// The body does not encode.
    pub fn txid(&self) -> Result<TxId, NceError> {
        let bytes = nce::to_bytes(self)?;
        Ok(sha3_256(&[TAG_TX, &bytes]))
    }

    /// Length of `NCE(self)` for a body that encodes. Saturates for a body that does not.
    pub(crate) fn nce_len(&self) -> usize {
        BODY_FIXED_LEN.saturating_add(self.payload.nce_len())
    }
}

impl Canonical for TxBody {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        encode_version(enc, self.version)?;
        self.chain_id.encode(enc)?;
        self.account.encode(enc)?;
        enc.u64(self.nonce);
        enc.u64(self.valid_until_ms);
        self.payload.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            account: Address::decode(dec)?,
            nonce: dec.u64()?,
            valid_until_ms: dec.u64()?,
            payload: Payload::decode(dec)?,
        })
    }
}

/// The payload of a transaction (PROTOCOL 8.4). JSON: an object whose `type` names the variant in
/// snake_case, with the fields of the variant's struct beside it.
///
/// NCE tags: `Register` 1, `Transfer` 3, `Link` 5, `RecoveryRotate` 8, `Unlink` 9,
/// `TradingDeposit` 10, `TradingWithdraw` 11, `Faucet` 32, `Settle` 33. Tags 2, 4, 6 and 7 are
/// reserved and do not decode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Payload {
    /// Tag 1.
    Register(Register),
    /// Tag 3.
    Transfer(Transfer),
    /// Tag 5.
    Link(Link),
    /// Tag 8.
    RecoveryRotate(RecoveryRotate),
    /// Tag 9.
    Unlink(Unlink),
    /// Tag 10.
    TradingDeposit(TradingDeposit),
    /// Tag 11.
    TradingWithdraw(TradingWithdraw),
    /// Tag 32.
    Faucet(Faucet),
    /// Tag 33.
    Settle(Settle),
}

impl Payload {
    /// The NCE tag of the variant (PROTOCOL 7.3).
    pub const fn tag(&self) -> u8 {
        match self {
            Self::Register(_) => 1,
            Self::Transfer(_) => 3,
            Self::Link(_) => 5,
            Self::RecoveryRotate(_) => 8,
            Self::Unlink(_) => 9,
            Self::TradingDeposit(_) => 10,
            Self::TradingWithdraw(_) => 11,
            Self::Faucet(_) => 32,
            Self::Settle(_) => 33,
        }
    }

    /// Length of `NCE(self)` for a payload that encodes. Saturates for one that does not.
    fn nce_len(&self) -> usize {
        let asset_len = |a: &AssetId| a.as_str().len().saturating_add(1);
        let fields: [usize; 8] = match self {
            Self::Register(_) => [AccountPublicKey::LEN, 32, 0, 0, 0, 0, 0, 0],
            Self::Transfer(t) => [33, asset_len(&t.asset), 16, 4, t.memo.len(), 0, 0, 0],
            Self::Link(l) => [
                1,
                l.legacy_id.nce_len(),
                4,
                l.origin.len(),
                32, // nonce [16], issued_at_ms, expires_at_ms
                4,
                l.legacy_sig.len(),
                0,
            ],
            Self::RecoveryRotate(r) => [
                AccountPublicKey::LEN,
                1,
                if r.new_recovery_commit.is_some() { 32 } else { 0 },
                0,
                0,
                0,
                0,
                0,
            ],
            Self::Unlink(u) => [u.legacy_id.nce_len(), 0, 0, 0, 0, 0, 0, 0],
            Self::TradingDeposit(TradingDeposit { asset, .. })
            | Self::TradingWithdraw(TradingWithdraw { asset, .. }) => {
                [asset_len(asset), 16, 0, 0, 0, 0, 0, 0]
            }
            Self::Faucet(f) => [33, asset_len(&f.asset), 16, 0, 0, 0, 0, 0],
            Self::Settle(s) => [
                s.market.as_str().len().saturating_add(1),
                4,
                s.fills.len().saturating_mul(FILL_LEN),
                0,
                0,
                0,
                0,
                0,
            ],
        };
        fields.iter().fold(1usize, |acc, f| acc.saturating_add(*f))
    }
}

impl Canonical for Payload {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        enc.u8(self.tag());
        match self {
            Self::Register(p) => p.encode(enc),
            Self::Transfer(p) => p.encode(enc),
            Self::Link(p) => p.encode(enc),
            Self::RecoveryRotate(p) => p.encode(enc),
            Self::Unlink(p) => p.encode(enc),
            Self::TradingDeposit(p) => p.encode(enc),
            Self::TradingWithdraw(p) => p.encode(enc),
            Self::Faucet(p) => p.encode(enc),
            Self::Settle(p) => p.encode(enc),
        }
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(match dec.u8()? {
            1 => Self::Register(Register::decode(dec)?),
            3 => Self::Transfer(Transfer::decode(dec)?),
            5 => Self::Link(Link::decode(dec)?),
            8 => Self::RecoveryRotate(RecoveryRotate::decode(dec)?),
            9 => Self::Unlink(Unlink::decode(dec)?),
            10 => Self::TradingDeposit(TradingDeposit::decode(dec)?),
            11 => Self::TradingWithdraw(TradingWithdraw::decode(dec)?),
            32 => Self::Faucet(Faucet::decode(dec)?),
            33 => Self::Settle(Settle::decode(dec)?),
            // 0, the reserved tags 2, 4, 6 and 7, and every unknown tag.
            _ => return Err(NceError::InvalidTag),
        })
    }
}

/// Registers an address with its generation-0 keys. Tag 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Register {
    /// The account public key of generation 0.
    pub account_pk: AccountPublicKey,
    /// The recovery commitment of generation 0.
    pub recovery_commit: Hash32,
}

impl Canonical for Register {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.account_pk.encode(enc)?;
        self.recovery_commit.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            account_pk: AccountPublicKey::decode(dec)?,
            recovery_commit: Hash32::decode(dec)?,
        })
    }
}

/// Moves a main balance to another address. Tag 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    /// The recipient.
    pub to: Address,
    /// The asset.
    pub asset: AssetId,
    /// The amount.
    pub amount: Amount,
    /// Public text, at most 256 UTF-8 bytes.
    pub memo: String,
}

impl Canonical for Transfer {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.to.encode(enc)?;
        self.asset.encode(enc)?;
        self.amount.encode(enc)?;
        enc.string(&self.memo, wire::MEMO_BYTES)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            to: Address::decode(dec)?,
            asset: AssetId::decode(dec)?,
            amount: Amount::decode(dec)?,
            memo: dec.string(wire::MEMO_BYTES)?,
        })
    }
}

/// Records a wallet link (PROTOCOL 9). Tag 5.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    /// The scheme.
    pub scheme: LegacyScheme,
    /// The legacy identity.
    pub legacy_id: LegacyId,
    /// The origin of the statement (PROTOCOL 9.3 grammar).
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
    /// The raw legacy signature, at most 128 bytes.
    #[serde(with = "crate::hexfmt::bytes")]
    pub legacy_sig: Vec<u8>,
}

impl Canonical for Link {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.scheme.encode(enc)?;
        self.legacy_id.encode(enc)?;
        encode_origin(enc, &self.origin)?;
        enc.raw(&self.nonce);
        enc.u64(self.issued_at_ms);
        enc.u64(self.expires_at_ms);
        enc.bytes(&self.legacy_sig, wire::LEGACY_SIG_BYTES)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            scheme: LegacyScheme::decode(dec)?,
            legacy_id: LegacyId::decode(dec)?,
            origin: decode_origin(dec)?,
            nonce: dec.raw()?,
            issued_at_ms: dec.u64()?,
            expires_at_ms: dec.u64()?,
            legacy_sig: dec.bytes(wire::LEGACY_SIG_BYTES)?,
        })
    }
}

/// Replaces the account key and, when present, the recovery commitment. Tag 8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRotate {
    /// The account key of the next generation.
    pub new_account_pk: AccountPublicKey,
    /// The recovery commitment of the next generation. A wallet always sends one.
    #[serde(default)]
    pub new_recovery_commit: Option<Hash32>,
}

impl Canonical for RecoveryRotate {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.new_account_pk.encode(enc)?;
        enc.option(&self.new_recovery_commit)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            new_account_pk: AccountPublicKey::decode(dec)?,
            new_recovery_commit: dec.option()?,
        })
    }
}

/// Removes the live link of a legacy identity. Tag 9.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlink {
    /// The legacy identity.
    pub legacy_id: LegacyId,
}

impl Canonical for Unlink {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.legacy_id.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        LegacyId::decode(dec).map(|legacy_id| Self { legacy_id })
    }
}

/// Moves a main balance to the trading balance. Tag 10.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradingDeposit {
    /// The asset.
    pub asset: AssetId,
    /// The amount.
    pub amount: Amount,
}

impl Canonical for TradingDeposit {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.asset.encode(enc)?;
        self.amount.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            asset: AssetId::decode(dec)?,
            amount: Amount::decode(dec)?,
        })
    }
}

/// Moves a trading balance back to the main balance. Tag 11.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradingWithdraw {
    /// The asset.
    pub asset: AssetId,
    /// The amount.
    pub amount: Amount,
}

impl Canonical for TradingWithdraw {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.asset.encode(enc)?;
        self.amount.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            asset: AssetId::decode(dec)?,
            amount: Amount::decode(dec)?,
        })
    }
}

/// Mints a faucet amount. Sent by the sequencer only. Tag 32.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Faucet {
    /// The recipient.
    pub to: Address,
    /// The asset.
    pub asset: AssetId,
    /// The amount.
    pub amount: Amount,
}

impl Canonical for Faucet {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.to.encode(enc)?;
        self.asset.encode(enc)?;
        self.amount.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            to: Address::decode(dec)?,
            asset: AssetId::decode(dec)?,
            amount: Amount::decode(dec)?,
        })
    }
}

/// Applies fills to trading balances. Sent by the sequencer only. Tag 33.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settle {
    /// The market.
    pub market: MarketId,
    /// At most 500 fills, in match order.
    pub fills: Vec<Fill>,
}

impl Canonical for Settle {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.market.encode(enc)?;
        enc.list(&self.fills, wire::FILLS)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            market: MarketId::decode(dec)?,
            fills: dec.list(wire::FILLS)?,
        })
    }
}

/// One match at the maker's price (PROTOCOL 8.4). NCE: 99 bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fill {
    /// Account of the resting order.
    pub maker: Address,
    /// Account of the incoming order.
    pub taker: Address,
    /// Side of the incoming order.
    pub taker_side: Side,
    /// The maker's price.
    pub price: Price,
    /// The quantity.
    pub qty: Qty,
    /// Order id of the maker.
    pub maker_order: OrderId,
    /// Order id of the taker.
    pub taker_order: OrderId,
}

impl Canonical for Fill {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.maker.encode(enc)?;
        self.taker.encode(enc)?;
        self.taker_side.encode(enc)?;
        self.price.encode(enc)?;
        self.qty.encode(enc)?;
        self.maker_order.encode(enc)?;
        self.taker_order.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            maker: Address::decode(dec)?,
            taker: Address::decode(dec)?,
            taker_side: Side::decode(dec)?,
            price: Price::decode(dec)?,
            qty: Qty::decode(dec)?,
            maker_order: OrderId::decode(dec)?,
            taker_order: OrderId::decode(dec)?,
        })
    }
}

/// The signature of a transaction (PROTOCOL 8.3). JSON: `{"type":"composite","sig":...}` or
/// `{"type":"recovery","recoveryPk":...,"sig":...}`.
///
/// NCE tags: `Composite` 1, `Recovery` 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum TxAuth {
    /// The account key's composite signature over `NCE(body)`, ctx `niscoa/tx/v1`.
    Composite {
        /// The signature.
        sig: AccountSignature,
    },
    /// The recovery key's SLH-DSA signature over `NCE(body)`, ctx `niscoa/recover/v1`.
    Recovery {
        /// The recovery public key. Its commitment must equal the account's.
        recovery_pk: RecoveryPublicKey,
        /// The signature.
        sig: RecoverySignature,
    },
}

impl TxAuth {
    const fn nce_len(&self) -> usize {
        match self {
            Self::Composite { .. } => 1 + AccountSignature::LEN,
            Self::Recovery { .. } => 1 + RecoveryPublicKey::LEN + RecoverySignature::LEN,
        }
    }
}

impl Canonical for TxAuth {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        match self {
            Self::Composite { sig } => {
                enc.u8(1);
                sig.encode(enc)
            }
            Self::Recovery { recovery_pk, sig } => {
                enc.u8(2);
                recovery_pk.encode(enc)?;
                sig.encode(enc)
            }
        }
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        match dec.u8()? {
            1 => Ok(Self::Composite {
                sig: AccountSignature::decode(dec)?,
            }),
            2 => Ok(Self::Recovery {
                recovery_pk: RecoveryPublicKey::decode(dec)?,
                sig: RecoverySignature::decode(dec)?,
            }),
            _ => Err(NceError::InvalidTag),
        }
    }
}

/// A transaction: its body and its auth (PROTOCOL 8.3).
///
/// `NCE(SignedTx)` is at most [`MAX_TX_BYTES`] long on both paths (`TooLong`). The limit is
/// reachable: a `Settle` of 500 fills with `Recovery` auth is 79 478 bytes. The ledger checks the
/// byte length before it decodes (PROTOCOL 8.5 step 1), and the encoder checks it before it writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedTx {
    /// The body.
    pub body: TxBody,
    /// The auth.
    pub auth: TxAuth,
}

impl SignedTx {
    /// Length of `NCE(self)` for a transaction that encodes. Saturates for one that does not.
    pub(crate) fn nce_len(&self) -> usize {
        self.body.nce_len().saturating_add(self.auth.nce_len())
    }
}

impl Canonical for SignedTx {
    const MAX_LEN: usize = MAX_TX_BYTES;

    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        if self.nce_len() > MAX_TX_BYTES {
            return Err(NceError::TooLong);
        }
        self.body.encode(enc)?;
        self.auth.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let tx = Self {
            body: TxBody::decode(dec)?,
            auth: TxAuth::decode(dec)?,
        };
        // Every field is bounded, so at most 79 478 bytes were read and copied to get here.
        if tx.nce_len() > MAX_TX_BYTES {
            return Err(NceError::TooLong);
        }
        Ok(tx)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

    use super::*;
    use crate::nce::{from_bytes, to_bytes};

    fn address(fill: u8) -> Address {
        let mut payload = [fill; 33];
        payload[0] = 1;
        Address::from_payload(payload).unwrap()
    }

    fn fill() -> Fill {
        Fill {
            maker: address(0x33),
            taker: address(0x00),
            taker_side: Side::Bid,
            price: Price::from_raw(100_020_000),
            qty: Qty::from_raw(1_000_000_000),
            maker_order: OrderId(41),
            taker_order: OrderId(42),
        }
    }

    fn body(payload: Payload) -> TxBody {
        TxBody {
            version: 1,
            chain_id: Hash32([0; 32]),
            account: address(0x22),
            nonce: 9,
            valid_until_ms: 0,
            payload,
        }
    }

    #[test]
    fn an_over_long_input_is_refused_before_it_is_read() {
        // Version byte 2 would give UnsupportedVersion. The length bound comes first.
        let mut bytes = vec![0u8; MAX_TX_BYTES + 1];
        bytes[0] = 2;
        assert_eq!(from_bytes::<SignedTx>(&bytes), Err(NceError::TooLong));
        bytes.truncate(MAX_TX_BYTES);
        assert_eq!(from_bytes::<SignedTx>(&bytes), Err(NceError::UnsupportedVersion));
    }

    #[test]
    fn fill_is_99_bytes() {
        let bytes = to_bytes(&fill()).unwrap();
        assert_eq!(bytes.len(), FILL_LEN);
        assert_eq!(from_bytes::<Fill>(&bytes), Ok(fill()));
    }

    #[test]
    fn reserved_and_unknown_payload_tags() {
        let mut bytes = to_bytes(&body(Payload::Unlink(Unlink {
            legacy_id: LegacyId::Solana { pubkey: [0; 32] },
        })))
        .unwrap();
        let tag_at = BODY_FIXED_LEN;
        assert_eq!(bytes[tag_at], 9);
        for tag in [0u8, 2, 4, 6, 7, 12, 31, 34, 255] {
            bytes[tag_at] = tag;
            assert_eq!(
                from_bytes::<TxBody>(&bytes),
                Err(NceError::InvalidTag),
                "tag {tag}"
            );
        }
    }

    #[test]
    fn largest_signed_tx_is_refused() {
        let settle = |n: usize| {
            Payload::Settle(Settle {
                market: "NIS-USD".parse().unwrap(),
                fills: vec![fill(); n],
            })
        };
        let recovery = TxAuth::Recovery {
            recovery_pk: RecoveryPublicKey::from_bytes(&[7; 64]).unwrap(),
            sig: RecoverySignature::from_bytes(&vec![9; RecoverySignature::LEN]).unwrap(),
        };
        let big = SignedTx {
            body: body(settle(500)),
            auth: recovery.clone(),
        };
        // 82 + (1 + 8 + 4 + 500 * 99) + (1 + 64 + 29 792). A 33-byte market id gives 79 478.
        assert_eq!(big.nce_len(), 79_452);
        assert_eq!(to_bytes(&big), Err(NceError::TooLong));
        // Build the bytes by hand and decode them: refused after the read, by the same rule.
        let mut raw = to_bytes(&big.body).unwrap();
        raw.extend_from_slice(&to_bytes(&big.auth).unwrap());
        assert_eq!(raw.len(), 79_452);
        assert_eq!(from_bytes::<SignedTx>(&raw), Err(NceError::TooLong));

        // The largest that fits: (65 536 - 82 - 1 - 8 - 4 - 29 857) / 99 = 359 fills.
        let fits = SignedTx {
            body: body(settle(359)),
            auth: recovery.clone(),
        };
        let bytes = to_bytes(&fits).unwrap();
        assert_eq!(bytes.len(), fits.nce_len());
        assert!(bytes.len() <= MAX_TX_BYTES);
        assert_eq!(from_bytes::<SignedTx>(&bytes).as_ref(), Ok(&fits));
        let over = SignedTx {
            body: body(settle(360)),
            auth: recovery,
        };
        assert!(over.nce_len() > MAX_TX_BYTES);
        assert_eq!(to_bytes(&over), Err(NceError::TooLong));
    }

    /// `nce_len` is the length `to_bytes` writes, for every payload and both auth kinds. The size
    /// limits of `SignedTx` and `SignedBlock` rely on it.
    #[test]
    fn nce_len_matches_the_encoding() {
        let id = LegacyId::BitcoinP2wpkh { program: [5; 20] };
        let pk = AccountPublicKey::from_bytes(&vec![1; AccountPublicKey::LEN]).unwrap();
        let payloads = [
            Payload::Register(Register {
                account_pk: pk.clone(),
                recovery_commit: Hash32([2; 32]),
            }),
            Payload::Transfer(Transfer {
                to: address(1),
                asset: "ABCDEFGHIJKLMNOP".parse().unwrap(),
                amount: Amount::from_raw(3),
                memo: "é".repeat(128),
            }),
            Payload::Link(Link {
                scheme: LegacyScheme::Bip322Simple,
                legacy_id: id,
                origin: "https://niscoa.test:8443".to_owned(),
                nonce: [4; 16],
                issued_at_ms: 1,
                expires_at_ms: 2,
                legacy_sig: vec![6; 128],
            }),
            Payload::RecoveryRotate(RecoveryRotate {
                new_account_pk: pk.clone(),
                new_recovery_commit: None,
            }),
            Payload::RecoveryRotate(RecoveryRotate {
                new_account_pk: pk,
                new_recovery_commit: Some(Hash32([7; 32])),
            }),
            Payload::Unlink(Unlink { legacy_id: id }),
            Payload::TradingDeposit(TradingDeposit {
                asset: "U".parse().unwrap(),
                amount: Amount::from_raw(8),
            }),
            Payload::TradingWithdraw(TradingWithdraw {
                asset: "USD".parse().unwrap(),
                amount: Amount::from_raw(9),
            }),
            Payload::Faucet(Faucet {
                to: address(2),
                asset: "NIS".parse().unwrap(),
                amount: Amount::from_raw(10),
            }),
            Payload::Settle(Settle {
                market: "ABCDEFGHIJKLMNOP-QRSTUVWXYZ012345".parse().unwrap(),
                fills: vec![fill(); 3],
            }),
            Payload::Settle(Settle {
                market: "NIS-USD".parse().unwrap(),
                fills: Vec::new(),
            }),
        ];
        let auths = [
            TxAuth::Composite {
                sig: AccountSignature::from_bytes(&vec![3; AccountSignature::LEN]).unwrap(),
            },
            TxAuth::Recovery {
                recovery_pk: RecoveryPublicKey::from_bytes(&[7; 64]).unwrap(),
                sig: RecoverySignature::from_bytes(&vec![9; RecoverySignature::LEN]).unwrap(),
            },
        ];
        for payload in payloads {
            assert_eq!(
                payload.nce_len(),
                to_bytes(&payload).unwrap().len(),
                "{payload:?}"
            );
            let b = body(payload);
            assert_eq!(b.nce_len(), to_bytes(&b).unwrap().len());
            for auth in &auths {
                let tx = SignedTx {
                    body: b.clone(),
                    auth: auth.clone(),
                };
                assert_eq!(tx.nce_len(), to_bytes(&tx).unwrap().len());
            }
        }
    }

    #[test]
    fn version_is_checked_on_both_paths() {
        let mut b = body(Payload::TradingDeposit(TradingDeposit {
            asset: "USD".parse().unwrap(),
            amount: Amount::from_raw(1),
        }));
        let mut bytes = to_bytes(&b).unwrap();
        bytes[0] = 2;
        assert_eq!(from_bytes::<TxBody>(&bytes), Err(NceError::UnsupportedVersion));
        // The version comes first: a truncated body with a wrong version is still a version error.
        assert_eq!(
            from_bytes::<TxBody>(&bytes[..1]),
            Err(NceError::UnsupportedVersion)
        );
        b.version = 0;
        assert_eq!(to_bytes(&b), Err(NceError::UnsupportedVersion));
        assert_eq!(b.txid(), Err(NceError::UnsupportedVersion));
    }
}

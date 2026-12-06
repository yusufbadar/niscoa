//! Ledger state entries (PROTOCOL 8.6). The ledger hashes `0x01 || NCE(AccountState)` and
//! `0x02 || NCE(LinkRecord)` into the state root (PROTOCOL 8.7).

use niscoa_types::{Amount, AssetId};
use serde::{Deserialize, Serialize};

use crate::keys::AccountPublicKey;
use crate::nce::{Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;
use crate::{Address, Hash32};

/// One account of the ledger state.
///
/// `balances` is sorted by `asset`, and an entry whose `main` and `trading` are both 0 is omitted.
/// Both rules are checked on both NCE paths, so the state encoding is canonical: a zero entry is
/// `OutOfRange`. `AccountState` has no JSON form on a boundary (API 6.3). The serde here follows
/// the same rules as every other `proto` type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    /// The address.
    pub address: Address,
    /// The keys in force. None until `Register`.
    #[serde(default)]
    pub keys: Option<KeyState>,
    /// Next nonce for `Composite` transactions.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub nonce: u64,
    /// Next nonce for `Recovery` transactions.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub recovery_nonce: u64,
    /// At most 32 entries, sorted by `asset`, none of them all zero.
    pub balances: Vec<BalanceEntry>,
}

fn balance_key(entry: &BalanceEntry) -> Vec<u8> {
    entry.asset.as_str().as_bytes().to_vec()
}

fn has_zero_entry(balances: &[BalanceEntry]) -> bool {
    balances.iter().any(|b| b.main.is_zero() && b.trading.is_zero())
}

impl Canonical for AccountState {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.address.encode(enc)?;
        enc.option(&self.keys)?;
        enc.u64(self.nonce);
        enc.u64(self.recovery_nonce);
        // Same order as decode: the list rules first, then the zero-entry rule.
        let mut list = Encoder::new();
        list.sorted_list(&self.balances, wire::ASSETS, balance_key)?;
        if has_zero_entry(&self.balances) {
            return Err(NceError::OutOfRange);
        }
        enc.raw(&list.finish());
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let address = Address::decode(dec)?;
        let keys = dec.option()?;
        let nonce = dec.u64()?;
        let recovery_nonce = dec.u64()?;
        let balances = dec.sorted_list(wire::ASSETS, balance_key)?;
        if has_zero_entry(&balances) {
            return Err(NceError::OutOfRange);
        }
        Ok(Self {
            address,
            keys,
            nonce,
            recovery_nonce,
            balances,
        })
    }
}

/// The keys of a registered account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyState {
    /// The account key in force.
    pub account_pk: AccountPublicKey,
    /// The recovery commitment in force.
    pub recovery_commit: Hash32,
    /// Generation of the account key.
    pub account_generation: u32,
    /// Generation of the recovery key.
    pub recovery_generation: u32,
}

impl Canonical for KeyState {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.account_pk.encode(enc)?;
        self.recovery_commit.encode(enc)?;
        enc.u32(self.account_generation);
        enc.u32(self.recovery_generation);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            account_pk: AccountPublicKey::decode(dec)?,
            recovery_commit: Hash32::decode(dec)?,
            account_generation: dec.u32()?,
            recovery_generation: dec.u32()?,
        })
    }
}

/// The balances of one asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceEntry {
    /// The asset.
    pub asset: AssetId,
    /// Spendable by `Transfer`.
    pub main: Amount,
    /// Changed by `Settle`. Backs orders.
    pub trading: Amount,
}

impl Canonical for BalanceEntry {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        self.asset.encode(enc)?;
        self.main.encode(enc)?;
        self.trading.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        Ok(Self {
            asset: AssetId::decode(dec)?,
            main: Amount::decode(dec)?,
            trading: Amount::decode(dec)?,
        })
    }
}

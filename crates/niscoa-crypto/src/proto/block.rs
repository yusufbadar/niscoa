//! Blocks (PROTOCOL 8.8).

use serde::{Deserialize, Serialize};

use crate::keys::AccountSignature;
use crate::nce::{Canonical, Decoder, Encoder, NceError};
use crate::proto::limits::wire;
use crate::proto::tx::VERSION;
use crate::proto::{BlockHash, ChainId, MAX_BLOCK_BYTES, MAX_BLOCK_TXS, SignedTx};
use crate::{Hash32, sha3_256};

/// Hash tag of the block hash (PROTOCOL 7.6).
const TAG_BLOCK: &[u8] = b"NISCOA-BLK-V1";

/// `NCE(BlockHeader)` is always 149 bytes.
pub(crate) const HEADER_LEN: usize = 149;

/// A block header (PROTOCOL 8.8). NCE: 149 bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockHeader {
    /// 1.
    pub version: u8,
    /// The chain id.
    pub chain_id: ChainId,
    /// Parent height plus 1. 0 for genesis.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub height: u64,
    /// Block hash of the parent. 32 zero bytes for genesis.
    pub prev: BlockHash,
    /// Merkle root of the transactions.
    pub tx_root: Hash32,
    /// Number of transactions.
    pub tx_count: u32,
    /// State root after the last transaction.
    pub state_root: Hash32,
    /// Block time.
    #[serde(with = "niscoa_types::wire::u64_number")]
    pub time_ms: u64,
}

impl BlockHeader {
    /// `SHA3-256("NISCOA-BLK-V1" || NCE(header))` (PROTOCOL 7.6 and 8.8).
    ///
    /// Only version 1 has an NCE, so a header of any other version has no hash.
    ///
    /// # Errors
    ///
    /// [`NceError::UnsupportedVersion`] when `version` is not 1.
    pub fn hash(&self) -> Result<BlockHash, NceError> {
        if self.version != VERSION {
            return Err(NceError::UnsupportedVersion);
        }
        let mut enc = Encoder::new();
        self.write_fields(&mut enc);
        Ok(sha3_256(&[TAG_BLOCK, &enc.finish()]))
    }

    fn write_fields(&self, enc: &mut Encoder) {
        enc.u8(self.version);
        enc.raw(self.chain_id.as_bytes());
        enc.u64(self.height);
        enc.raw(self.prev.as_bytes());
        enc.raw(self.tx_root.as_bytes());
        enc.u32(self.tx_count);
        enc.raw(self.state_root.as_bytes());
        enc.u64(self.time_ms);
    }
}

impl Canonical for BlockHeader {
    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        if self.version != VERSION {
            return Err(NceError::UnsupportedVersion);
        }
        // `write_fields` writes the version byte, which is 1 here.
        self.write_fields(enc);
        Ok(())
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        dec.version(VERSION)?;
        Ok(Self {
            version: VERSION,
            chain_id: Hash32::decode(dec)?,
            height: dec.u64()?,
            prev: Hash32::decode(dec)?,
            tx_root: Hash32::decode(dec)?,
            tx_count: dec.u32()?,
            state_root: Hash32::decode(dec)?,
            time_ms: dec.u64()?,
        })
    }
}

/// A block (PROTOCOL 8.8).
///
/// `NCE(SignedBlock)` is at most [`MAX_BLOCK_BYTES`] long on both paths (`TooLong`). The decoder
/// counts the bytes of each transaction as it reads it and stops at the first one that passes the
/// limit, so it never holds much more than the limit in decoded transactions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedBlock {
    /// The header.
    pub header: BlockHeader,
    /// At most 1 000 transactions.
    pub txs: Vec<SignedTx>,
    /// The sequencer's composite signature over `NCE(header)`, ctx `niscoa/block/v1`.
    pub sequencer_sig: AccountSignature,
}

/// Bytes of a block besides its transactions: header, count, signature.
const BLOCK_FIXED_LEN: usize = HEADER_LEN + 4 + AccountSignature::LEN;

impl Canonical for SignedBlock {
    const MAX_LEN: usize = MAX_BLOCK_BYTES;

    fn encode(&self, enc: &mut Encoder) -> Result<(), NceError> {
        let count = u32::try_from(self.txs.len()).map_err(|_| NceError::TooLong)?;
        if self.txs.len() > MAX_BLOCK_TXS {
            return Err(NceError::TooLong);
        }
        let total = self
            .txs
            .iter()
            .fold(BLOCK_FIXED_LEN, |acc, tx| acc.saturating_add(tx.nce_len()));
        if total > MAX_BLOCK_BYTES {
            return Err(NceError::TooLong);
        }
        self.header.encode(enc)?;
        enc.u32(count);
        for tx in &self.txs {
            tx.encode(enc)?;
        }
        self.sequencer_sig.encode(enc)
    }

    fn decode(dec: &mut Decoder<'_>) -> Result<Self, NceError> {
        let header = BlockHeader::decode(dec)?;
        let count = dec.u32()?;
        // Checked before any transaction is read, so a hostile count reserves nothing.
        if count > wire::BLOCK_TXS {
            return Err(NceError::TooLong);
        }
        let mut total = BLOCK_FIXED_LEN;
        let mut txs = Vec::new();
        for _ in 0..count {
            let tx = SignedTx::decode(dec)?;
            total = total.saturating_add(tx.nce_len());
            if total > MAX_BLOCK_BYTES {
                return Err(NceError::TooLong);
            }
            txs.push(tx);
        }
        Ok(Self {
            header,
            txs,
            sequencer_sig: AccountSignature::decode(dec)?,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::nce::{from_bytes, to_bytes};

    fn header() -> BlockHeader {
        BlockHeader {
            version: 1,
            chain_id: Hash32([1; 32]),
            height: 12,
            prev: Hash32([2; 32]),
            tx_root: Hash32([3; 32]),
            tx_count: 1,
            state_root: Hash32([4; 32]),
            time_ms: 1_796_472_063_000,
        }
    }

    #[test]
    fn an_over_long_block_is_refused_before_it_is_read() {
        let mut bytes = vec![0u8; MAX_BLOCK_BYTES + 1];
        bytes[0] = 2;
        assert_eq!(from_bytes::<SignedBlock>(&bytes), Err(NceError::TooLong));
    }

    #[test]
    fn header_is_149_bytes_and_hash_matches_nce() {
        let h = header();
        let bytes = to_bytes(&h).unwrap();
        assert_eq!(bytes.len(), HEADER_LEN);
        assert_eq!(from_bytes::<BlockHeader>(&bytes), Ok(h.clone()));
        assert_eq!(h.hash(), Ok(sha3_256(&[TAG_BLOCK, &bytes])));
        let mut v2 = h;
        v2.version = 2;
        assert_eq!(to_bytes(&v2), Err(NceError::UnsupportedVersion));
        assert_eq!(v2.hash(), Err(NceError::UnsupportedVersion));
        let mut bad = bytes;
        bad[0] = 2;
        assert_eq!(from_bytes::<BlockHeader>(&bad), Err(NceError::UnsupportedVersion));
    }

    #[test]
    fn tx_count_is_bounded_before_allocation() {
        let mut bytes = to_bytes(&header()).unwrap();
        bytes.extend_from_slice(&1001u32.to_be_bytes());
        assert_eq!(from_bytes::<SignedBlock>(&bytes), Err(NceError::TooLong));
        let mut bytes = to_bytes(&header()).unwrap();
        bytes.extend_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(from_bytes::<SignedBlock>(&bytes), Err(NceError::TooLong));
        let mut bytes = to_bytes(&header()).unwrap();
        bytes.extend_from_slice(&1000u32.to_be_bytes());
        assert_eq!(from_bytes::<SignedBlock>(&bytes), Err(NceError::UnexpectedEnd));
    }
}

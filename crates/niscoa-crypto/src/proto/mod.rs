//! Every object that PROTOCOL.md defines in NCE, the typed signing and verifying functions, and
//! the refusal reasons.
//!
//! Field names, field order and types are those of PROTOCOL.md. Every type here implements
//! [`Canonical`](crate::nce::Canonical), `Clone`, `PartialEq`, `Eq`, `Debug` and the JSON serde of
//! API 1.2 and 1.3: camelCase keys, unknown keys ignored, a missing optional key read as `null`,
//! times and nonces as JSON numbers up to 2^53 - 1, amounts as decimal strings, bytes as lower case
//! hex. JSON decoding is permissive. The NCE encoding of the decoded value is the gate.
//!
//! `reason.rs` belongs to the primitives slice. The other modules belong to the encoding slice.

mod block;
mod chain;
pub(crate) mod limits;
pub(crate) mod link;
mod reason;
mod session;
mod sign;
mod state;
pub(crate) mod tx;

use crate::Hash32;

/// `SHA3-256("NISCOA-CHAIN-V1" || NCE(GenesisConfig))` (PROTOCOL 8.1).
pub type ChainId = Hash32;
/// `SHA3-256("NISCOA-TX-V1" || NCE(TxBody))` (PROTOCOL 8.3).
pub type TxId = Hash32;
/// `SHA3-256("NISCOA-BLK-V1" || NCE(BlockHeader))` (PROTOCOL 8.8).
pub type BlockHash = Hash32;
/// `SHA3-256("NISCOA-GRANT-V1" || NCE(SessionGrant))` (PROTOCOL 10.1).
pub type GrantId = Hash32;

pub use block::{BlockHeader, SignedBlock};
pub use chain::{AssetSpec, Chain, ChainParams, GenesisConfig, GenesisError, MarketSpec, NetworkKind};
pub use limits::{
    CLOCK_SKEW_MS, MAX_ASSETS, MAX_BLOCK_BYTES, MAX_BLOCK_TXS, MAX_FILLS, MAX_GRANT_MS, MAX_LEGACY_SIG_BYTES,
    MAX_LINK_ORIGINS, MAX_LINK_VALIDITY_MS, MAX_LINKS_PER_ACCOUNT, MAX_MARKETS, MAX_MEMO_BYTES,
    MAX_ORIGIN_BYTES, MAX_RECOVERY_TTL_MS, MAX_TX_BYTES,
};
pub use link::{LegacyId, LegacyScheme, LinkRecord, ParseLegacyIdError};
pub use reason::Reason;
pub use session::{
    Budget, CancelIntent, GrantRevoke, OrderIntent, SessionGrant, SessionOpen, SignedGrant, SignedOrder,
};
pub use sign::{
    sign_block_header, sign_cancel, sign_grant, sign_grant_revoke, sign_order, sign_session_open, sign_tx,
    sign_tx_recovery, verify_block_header, verify_cancel, verify_grant, verify_grant_revoke, verify_order,
    verify_session_open, verify_tx,
};
pub use state::{AccountState, BalanceEntry, KeyState};
pub use tx::{
    Faucet, Fill, Link, Payload, RecoveryRotate, Register, Settle, SignedTx, TradingDeposit, TradingWithdraw,
    Transfer, TxAuth, TxBody, Unlink,
};

//! The limits of PROTOCOL 7.5.

/// Longest `NCE(SignedTx)` in bytes.
pub const MAX_TX_BYTES: usize = 65_536;
/// Most transactions in one block.
pub const MAX_BLOCK_TXS: usize = 1_000;
/// Longest `NCE(SignedBlock)` in bytes.
pub const MAX_BLOCK_BYTES: usize = 4_194_304;
/// Most fills in one `Settle`.
pub const MAX_FILLS: usize = 500;
/// Longest `Transfer.memo` in bytes.
pub const MAX_MEMO_BYTES: usize = 256;
/// Most entries in `ChainParams.assets`, balance entries per account, and budgets per grant.
pub const MAX_ASSETS: usize = 32;
/// Most entries in `ChainParams.markets`, and markets per grant.
pub const MAX_MARKETS: usize = 64;
/// Most entries in `ChainParams.link_origins`.
pub const MAX_LINK_ORIGINS: usize = 8;
/// Longest origin string in bytes.
pub const MAX_ORIGIN_BYTES: usize = 128;
/// Longest `Link.legacy_sig` in bytes.
pub const MAX_LEGACY_SIG_BYTES: usize = 128;
/// Most live links held by one Niscoa account (a ledger rule, not an encoding rule).
pub const MAX_LINKS_PER_ACCOUNT: usize = 16;
/// Longest lifetime of a session grant: 24 hours.
pub const MAX_GRANT_MS: u64 = 86_400_000;
/// Longest `expires_at_ms - issued_at_ms` of a link (a ledger rule, not an encoding rule).
pub const MAX_LINK_VALIDITY_MS: u64 = 86_400_000;
/// Tolerance for request times (a node rule, not an encoding rule).
pub const CLOCK_SKEW_MS: u64 = 60_000;
/// Latest expiry of a `RecoveryRotate` after block time: 1 hour (rule K3 of PROTOCOL 8.5, a
/// ledger rule, not an encoding rule).
pub const MAX_RECOVERY_TTL_MS: u64 = 3_600_000;

/// The `u32` maxima the NCE length and count prefixes are compared with. Each equals its `usize`
/// constant (checked by the test below).
pub(crate) mod wire {
    pub(crate) const BLOCK_TXS: u32 = 1_000;
    pub(crate) const FILLS: u32 = 500;
    pub(crate) const MEMO_BYTES: u32 = 256;
    pub(crate) const ASSETS: u32 = 32;
    pub(crate) const MARKETS: u32 = 64;
    pub(crate) const LINK_ORIGINS: u32 = 8;
    pub(crate) const ORIGIN_BYTES: u32 = 128;
    pub(crate) const LEGACY_SIG_BYTES: u32 = 128;
    /// `string(32)` of `GenesisConfig.network_name` (PROTOCOL 8.1).
    pub(crate) const NETWORK_NAME_BYTES: u32 = 32;
}

#[cfg(test)]
mod tests {
    #![allow(clippy::arithmetic_side_effects)]

    use super::*;

    #[test]
    fn wire_maxima_equal_the_public_constants() {
        let pairs = [
            (wire::BLOCK_TXS, MAX_BLOCK_TXS),
            (wire::FILLS, MAX_FILLS),
            (wire::MEMO_BYTES, MAX_MEMO_BYTES),
            (wire::ASSETS, MAX_ASSETS),
            (wire::MARKETS, MAX_MARKETS),
            (wire::LINK_ORIGINS, MAX_LINK_ORIGINS),
            (wire::ORIGIN_BYTES, MAX_ORIGIN_BYTES),
            (wire::LEGACY_SIG_BYTES, MAX_LEGACY_SIG_BYTES),
        ];
        for (w, u) in pairs {
            assert_eq!(usize::try_from(w).ok(), Some(u));
        }
    }

    #[test]
    fn values_of_protocol_7_5() {
        assert_eq!(MAX_TX_BYTES, 1 << 16);
        assert_eq!(MAX_BLOCK_BYTES, 4 << 20);
        assert_eq!(MAX_GRANT_MS, 24 * 60 * 60 * 1000);
        assert_eq!(MAX_LINK_VALIDITY_MS, MAX_GRANT_MS);
        assert_eq!(CLOCK_SKEW_MS, 60 * 1000);
        assert_eq!(MAX_LINKS_PER_ACCOUNT, 16);
        assert_eq!(MAX_RECOVERY_TTL_MS, 60 * 60 * 1000);
    }
}

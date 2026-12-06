//! The composite prefix, the two Niscoa labels and the context registry (PROTOCOL 3.1, 3.2, 4).
//!
//! The signers of this crate take a registry row, never a ctx slice. So no code, inside the crate
//! or out, can sign under a ctx that is not in the registry.

/// RFC 10073 prefix of `M'`.
pub(crate) const PREFIX: &[u8; 32] = b"CompositeAlgorithmSignatures2025";
/// Label of the account key (ML-DSA-87 + Ed25519).
pub(crate) const LABEL_ACCOUNT: &[u8; 32] = b"NISCOA-V1-MLDSA87-Ed25519-SHA512";
/// Label of the session key (ML-DSA-65 + Ed25519).
pub(crate) const LABEL_SESSION: &[u8; 32] = b"NISCOA-V1-MLDSA65-Ed25519-SHA512";
/// SLH-DSA context string of the recovery key.
pub(crate) const RECOVER_CTX: &[u8; 17] = b"niscoa/recover/v1";

/// A registry row signed by an account key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // the rows are signed by the protocol functions of the encoding slice
pub(crate) enum AccountCtx {
    /// `niscoa/tx/v1`
    Tx,
    /// `niscoa/block/v1`
    Block,
    /// `niscoa/grant/v1`
    Grant,
    /// `niscoa/grant-revoke/v1`
    GrantRevoke,
}

impl AccountCtx {
    pub(crate) const ALL: [Self; 4] = [Self::Tx, Self::Block, Self::Grant, Self::GrantRevoke];

    /// The ASCII bytes of the row.
    pub(crate) const fn bytes(self) -> &'static [u8] {
        match self {
            Self::Tx => b"niscoa/tx/v1",
            Self::Block => b"niscoa/block/v1",
            Self::Grant => b"niscoa/grant/v1",
            Self::GrantRevoke => b"niscoa/grant-revoke/v1",
        }
    }

    /// The row whose bytes are `ctx`, if any.
    pub(crate) fn from_bytes(ctx: &[u8]) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.bytes() == ctx)
    }
}

/// A registry row signed by a session key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // the rows are signed by the protocol functions of the encoding slice
pub(crate) enum SessionCtx {
    /// `niscoa/session-open/v1`
    SessionOpen,
    /// `niscoa/order/v1`
    Order,
    /// `niscoa/cancel/v1`
    Cancel,
}

impl SessionCtx {
    pub(crate) const ALL: [Self; 3] = [Self::SessionOpen, Self::Order, Self::Cancel];

    /// The ASCII bytes of the row.
    pub(crate) const fn bytes(self) -> &'static [u8] {
        match self {
            Self::SessionOpen => b"niscoa/session-open/v1",
            Self::Order => b"niscoa/order/v1",
            Self::Cancel => b"niscoa/cancel/v1",
        }
    }

    /// The row whose bytes are `ctx`, if any.
    pub(crate) fn from_bytes(ctx: &[u8]) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.bytes() == ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_match_protocol_3_2() {
        let account: Vec<usize> = AccountCtx::ALL.iter().map(|c| c.bytes().len()).collect();
        assert_eq!(account, [12, 15, 15, 22]);
        let session: Vec<usize> = SessionCtx::ALL.iter().map(|c| c.bytes().len()).collect();
        assert_eq!(session, [22, 15, 16]);
        assert_eq!(RECOVER_CTX.len(), 17);
    }

    #[test]
    fn rows_are_distinct_and_never_empty() {
        let mut all: Vec<&[u8]> = AccountCtx::ALL.iter().map(|c| c.bytes()).collect();
        all.extend(SessionCtx::ALL.iter().map(|c| c.bytes()));
        all.push(RECOVER_CTX);
        let mut sorted = all.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len());
        assert!(all.iter().all(|c| !c.is_empty() && c.is_ascii()));
    }

    #[test]
    fn lookup() {
        for row in AccountCtx::ALL {
            assert_eq!(AccountCtx::from_bytes(row.bytes()), Some(row));
            assert_eq!(SessionCtx::from_bytes(row.bytes()), None);
        }
        for row in SessionCtx::ALL {
            assert_eq!(SessionCtx::from_bytes(row.bytes()), Some(row));
            assert_eq!(AccountCtx::from_bytes(row.bytes()), None);
        }
        assert_eq!(AccountCtx::from_bytes(b""), None);
        assert_eq!(AccountCtx::from_bytes(RECOVER_CTX), None);
    }
}

//! The error of key and signature operations.

use crate::nce::NceError;

/// Why a key or signature operation failed. No variant carries a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// The random number generator failed. Nothing was signed.
    #[error("the random number generator failed")]
    Entropy,
    /// A byte string does not have the exact length of its type.
    #[error("wrong length")]
    InvalidLength,
    /// The key may not sign this payload (PROTOCOL 8.4).
    #[error("this key may not sign this payload")]
    AuthNotAllowed,
    /// A signature the signer produced did not verify, or a signing library failed. The signature
    /// was discarded.
    #[error("the signature failed its own check and was discarded")]
    SelfCheckFailed,
    /// The object does not have a canonical encoding.
    #[error("canonical encoding: {0}")]
    Nce(#[from] NceError),
    /// A recovery transaction needs a non-zero `valid_until_ms` (PROTOCOL 4). Nothing was signed.
    #[error("a recovery transaction needs an expiry")]
    NoExpiry,
}

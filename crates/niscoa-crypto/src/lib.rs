//! Niscoa suite S1: composite and recovery signatures, addresses, key derivation, keystore and the
//! canonical encoding. See `docs/PROTOCOL.md` sections 2 to 7 and `docs/ARCHITECTURE.md` section 3.2.
//!
//! This is the one crate in which bytes are exact and secrets live.
//!
//! - No public function signs caller-chosen bytes or a caller-chosen ctx with an account, session or
//!   recovery key. The signers are private and typed by registry row (PROTOCOL 3.2).
//! - Signing draws its randomness from [`Entropy`] first. If that fails, signing fails. There is no
//!   deterministic fallback.
//! - Every signature is verified by its signer before it is returned.
//! - Secret types are wiped on drop and print only their type name.
//! - The crate reads no clock, file or network. [`OsEntropy`] is its only contact with the system.
#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::float_arithmetic)]
#![deny(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

// ---- primitives -------------------------------------------------------------------------------
mod address;
mod composite;
mod ctx;
mod ed25519;
mod entropy;
mod error;
mod hash;
mod hexfmt;
mod keys;
mod recovery;
mod scrub;
mod secret;

pub use address::{Address, AddressError, HRP, SUITE_S1};
pub use composite::{MlDsaSet, composite_verify};
pub use ed25519::ed25519_verify_strict;
pub use entropy::{Entropy, OsEntropy};
pub use error::CryptoError;
pub use hash::{Hash32, ParseHash32Error, ct_eq, sha3_256, sha512};
pub use keys::{
    AccountPublicKey, AccountSignature, RecoveryPublicKey, RecoverySignature, SessionPublicKey,
    SessionSignature,
};
pub use recovery::recovery_commit;
pub use secret::{AccountSecret, RecoverySecret, SessionSecret};

// ---- canonical encoding and protocol objects --------------------------------------------------
// `nce` holds the core (primitives slice) and `nce/types.rs` (encoding slice). `proto` belongs to
// the encoding slice apart from `proto/reason.rs`.
pub mod nce;
pub mod proto;

// ---- key derivation -----------------------------------------------------------------------------
pub mod derive;

// ---- keystore -----------------------------------------------------------------------------------
pub mod keystore;

// ---- unit tests of the frozen signing vectors ---------------------------------------------------
// The signers are crate-private, so the vectors that hold a signature are produced and checked here.
// `extern crate self` lets the shared helpers in `tests/common` name this crate as `niscoa_crypto`.
#[cfg(test)]
extern crate self as niscoa_crypto;
#[cfg(test)]
mod kat_tests;

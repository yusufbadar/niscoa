//! Secret keys. Each holds its seed on the heap in a buffer that is wiped on drop, plus its public
//! key. `Debug` writes the type name only. There is no `Clone`, `Serialize` or `Display`.

use core::fmt;

use zeroize::Zeroizing;

use crate::ctx::{AccountCtx, SessionCtx};
use crate::keys::{
    AccountPublicKey, AccountSignature, RecoveryPublicKey, RecoverySignature, SessionPublicKey,
    SessionSignature,
};
use crate::{CryptoError, Entropy, Hash32, composite, recovery, recovery_commit};

/// A seed of `K` parts of 32 bytes, on the heap, wiped on drop.
type Seed<const K: usize> = Box<Zeroizing<[[u8; 32]; K]>>;

/// Copies `seed` into a new heap buffer. The bytes go straight to the heap.
fn boxed_seed<const K: usize>(seed: &[u8]) -> Seed<K> {
    let mut parts: Seed<K> = Box::new(Zeroizing::new([[0u8; 32]; K]));
    for (o, b) in parts.as_flattened_mut().iter_mut().zip(seed.iter()) {
        *o = *b;
    }
    parts
}

/// An account secret: `xi [32] || ed_seed [32]` (PROTOCOL 3.1).
pub struct AccountSecret {
    seed: Seed<2>,
    public: AccountPublicKey,
}

impl AccountSecret {
    /// The account secret of a 64-byte seed. Computes the public key.
    pub fn from_seed(seed: &[u8; 64]) -> Self {
        crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_FROM_SEED }, _>(|| {
            let seed = boxed_seed::<2>(seed);
            let [xi, ed_seed] = &**seed;
            let public = composite::account_public_key(xi, ed_seed);
            Self { seed, public }
        })
    }

    /// The public key.
    pub fn public_key(&self) -> AccountPublicKey {
        self.public.clone()
    }

    /// Signs `message` under a registry row. Crate-private: the public signers take an object.
    pub(crate) fn sign(
        &self,
        ctx: AccountCtx,
        message: &[u8],
        rng: &mut dyn Entropy,
    ) -> Result<AccountSignature, CryptoError> {
        let [xi, ed_seed] = &**self.seed;
        composite::account_sign(xi, ed_seed, &self.public, ctx, message, rng)
    }
}

impl fmt::Debug for AccountSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccountSecret")
    }
}

/// A session secret: `xi [32] || ed_seed [32]` (PROTOCOL 3.1, 6.3).
pub struct SessionSecret {
    seed: Seed<2>,
    public: SessionPublicKey,
}

impl SessionSecret {
    /// A new session secret of 64 bytes from `rng`.
    ///
    /// # Errors
    ///
    /// [`CryptoError::Entropy`] when `rng` fails.
    pub fn generate(rng: &mut dyn Entropy) -> Result<Self, CryptoError> {
        crate::scrub::scrubbed::<{ crate::scrub::SESSION_FROM_SEED }, _>(|| {
            let mut seed: Seed<2> = Box::new(Zeroizing::new([[0u8; 32]; 2]));
            rng.fill(seed.as_flattened_mut())
                .map_err(|_| CryptoError::Entropy)?;
            Ok(Self::from_boxed(seed))
        })
    }

    /// The session secret of a 64-byte seed. Computes the public key.
    pub fn from_seed(seed: &[u8; 64]) -> Self {
        crate::scrub::scrubbed::<{ crate::scrub::SESSION_FROM_SEED }, _>(|| {
            Self::from_boxed(boxed_seed::<2>(seed))
        })
    }

    fn from_boxed(seed: Seed<2>) -> Self {
        let [xi, ed_seed] = &**seed;
        let public = composite::session_public_key(xi, ed_seed);
        Self { seed, public }
    }

    /// A copy of the 64-byte seed, for the CLI session file. niscoa-wasm MUST NOT export it.
    pub fn to_seed(&self) -> Zeroizing<[u8; 64]> {
        let mut out = Zeroizing::new([0u8; 64]);
        for (o, b) in out.iter_mut().zip(self.seed.as_flattened().iter()) {
            *o = *b;
        }
        out
    }

    /// The public key.
    pub fn public_key(&self) -> SessionPublicKey {
        self.public.clone()
    }

    /// Signs `message` under a registry row. Crate-private: the public signers take an object.
    pub(crate) fn sign(
        &self,
        ctx: SessionCtx,
        message: &[u8],
        rng: &mut dyn Entropy,
    ) -> Result<SessionSignature, CryptoError> {
        let [xi, ed_seed] = &**self.seed;
        composite::session_sign(xi, ed_seed, &self.public, ctx, message, rng)
    }
}

impl fmt::Debug for SessionSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionSecret")
    }
}

/// A recovery secret: `SK.seed [32] || SK.prf [32] || PK.seed [32]` (PROTOCOL 4, 6.1).
pub struct RecoverySecret {
    seed: Seed<3>,
    public: RecoveryPublicKey,
}

impl RecoverySecret {
    /// The recovery secret of a 96-byte seed. Computes the public key (a full top tree).
    pub fn from_seed(seed: &[u8; 96]) -> Self {
        crate::scrub::scrubbed::<{ crate::scrub::RECOVERY_FROM_SEED }, _>(|| {
            let seed = boxed_seed::<3>(seed);
            let public = recovery::public_key(&seed);
            Self { seed, public }
        })
    }

    /// The public key.
    pub fn public_key(&self) -> RecoveryPublicKey {
        self.public.clone()
    }

    /// `recovery_commit` of the public key.
    pub fn commitment(&self) -> Hash32 {
        recovery_commit(&self.public)
    }

    /// Signs the NCE bytes of a `TxBody` with ctx `niscoa/recover/v1`. Crate-private: the public
    /// signer takes a `TxBody` and refuses every payload but `RecoveryRotate`.
    pub(crate) fn sign_tx_body(
        &self,
        nce_body: &[u8],
        rng: &mut dyn Entropy,
    ) -> Result<RecoverySignature, CryptoError> {
        recovery::sign(&self.seed, &self.public, nce_body, rng)
    }
}

impl fmt::Debug for RecoverySecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RecoverySecret")
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use super::*;
    use crate::entropy::testing::{Counter, Failing, FailingOther, FailsAfterWriting};

    #[test]
    fn debug_is_the_type_name() {
        let seed = [0x42u8; 64];
        assert_eq!(format!("{:?}", AccountSecret::from_seed(&seed)), "AccountSecret");
        assert_eq!(format!("{:#?}", SessionSecret::from_seed(&seed)), "SessionSecret");
        assert_eq!(
            format!("{:?}", RecoverySecret::from_seed(&[0x42; 96])),
            "RecoverySecret"
        );
    }

    #[test]
    fn seed_round_trip() {
        let mut seed = [0u8; 64];
        for (i, b) in seed.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap();
        }
        let s = SessionSecret::from_seed(&seed);
        assert_eq!(*s.to_seed(), seed);
        assert_eq!(
            SessionSecret::from_seed(&s.to_seed()).public_key(),
            s.public_key()
        );
    }

    #[test]
    fn generate_draws_64_bytes_and_fails_closed() {
        let a = SessionSecret::generate(&mut Counter::new(b"g")).unwrap();
        let b = SessionSecret::generate(&mut Counter::new(b"g")).unwrap();
        assert_eq!(a.to_seed(), b.to_seed());
        assert_eq!(&a.to_seed()[..], &crate::sha512(&[b"g", &0u64.to_be_bytes()])[..]);
        assert!(matches!(
            SessionSecret::generate(&mut Failing),
            Err(CryptoError::Entropy)
        ));
        assert!(matches!(
            SessionSecret::generate(&mut FailingOther),
            Err(CryptoError::Entropy)
        ));
    }

    #[test]
    fn a_partial_fill_is_never_used() {
        // Ruling 50: the source writes half of the buffer, then fails. Nothing comes out.
        assert!(matches!(
            SessionSecret::generate(&mut FailsAfterWriting),
            Err(CryptoError::Entropy)
        ));
        let seed = [0x25u8; 64];
        assert!(matches!(
            AccountSecret::from_seed(&seed).sign(AccountCtx::Tx, b"m", &mut FailsAfterWriting),
            Err(CryptoError::Entropy)
        ));
        assert!(matches!(
            SessionSecret::from_seed(&seed).sign(SessionCtx::Order, b"m", &mut FailsAfterWriting),
            Err(CryptoError::Entropy)
        ));
        assert!(matches!(
            RecoverySecret::from_seed(&[0x25; 96]).sign_tx_body(b"m", &mut FailsAfterWriting),
            Err(CryptoError::Entropy)
        ));
    }

    #[test]
    fn every_signer_fails_closed() {
        let seed = [0x24u8; 64];
        let a = AccountSecret::from_seed(&seed);
        let s = SessionSecret::from_seed(&seed);
        let r = RecoverySecret::from_seed(&[0x24; 96]);
        for row in AccountCtx::ALL {
            assert!(matches!(
                a.sign(row, b"m", &mut Failing),
                Err(CryptoError::Entropy)
            ));
        }
        for row in SessionCtx::ALL {
            assert!(matches!(
                s.sign(row, b"m", &mut Failing),
                Err(CryptoError::Entropy)
            ));
        }
        assert!(matches!(
            r.sign_tx_body(b"m", &mut Failing),
            Err(CryptoError::Entropy)
        ));
        assert!(matches!(
            r.sign_tx_body(b"m", &mut FailingOther),
            Err(CryptoError::Entropy)
        ));
    }

    #[test]
    fn signers_verify() {
        let seed = [0x31u8; 64];
        let mut rng = Counter::new(b"sv");
        let a = AccountSecret::from_seed(&seed);
        let sig = a.sign(AccountCtx::Block, b"header", &mut rng).unwrap();
        assert!(a.public_key().verify(AccountCtx::Block, b"header", &sig));
        assert!(a.public_key().is_well_formed());
        let s = SessionSecret::from_seed(&seed);
        let sig = s.sign(SessionCtx::Order, b"order", &mut rng).unwrap();
        assert!(s.public_key().verify(SessionCtx::Order, b"order", &sig));
        assert!(s.public_key().is_well_formed());
        let r = RecoverySecret::from_seed(&[0x31; 96]);
        let sig = r.sign_tx_body(b"body", &mut rng).unwrap();
        assert!(r.public_key().verify_tx_body(b"body", &sig));
        assert_eq!(r.commitment(), recovery_commit(&r.public_key()));
    }
}

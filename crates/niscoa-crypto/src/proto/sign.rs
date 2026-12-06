//! The typed signing and verifying functions (ARCHITECTURE 3.2, PROTOCOL 4).
//!
//! These are the only public functions that sign with an account, session or recovery key. Each
//! one encodes its object with NCE and signs those bytes under the registry row of the object. No
//! function here takes caller bytes or a caller ctx. A `verify_*` function returns false for an
//! object that does not encode.
//!
//! The crate-private signers draw fresh randomness from `rng` (`CryptoError::Entropy` when it
//! fails) and verify each signature before they return it (`CryptoError::SelfCheckFailed`).

use crate::ctx::{AccountCtx, SessionCtx};
use crate::nce::{self, Canonical};
use crate::proto::{
    BlockHeader, CancelIntent, GrantRevoke, OrderIntent, Payload, SessionGrant, SessionOpen, SignedGrant,
    SignedOrder, SignedTx, TxAuth, TxBody,
};
use crate::{
    AccountPublicKey, AccountSecret, AccountSignature, CryptoError, Entropy, RecoverySecret,
    SessionPublicKey, SessionSecret, SessionSignature,
};

/// The NCE bytes of `value`, as a `CryptoError`.
fn encode<T: Canonical>(value: &T) -> Result<Vec<u8>, CryptoError> {
    Ok(nce::to_bytes(value)?)
}

/// Signs `body` with the account key, ctx `niscoa/tx/v1`, and returns it with `Composite` auth.
///
/// # Errors
///
/// `AuthNotAllowed` for a `RecoveryRotate` payload (PROTOCOL 8.5), `Nce` when the body does not
/// encode, `Entropy` when `rng` fails, `SelfCheckFailed` when the new signature does not verify.
pub fn sign_tx(key: &AccountSecret, body: TxBody, rng: &mut dyn Entropy) -> Result<SignedTx, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_SIGN }, _>(|| {
        if matches!(body.payload, Payload::RecoveryRotate(_)) {
            return Err(CryptoError::AuthNotAllowed);
        }
        let bytes = encode(&body)?;
        let sig = key.sign(AccountCtx::Tx, &bytes, rng)?;
        Ok(SignedTx {
            body,
            auth: TxAuth::Composite { sig },
        })
    })
}

/// Signs `body` with the recovery key, SLH-DSA ctx `niscoa/recover/v1`, and returns it with
/// `Recovery` auth carrying the recovery public key.
///
/// # Errors
///
/// `AuthNotAllowed` for every payload except `RecoveryRotate`, `NoExpiry` when
/// `valid_until_ms` is 0 (PROTOCOL 4), `Nce` when the body does not encode, `Entropy` when `rng`
/// fails, `SelfCheckFailed` when the new signature does not verify. The first two are checked
/// before any byte is drawn.
pub fn sign_tx_recovery(
    key: &RecoverySecret,
    body: TxBody,
    rng: &mut dyn Entropy,
) -> Result<SignedTx, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::RECOVERY_SIGN }, _>(|| {
        if !matches!(body.payload, Payload::RecoveryRotate(_)) {
            return Err(CryptoError::AuthNotAllowed);
        }
        if body.valid_until_ms == 0 {
            return Err(CryptoError::NoExpiry);
        }
        let bytes = encode(&body)?;
        let sig = key.sign_tx_body(&bytes, rng)?;
        Ok(SignedTx {
            body,
            auth: TxAuth::Recovery {
                recovery_pk: key.public_key(),
                sig,
            },
        })
    })
}

/// Checks the signature of `tx` only: `Composite` under `account_pk`, `Recovery` under
/// `auth.recovery_pk` (`account_pk` is then ignored). Which auth a payload allows, the nonce and
/// the recovery commitment are ledger rules (PROTOCOL 8.5).
pub fn verify_tx(tx: &SignedTx, account_pk: &AccountPublicKey) -> bool {
    let Ok(bytes) = nce::to_bytes(&tx.body) else {
        return false;
    };
    match &tx.auth {
        TxAuth::Composite { sig } => account_pk.verify(AccountCtx::Tx, &bytes, sig),
        TxAuth::Recovery { recovery_pk, sig } => recovery_pk.verify_tx_body(&bytes, sig),
    }
}

/// Signs `NCE(header)` with the sequencer's account key, ctx `niscoa/block/v1`.
///
/// # Errors
///
/// `Nce` when the header does not encode, `Entropy`, `SelfCheckFailed`.
pub fn sign_block_header(
    key: &AccountSecret,
    header: &BlockHeader,
    rng: &mut dyn Entropy,
) -> Result<AccountSignature, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_SIGN }, _>(|| {
        key.sign(AccountCtx::Block, &encode(header)?, rng)
    })
}

/// Checks a block signature, ctx `niscoa/block/v1`.
pub fn verify_block_header(
    header: &BlockHeader,
    sig: &AccountSignature,
    sequencer_pk: &AccountPublicKey,
) -> bool {
    nce::to_bytes(header).is_ok_and(|bytes| sequencer_pk.verify(AccountCtx::Block, &bytes, sig))
}

/// Signs `NCE(grant)` with the account key, ctx `niscoa/grant/v1`.
///
/// # Errors
///
/// `Nce` when the grant does not encode (this includes every field rule of PROTOCOL 10.1),
/// `Entropy`, `SelfCheckFailed`.
pub fn sign_grant(
    key: &AccountSecret,
    grant: SessionGrant,
    rng: &mut dyn Entropy,
) -> Result<SignedGrant, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_SIGN }, _>(|| {
        let sig = key.sign(AccountCtx::Grant, &encode(&grant)?, rng)?;
        Ok(SignedGrant { grant, sig })
    })
}

/// Checks a grant signature, ctx `niscoa/grant/v1`.
pub fn verify_grant(grant: &SignedGrant, account_pk: &AccountPublicKey) -> bool {
    nce::to_bytes(&grant.grant).is_ok_and(|bytes| account_pk.verify(AccountCtx::Grant, &bytes, &grant.sig))
}

/// Signs `NCE(revoke)` with the account key, ctx `niscoa/grant-revoke/v1`.
///
/// # Errors
///
/// `Nce` when the object does not encode, `Entropy`, `SelfCheckFailed`.
pub fn sign_grant_revoke(
    key: &AccountSecret,
    revoke: &GrantRevoke,
    rng: &mut dyn Entropy,
) -> Result<AccountSignature, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::ACCOUNT_SIGN }, _>(|| {
        key.sign(AccountCtx::GrantRevoke, &encode(revoke)?, rng)
    })
}

/// Checks a revoke signature, ctx `niscoa/grant-revoke/v1`.
pub fn verify_grant_revoke(
    revoke: &GrantRevoke,
    sig: &AccountSignature,
    account_pk: &AccountPublicKey,
) -> bool {
    nce::to_bytes(revoke).is_ok_and(|bytes| account_pk.verify(AccountCtx::GrantRevoke, &bytes, sig))
}

/// Signs `NCE(open)` with the session key, ctx `niscoa/session-open/v1`.
///
/// # Errors
///
/// `Nce` when the object does not encode, `Entropy`, `SelfCheckFailed`.
pub fn sign_session_open(
    key: &SessionSecret,
    open: &SessionOpen,
    rng: &mut dyn Entropy,
) -> Result<SessionSignature, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::SESSION_SIGN }, _>(|| {
        key.sign(SessionCtx::SessionOpen, &encode(open)?, rng)
    })
}

/// Checks a session-open signature, ctx `niscoa/session-open/v1`.
pub fn verify_session_open(
    open: &SessionOpen,
    sig: &SessionSignature,
    session_pk: &SessionPublicKey,
) -> bool {
    nce::to_bytes(open).is_ok_and(|bytes| session_pk.verify(SessionCtx::SessionOpen, &bytes, sig))
}

/// Signs `NCE(intent)` with the session key, ctx `niscoa/order/v1`.
///
/// # Errors
///
/// `Nce` when the intent does not encode (for example `Fok`), `Entropy`, `SelfCheckFailed`.
pub fn sign_order(
    key: &SessionSecret,
    intent: OrderIntent,
    rng: &mut dyn Entropy,
) -> Result<SignedOrder, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::SESSION_SIGN }, _>(|| {
        let sig = key.sign(SessionCtx::Order, &encode(&intent)?, rng)?;
        Ok(SignedOrder { intent, sig })
    })
}

/// Checks an order signature, ctx `niscoa/order/v1`.
pub fn verify_order(order: &SignedOrder, session_pk: &SessionPublicKey) -> bool {
    nce::to_bytes(&order.intent).is_ok_and(|bytes| session_pk.verify(SessionCtx::Order, &bytes, &order.sig))
}

/// Signs `NCE(cancel)` with the session key, ctx `niscoa/cancel/v1`.
///
/// # Errors
///
/// `Nce` when the object does not encode, `Entropy`, `SelfCheckFailed`.
pub fn sign_cancel(
    key: &SessionSecret,
    cancel: &CancelIntent,
    rng: &mut dyn Entropy,
) -> Result<SessionSignature, CryptoError> {
    crate::scrub::scrubbed::<{ crate::scrub::SESSION_SIGN }, _>(|| {
        key.sign(SessionCtx::Cancel, &encode(cancel)?, rng)
    })
}

/// Checks a cancel signature, ctx `niscoa/cancel/v1`.
pub fn verify_cancel(cancel: &CancelIntent, sig: &SessionSignature, session_pk: &SessionPublicKey) -> bool {
    nce::to_bytes(cancel).is_ok_and(|bytes| session_pk.verify(SessionCtx::Cancel, &bytes, sig))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

    use niscoa_types::{Amount, MarketId, OrderId, Price, Qty, Side, Tif};

    use super::*;
    use crate::entropy::testing::{Counter, Counting, Failing, FailingOther};
    use crate::nce::NceError;
    use crate::proto::tx::VERSION as VERSION_V1;
    use crate::proto::{Budget, ChainId, GrantId, RecoveryRotate, Register, SignedTx, Transfer};
    use crate::{Address, Hash32, recovery_commit};

    fn account() -> AccountSecret {
        AccountSecret::from_seed(&[7; 64])
    }

    fn session() -> SessionSecret {
        SessionSecret::from_seed(&[8; 64])
    }

    fn recovery() -> RecoverySecret {
        RecoverySecret::from_seed(&[9; 96])
    }

    fn chain() -> ChainId {
        Hash32([0x5a; 32])
    }

    fn address() -> Address {
        let key = account();
        Address::from_keys(&key.public_key(), &recovery_commit(&recovery().public_key()))
    }

    fn body(payload: Payload) -> TxBody {
        TxBody {
            version: VERSION_V1,
            chain_id: chain(),
            account: address(),
            nonce: 3,
            valid_until_ms: 1_796_600_000_000,
            payload,
        }
    }

    fn transfer() -> Payload {
        Payload::Transfer(Transfer {
            to: address(),
            asset: "NIS".parse().unwrap(),
            amount: Amount::from_raw(5),
            memo: String::new(),
        })
    }

    fn rotate() -> Payload {
        Payload::RecoveryRotate(RecoveryRotate {
            new_account_pk: account().public_key(),
            new_recovery_commit: None,
        })
    }

    fn grant_id() -> GrantId {
        Hash32([0x33; 32])
    }

    fn grant() -> SessionGrant {
        SessionGrant {
            version: VERSION_V1,
            chain_id: chain(),
            account: address(),
            session_pk: session().public_key(),
            not_before_ms: 1_000,
            expires_at_ms: 2_000,
            salt: [1; 16],
            markets: vec!["NIS-USD".parse::<MarketId>().unwrap()],
            budgets: vec![Budget {
                asset: "USD".parse().unwrap(),
                limit: Amount::from_raw(10),
                per_order_max: Amount::from_raw(5),
            }],
        }
    }

    fn revoke() -> GrantRevoke {
        GrantRevoke {
            version: VERSION_V1,
            chain_id: chain(),
            account: address(),
            grant_id: None,
            issued_at_ms: 1_500,
        }
    }

    fn open() -> SessionOpen {
        SessionOpen {
            version: VERSION_V1,
            chain_id: chain(),
            grant_id: grant_id(),
            issued_at_ms: 1_500,
        }
    }

    fn intent() -> OrderIntent {
        OrderIntent {
            version: VERSION_V1,
            chain_id: chain(),
            account: address(),
            grant_id: grant_id(),
            market: "NIS-USD".parse().unwrap(),
            side: Side::Bid,
            price: Price::from_raw(100_000_000),
            qty: Qty::from_raw(1_000_000),
            tif: Tif::Gtc,
            post_only: false,
            client_id: [2; 16],
            expires_at_ms: 1_900,
        }
    }

    fn cancel() -> CancelIntent {
        CancelIntent {
            version: VERSION_V1,
            chain_id: chain(),
            grant_id: grant_id(),
            order_id: OrderId(42),
            issued_at_ms: 1_500,
        }
    }

    #[test]
    fn auth_is_tied_to_the_payload() {
        let mut rng = Counter::new(b"sign-tests");
        assert_eq!(
            sign_tx(&account(), body(rotate()), &mut rng).err(),
            Some(CryptoError::AuthNotAllowed)
        );
        let register = Payload::Register(Register {
            account_pk: account().public_key(),
            recovery_commit: Hash32([0; 32]),
        });
        for payload in [transfer(), register] {
            assert_eq!(
                sign_tx_recovery(&recovery(), body(payload), &mut rng).err(),
                Some(CryptoError::AuthNotAllowed)
            );
        }
    }

    #[test]
    fn signed_tx_verifies_and_tampering_fails() {
        let mut rng = Counter::new(b"sign-tests");
        let pk = account().public_key();
        let tx = sign_tx(&account(), body(transfer()), &mut rng).unwrap();
        assert!(verify_tx(&tx, &pk));
        let mut moved = tx.clone();
        moved.body.nonce = 4;
        assert!(!verify_tx(&moved, &pk));
        let other = AccountSecret::from_seed(&[1; 64]).public_key();
        assert!(!verify_tx(&tx, &other));

        let tx = sign_tx_recovery(&recovery(), body(rotate()), &mut rng).unwrap();
        assert!(verify_tx(&tx, &other), "account_pk is ignored for Recovery");
        let TxAuth::Recovery { recovery_pk, .. } = &tx.auth else {
            panic!("Recovery auth expected")
        };
        assert_eq!(recovery_pk, &recovery().public_key());
        let mut moved = tx;
        moved.body.nonce = 4;
        assert!(!verify_tx(&moved, &pk));
    }

    #[test]
    fn objects_that_do_not_encode_are_refused() {
        let mut rng = Counter::new(b"sign-tests");
        let mut b = body(transfer());
        b.version = 2;
        assert_eq!(
            sign_tx(&account(), b.clone(), &mut rng).err(),
            Some(CryptoError::Nce(NceError::UnsupportedVersion))
        );
        let tx = sign_tx(&account(), body(transfer()), &mut rng).unwrap();
        let bad = SignedTx {
            body: b,
            auth: tx.auth,
        };
        assert!(!verify_tx(&bad, &account().public_key()));

        let mut i = intent();
        i.tif = Tif::Fok;
        assert_eq!(
            sign_order(&session(), i.clone(), &mut rng).err(),
            Some(CryptoError::Nce(NceError::InvalidTag))
        );
        let good = sign_order(&session(), intent(), &mut rng).unwrap();
        let bad = SignedOrder {
            intent: i,
            sig: good.sig,
        };
        assert!(!verify_order(&bad, &session().public_key()));

        let mut g = grant();
        g.budgets.clear();
        assert_eq!(
            sign_grant(&account(), g, &mut rng).err(),
            Some(CryptoError::Nce(NceError::OutOfRange))
        );
    }

    #[test]
    fn a_recovery_transaction_needs_an_expiry() {
        let mut rng = Counting::new();
        let mut b = body(rotate());
        b.valid_until_ms = 0;
        assert_eq!(
            sign_tx_recovery(&recovery(), b, &mut rng).err(),
            Some(CryptoError::NoExpiry)
        );
        assert_eq!(rng.drawn, 0);
        // AuthNotAllowed comes first.
        let mut b = body(transfer());
        b.valid_until_ms = 0;
        assert_eq!(
            sign_tx_recovery(&recovery(), b, &mut rng).err(),
            Some(CryptoError::AuthNotAllowed)
        );
        assert_eq!(rng.drawn, 0);
    }

    #[test]
    fn failing_entropy_fails_every_signer() {
        for make in [
            || Box::new(Failing) as Box<dyn Entropy>,
            || Box::new(FailingOther) as Box<dyn Entropy>,
        ] {
            let e = Some(CryptoError::Entropy);
            assert_eq!(sign_tx(&account(), body(transfer()), &mut *make()).err(), e);
            assert_eq!(
                sign_tx_recovery(&recovery(), body(rotate()), &mut *make()).err(),
                e
            );
            let header = header();
            assert_eq!(sign_block_header(&account(), &header, &mut *make()).err(), e);
            assert_eq!(sign_grant(&account(), grant(), &mut *make()).err(), e);
            assert_eq!(sign_grant_revoke(&account(), &revoke(), &mut *make()).err(), e);
            assert_eq!(sign_session_open(&session(), &open(), &mut *make()).err(), e);
            assert_eq!(sign_order(&session(), intent(), &mut *make()).err(), e);
            assert_eq!(sign_cancel(&session(), &cancel(), &mut *make()).err(), e);
        }
    }

    fn header() -> BlockHeader {
        BlockHeader {
            version: VERSION_V1,
            chain_id: chain(),
            height: 1,
            prev: Hash32([0; 32]),
            tx_root: Hash32([1; 32]),
            tx_count: 0,
            state_root: Hash32([2; 32]),
            time_ms: 1_000,
        }
    }

    /// Each typed signature verifies under its own row and fails under every other row.
    #[test]
    fn a_signature_is_bound_to_its_row() {
        let mut rng = Counter::new(b"sign-tests");
        let a = account();
        let apk = a.public_key();
        let cases: [(AccountCtx, Vec<u8>, AccountSignature); 4] = [
            {
                let tx = sign_tx(&a, body(transfer()), &mut rng).unwrap();
                let TxAuth::Composite { sig } = tx.auth else {
                    panic!("Composite expected")
                };
                (AccountCtx::Tx, nce::to_bytes(&tx.body).unwrap(), sig)
            },
            {
                let sig = sign_block_header(&a, &header(), &mut rng).unwrap();
                assert!(verify_block_header(&header(), &sig, &apk));
                (AccountCtx::Block, nce::to_bytes(&header()).unwrap(), sig)
            },
            {
                let signed = sign_grant(&a, grant(), &mut rng).unwrap();
                assert!(verify_grant(&signed, &apk));
                (AccountCtx::Grant, nce::to_bytes(&grant()).unwrap(), signed.sig)
            },
            {
                let sig = sign_grant_revoke(&a, &revoke(), &mut rng).unwrap();
                assert!(verify_grant_revoke(&revoke(), &sig, &apk));
                (AccountCtx::GrantRevoke, nce::to_bytes(&revoke()).unwrap(), sig)
            },
        ];
        for (row, msg, sig) in &cases {
            for other in AccountCtx::ALL {
                assert_eq!(
                    apk.verify(other, msg, sig),
                    other == *row,
                    "{row:?} under {other:?}"
                );
            }
        }

        let s = session();
        let spk = s.public_key();
        let cases: [(SessionCtx, Vec<u8>, SessionSignature); 3] = [
            {
                let sig = sign_session_open(&s, &open(), &mut rng).unwrap();
                assert!(verify_session_open(&open(), &sig, &spk));
                (SessionCtx::SessionOpen, nce::to_bytes(&open()).unwrap(), sig)
            },
            {
                let signed = sign_order(&s, intent(), &mut rng).unwrap();
                assert!(verify_order(&signed, &spk));
                (SessionCtx::Order, nce::to_bytes(&intent()).unwrap(), signed.sig)
            },
            {
                let sig = sign_cancel(&s, &cancel(), &mut rng).unwrap();
                assert!(verify_cancel(&cancel(), &sig, &spk));
                (SessionCtx::Cancel, nce::to_bytes(&cancel()).unwrap(), sig)
            },
        ];
        for (row, msg, sig) in &cases {
            for other in SessionCtx::ALL {
                assert_eq!(
                    spk.verify(other, msg, sig),
                    other == *row,
                    "{row:?} under {other:?}"
                );
            }
        }
    }

    #[test]
    fn verifiers_reject_other_objects() {
        let mut rng = Counter::new(b"sign-tests");
        let s = session();
        let spk = s.public_key();
        let sig = sign_cancel(&s, &cancel(), &mut rng).unwrap();
        let mut other = cancel();
        other.order_id = OrderId(43);
        assert!(!verify_cancel(&other, &sig, &spk));
        let sig = sign_session_open(&s, &open(), &mut rng).unwrap();
        let mut other = open();
        other.issued_at_ms = 1_501;
        assert!(!verify_session_open(&other, &sig, &spk));
        let a = account();
        let sig = sign_grant_revoke(&a, &revoke(), &mut rng).unwrap();
        let mut other = revoke();
        other.grant_id = Some(grant_id());
        assert!(!verify_grant_revoke(&other, &sig, &a.public_key()));
        let sig = sign_block_header(&a, &header(), &mut rng).unwrap();
        let mut other = header();
        other.height = 2;
        assert!(!verify_block_header(&other, &sig, &a.public_key()));
        let mut signed = sign_grant(&a, grant(), &mut rng).unwrap();
        signed.grant.salt = [3; 16];
        assert!(!verify_grant(&signed, &a.public_key()));
    }
}

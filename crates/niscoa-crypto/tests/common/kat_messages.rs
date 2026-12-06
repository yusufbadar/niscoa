//! Hand-built NCE of the fixed objects the KATs sign (PROTOCOL 7, 8.3, 8.4, 10.9). The encoding
//! slice checks these bytes against its own types.
//!
//! Shared by the integration tests and the unit tests in `src/kat_tests.rs`.
#![allow(dead_code)]
#![allow(clippy::arithmetic_side_effects)]

/// `chain_id` of every KAT message: 32 zero bytes.
pub const CHAIN_ID: [u8; 32] = [0; 32];
/// `TxBody.valid_until_ms` of every KAT transaction (non-zero, PROTOCOL 4 wallet rule).
pub const VALID_UNTIL_MS: u64 = 1_796_600_000_000;

fn address(fill: u8) -> Vec<u8> {
    let mut a = vec![0x01];
    a.extend_from_slice(&[fill; 32]);
    a
}

/// `TxBody { version 1, chain_id, account 01||22.., nonce 1, valid_until_ms, Transfer { to
/// 01||11.., asset "NIS", amount 100000000, memo "kat" } }`: 143 bytes.
pub fn transfer_body() -> Vec<u8> {
    let mut m = vec![1u8];
    m.extend_from_slice(&CHAIN_ID);
    m.extend_from_slice(&address(0x22));
    m.extend_from_slice(&1u64.to_be_bytes());
    m.extend_from_slice(&VALID_UNTIL_MS.to_be_bytes());
    m.push(3); // Transfer
    m.extend_from_slice(&address(0x11));
    m.push(3);
    m.extend_from_slice(b"NIS");
    m.extend_from_slice(&100_000_000u128.to_be_bytes());
    m.extend_from_slice(&3u32.to_be_bytes());
    m.extend_from_slice(b"kat");
    assert_eq!(m.len(), 143);
    m
}

/// `CancelIntent { version 1, chain_id, grant_id 33.., order_id 42, issued_at_ms }`: 81 bytes.
pub fn cancel_intent() -> Vec<u8> {
    let mut m = vec![1u8];
    m.extend_from_slice(&CHAIN_ID);
    m.extend_from_slice(&[0x33; 32]);
    m.extend_from_slice(&42u64.to_be_bytes());
    m.extend_from_slice(&1_796_599_000_000u64.to_be_bytes());
    assert_eq!(m.len(), 81);
    m
}

/// `TxBody { version 1, chain_id, account 01||22.., nonce 0, valid_until_ms, RecoveryRotate {
/// new_account_pk, new_recovery_commit Some(44..) } }`: 2740 bytes.
pub fn recovery_rotate_body(new_account_pk: &[u8]) -> Vec<u8> {
    assert_eq!(new_account_pk.len(), 2624);
    let mut m = vec![1u8];
    m.extend_from_slice(&CHAIN_ID);
    m.extend_from_slice(&address(0x22));
    m.extend_from_slice(&0u64.to_be_bytes());
    m.extend_from_slice(&VALID_UNTIL_MS.to_be_bytes());
    m.push(8); // RecoveryRotate
    m.extend_from_slice(new_account_pk);
    m.push(1);
    m.extend_from_slice(&[0x44; 32]);
    assert_eq!(m.len(), 2740);
    m
}

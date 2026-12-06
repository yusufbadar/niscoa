//! JSON golden files of the `proto` types (ARCHITECTURE 3, "JSON golden files", and API 2.2, 2.4 to
//! 2.8), and the examples of API.md read and written again.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;
mod common_encoding;

use niscoa_crypto::Hash32;
use niscoa_crypto::nce;
use niscoa_crypto::proto::{
    AssetSpec, BlockHeader, Budget, CancelIntent, Chain, ChainParams, Fill, GenesisConfig, GrantRevoke,
    KeyState, LegacyId, LegacyScheme, LinkRecord, MarketSpec, NetworkKind, OrderIntent, Payload,
    SessionGrant, SessionOpen, SignedBlock, SignedGrant, SignedOrder, SignedTx, TxAuth, TxBody,
    sign_block_header, sign_grant, sign_order,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use common::{FixedEntropy, check_golden, counting, write_golden};
use common_encoding::*;

fn payload(name: &str) -> Payload {
    tx_bodies()
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap()
        .1
        .payload
}

fn header() -> BlockHeader {
    block_header(*Chain::new(genesis()).unwrap().chain_id())
}

/// One block of the fixed genesis chain: the KAT transfer, signed by the sequencer (the account
/// KAT key) with fixed randomness.
fn signed_block() -> SignedBlock {
    let header = header();
    let mut rng = FixedEntropy::new(&counting(0x60, 32));
    let sequencer_sig = sign_block_header(&account_secret(), &header, &mut rng).unwrap();
    SignedBlock {
        header,
        txs: vec![kat_signed_transfer()],
        sequencer_sig,
    }
}

fn signed_grant() -> SignedGrant {
    let mut rng = FixedEntropy::new(&counting(0x80, 32));
    sign_grant(&account_secret(), session_grant(), &mut rng).unwrap()
}

fn signed_order() -> SignedOrder {
    let mut rng = FixedEntropy::new(&counting(0xa0, 32));
    sign_order(&session_secret(), order_intents()[0].1.clone(), &mut rng).unwrap()
}

fn recovery_auth() -> TxAuth {
    kat_signed_recovery().auth
}

/// Calls `$f` with the name and value of every golden file of this crate's `proto` types. A
/// macro, because the values have different types.
macro_rules! for_each_golden {
    ($f:ident) => {{
        $f("NetworkKind", &NetworkKind::Testnet);
        $f("LegacyScheme", &LegacyScheme::Bip322Simple);
        $f("LegacyId", &LegacyId::Solana { pubkey: [0; 32] });
        $f::<AssetSpec>("AssetSpec", &ChainParams::devnet().assets[0]);
        $f::<MarketSpec>("MarketSpec", &devnet_market());
        $f::<ChainParams>("ChainParams", &ChainParams::devnet());
        $f::<GenesisConfig>("GenesisConfig", &genesis());
        $f::<Payload>("RegisterPayload", &payload("register"));
        $f::<Payload>("TransferPayload", &payload("transfer"));
        $f::<Payload>("LinkPayload", &payload("link"));
        $f::<Payload>("RecoveryRotatePayload", &payload("recovery_rotate"));
        $f::<Payload>("UnlinkPayload", &payload("unlink"));
        $f::<Payload>("TradingDepositPayload", &payload("trading_deposit"));
        $f::<Payload>("TradingWithdrawPayload", &payload("trading_withdraw"));
        $f::<Payload>("FaucetPayload", &payload("faucet"));
        $f::<Payload>("SettlePayload", &payload("settle"));
        $f::<Fill>("Fill", &fills()[0]);
        $f::<TxBody>("TxBody", &kat_transfer_body());
        $f::<TxAuth>("TxAuth", &recovery_auth());
        $f::<SignedTx>("SignedTx", &kat_signed_transfer());
        $f::<KeyState>("KeyState", &registered_account().keys.unwrap());
        $f::<LinkRecord>("LinkRecord", &link_record());
        $f::<BlockHeader>("BlockHeader", &header());
        $f::<SignedBlock>("SignedBlock", &signed_block());
        $f::<Budget>("Budget", &session_grant().budgets[0]);
        $f::<SessionGrant>("SessionGrant", &session_grant());
        $f::<SignedGrant>("SignedGrant", &signed_grant());
        $f::<SessionOpen>("SessionOpen", &session_open());
        $f::<GrantRevoke>("GrantRevoke", &grant_revokes()[1].1);
        $f::<OrderIntent>("OrderIntent", &order_intents()[0].1);
        $f::<SignedOrder>("SignedOrder", &signed_order());
        $f::<CancelIntent>("CancelIntent", &kat_cancel());
    }};
}

#[test]
fn goldens() {
    fn check<T>(name: &str, value: &T)
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug + nce::Canonical,
    {
        assert!(nce::to_bytes(value).is_ok(), "{name} encodes");
        check_golden(name, value);
    }
    for_each_golden!(check);
}

#[test]
#[ignore = "writes tests/golden/<Type>.json for the proto types when NISCOA_WRITE_VECTORS=1"]
fn write_goldens() {
    fn write<T: Serialize>(name: &str, value: &T) {
        write_golden(name, value);
    }
    for_each_golden!(write);
}

#[test]
fn golden_signatures_verify() {
    let block = signed_block();
    assert!(niscoa_crypto::proto::verify_block_header(
        &block.header,
        &block.sequencer_sig,
        &account_pk()
    ));
    assert!(niscoa_crypto::proto::verify_grant(&signed_grant(), &account_pk()));
    assert!(niscoa_crypto::proto::verify_order(&signed_order(), &session_pk()));
    assert!(niscoa_crypto::proto::verify_tx(
        &kat_signed_transfer(),
        &account_pk()
    ));
}

// ---- the examples of API.md ----------------------------------------------------------------------

/// Reads an example of API.md as `T`, writes it again and compares, then encodes it.
fn example<T>(text: Value) -> T
where
    T: Serialize + DeserializeOwned + nce::Canonical,
{
    let value: T = serde_json::from_value(text.clone()).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(serde_json::to_value(&value).unwrap(), text);
    nce::to_bytes(&value).unwrap_or_else(|e| panic!("{e}: {text}"));
    value
}

const A0: &str = "tnis1qyqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqzmv3ha";
const A1: &str = "tnis1qyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zrq2459";
const A3: &str = "tnis1qyenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxvenxhdmjc2";

/// API 2.4. The `ChainParams` and `MarketSpec` examples are exactly the devnet defaults.
#[test]
fn api_2_4_examples() {
    let spec: AssetSpec = example(json!({ "asset": "NIS", "faucetAmount": "1000" }));
    assert_eq!(spec, ChainParams::devnet().assets[0]);
    let m: MarketSpec =
        example(json!({ "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }));
    assert_eq!(m, devnet_market());
    let p: ChainParams = example(json!({
        "blockIntervalMs": 1000,
        "assets": [
            { "asset": "NIS", "faucetAmount": "1000" },
            { "asset": "USD", "faucetAmount": "10000" }
        ],
        "markets": [
            { "market": "NIS-USD", "priceTick": "0.0001", "qtyStep": "0.01", "minQty": "0.01" }
        ],
        "linkOrigins": ["http://127.0.0.1:8787", "http://localhost:5173", "http://localhost:8787"],
        "linkSunsetHeight": null
    }));
    assert_eq!(p, ChainParams::devnet());
    // The genesis example with its placeholders filled.
    let mut g = serde_json::to_value(genesis()).unwrap();
    g["createdAtMs"] = json!(1_796_472_000_000u64);
    g["salt"] = json!("000102030405060708090a0b0c0d0e0f");
    let parsed: GenesisConfig = example(g);
    assert_eq!(parsed, genesis());
}

/// API 2.5.
#[test]
fn api_2_5_examples() {
    let p: Payload = example(json!({
        "type": "transfer",
        "to": A1,
        "asset": "NIS",
        "amount": "12.5",
        "memo": "lunch"
    }));
    assert_eq!(p.tag(), 3);
    let p: Payload = example(json!({
        "type": "link",
        "scheme": "solana_raw",
        "legacyId": "solana:11111111111111111111111111111111",
        "origin": "http://localhost:8787",
        "nonce": "000102030405060708090a0b0c0d0e0f",
        "issuedAtMs": 1_796_472_000_000u64,
        "expiresAtMs": 1_796_472_600_000u64,
        "legacySig": "ab".repeat(64)
    }));
    assert_eq!(p.tag(), 5);
    let p: Payload =
        example(json!({ "type": "unlink", "legacyId": "solana:11111111111111111111111111111111" }));
    assert_eq!(p.tag(), 9);
    let p: Payload = example(json!({ "type": "trading_deposit", "asset": "USD", "amount": "1000" }));
    assert_eq!(p.tag(), 10);
    let p: Payload = example(json!({ "type": "trading_withdraw", "asset": "USD", "amount": "250" }));
    assert_eq!(p.tag(), 11);
    let p: Payload = example(json!({ "type": "faucet", "to": A0, "asset": "USD", "amount": "10000" }));
    assert_eq!(p.tag(), 32);
    let fill = json!({
        "maker": A3,
        "taker": A0,
        "takerSide": "buy",
        "price": "1.0002",
        "qty": "10",
        "makerOrder": "41",
        "takerOrder": "42"
    });
    let f: Fill = example(fill.clone());
    assert_eq!(nce::to_bytes(&f).unwrap().len(), 99);
    let p: Payload = example(json!({ "type": "settle", "market": "NIS-USD", "fills": [fill] }));
    assert_eq!(p.tag(), 33);
    let b: TxBody = example(json!({
        "version": 1,
        "chainId": "0000000000000000000000000000000000000000000000000000000000000000",
        "account": A0,
        "nonce": 2,
        "validUntilMs": 1_796_472_660_000u64,
        "payload": { "type": "trading_deposit", "asset": "USD", "amount": "1000" }
    }));
    assert_eq!(b.chain_id, Hash32([0; 32]));
    let auth: TxAuth = example(json!({ "type": "composite", "sig": "00".repeat(4691) }));
    assert!(matches!(auth, TxAuth::Composite { .. }));
    let auth: TxAuth =
        example(json!({ "type": "recovery", "recoveryPk": "00".repeat(64), "sig": "00".repeat(29_792) }));
    assert!(matches!(auth, TxAuth::Recovery { .. }));
}

/// API 2.6, 2.7 and 2.8.
#[test]
fn api_2_6_to_2_8_examples() {
    let k: KeyState = example(json!({
        "accountPk": "00".repeat(2624),
        "recoveryCommit": "00".repeat(32),
        "accountGeneration": 0,
        "recoveryGeneration": 0
    }));
    assert_eq!(k.account_generation, 0);
    let l: LinkRecord = example(json!({
        "legacyId": "solana:11111111111111111111111111111111",
        "account": A0,
        "scheme": "solana_raw",
        "origin": "http://localhost:8787",
        "nonce": "000102030405060708090a0b0c0d0e0f",
        "issuedAtMs": 1_796_472_000_000u64,
        "expiresAtMs": 1_796_472_600_000u64,
        "legacySig": "cd".repeat(64),
        "height": 9,
        "timeMs": 1_796_472_050_000u64
    }));
    assert_eq!(l.height, 9);
    let h: BlockHeader = example(json!({
        "version": 1,
        "chainId": "11".repeat(32),
        "height": 7,
        "prev": "22".repeat(32),
        "txRoot": "33".repeat(32),
        "txCount": 1,
        "stateRoot": "44".repeat(32),
        "timeMs": 1_796_472_007_000u64
    }));
    assert_eq!(nce::to_bytes(&h).unwrap().len(), 149);
    let g = serde_json::to_value(session_grant()).unwrap();
    assert_eq!(
        g.as_object().unwrap().keys().cloned().collect::<Vec<_>>(),
        [
            "account",
            "budgets",
            "chainId",
            "expiresAtMs",
            "markets",
            "notBeforeMs",
            "salt",
            "sessionPk",
            "version"
        ]
    );
    let b: Budget = example(json!({ "asset": "USD", "limit": "1000", "perOrderMax": "100" }));
    assert_eq!(b, session_grant().budgets[1]);
    let o: OrderIntent = example(json!({
        "version": 1,
        "chainId": "00".repeat(32),
        "account": A0,
        "grantId": "55".repeat(32),
        "market": "NIS-USD",
        "side": "sell",
        "price": "1.0002",
        "qty": "10",
        "tif": "ioc",
        "postOnly": true,
        "clientId": "66".repeat(16),
        "expiresAtMs": 1_796_472_600_000u64
    }));
    assert!(o.post_only);
    let c: CancelIntent = example(json!({
        "version": 1,
        "chainId": "00".repeat(32),
        "grantId": "33".repeat(32),
        "orderId": "42",
        "issuedAtMs": 1_796_599_000_000u64
    }));
    assert_eq!(c, kat_cancel());
    let r: GrantRevoke = example(json!({
        "version": 1,
        "chainId": "00".repeat(32),
        "account": A0,
        "grantId": null,
        "issuedAtMs": 1_796_599_500_000u64
    }));
    assert_eq!(r.grant_id, None);
    let s: SessionOpen = example(json!({
        "version": 1,
        "chainId": "00".repeat(32),
        "grantId": "33".repeat(32),
        "issuedAtMs": 1_796_599_000_000u64
    }));
    assert_eq!(s.issued_at_ms, 1_796_599_000_000);
}

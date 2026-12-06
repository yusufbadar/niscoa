//! The `proto` objects: the object vectors of PROTOCOL 13 (genesis, chain id, transaction bodies,
//! state leaves, block header, session objects), `Chain::new`, the KAT messages of the primitives
//! slice, the JSON rules of API 1.2 and 1.3, and the round-trip properties of every type.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;

use std::collections::BTreeSet;
use std::fmt::Debug;

use niscoa_crypto::nce::{self, Canonical, NceError};
use niscoa_crypto::proto::{
    AccountState, AssetSpec, BalanceEntry, BlockHeader, Budget, CancelIntent, Chain, ChainParams, Faucet,
    Fill, GenesisConfig, GenesisError, GrantRevoke, KeyState, LegacyId, LegacyScheme, Link, LinkRecord,
    MAX_GRANT_MS, MAX_TX_BYTES, MarketSpec, NetworkKind, OrderIntent, Payload, RecoveryRotate, Register,
    SessionGrant, SessionOpen, Settle, SignedBlock, SignedGrant, SignedOrder, SignedTx, TradingDeposit,
    TradingWithdraw, Transfer, TxAuth, TxBody, Unlink,
};
use niscoa_crypto::{
    AccountPublicKey, AccountSignature, Address, Hash32, RecoveryPublicKey, RecoverySignature,
    SessionPublicKey, SessionSignature, sha3_256,
};
use niscoa_types::wire::MAX_SAFE_INTEGER;
use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side, Tif};
use proptest::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use common::encoding::*;
use common::kat_messages;
use common::{DATE, check_vector, hex, hex_of, load_vector, unhex, write_vector};

fn enc<T: Canonical>(value: &T) -> Vec<u8> {
    nce::to_bytes(value).unwrap()
}

fn json_of<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap()
}

fn vector(name: &str, protocol: &str, cross: &[&str], cases: Vec<Value>) -> Value {
    json!({
        "name": name,
        "protocol": protocol,
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": cross,
        "cases": cases,
    })
}

/// The second implementation of every object vector.
const PY: &str = "tests/crosscheck/encoding.py: a separate NCE encoder in Python 3 (standard library only) \
     encodes each case from its JSON form to the same bytes";

// ---- the object vectors -------------------------------------------------------------------------

fn fixed_chain() -> Chain {
    Chain::new(genesis()).unwrap()
}

fn genesis_vector() -> Value {
    let g = genesis();
    let bytes = enc(&g);
    vector(
        "nce/genesis-config",
        "PROTOCOL 8.1, 8.2 and 13",
        &[
            PY,
            "tests/crosscheck/encoding.py: total length and the offset of every field",
        ],
        vec![json!({ "json": json_of(&g), "nce": hex(&bytes), "length": bytes.len() })],
    )
}

fn chain_id_vector() -> Value {
    vector(
        "chain-id/fixed-genesis",
        "PROTOCOL 7.6, 8.1 and 13",
        &[
            "tests/crosscheck/encoding.py: Python 3 hashlib.sha3_256 of NISCOA-CHAIN-V1 and the bytes of nce/genesis-config",
        ],
        vec![json!({ "genesis": "nce/genesis-config", "chain_id": fixed_chain().chain_id().to_string() })],
    )
}

fn tx_body_vector() -> Value {
    let cases = tx_bodies()
        .into_iter()
        .map(|(name, body)| {
            json!({
                "payload": name,
                "tag": body.payload.tag(),
                "json": json_of(&body),
                "nce": hex(&enc(&body)),
                "txid": body.txid().unwrap().to_string(),
            })
        })
        .collect();
    vector(
        "nce/tx-body",
        "PROTOCOL 7.6, 8.3, 8.4 and 13",
        &[
            PY,
            "tests/crosscheck/encoding.py: Python 3 hashlib.sha3_256 for every txid",
            "tests/crosscheck/encoding.py: Fill is 99 bytes; transfer equals the message of composite/account-kat and recovery_rotate the message of recovery/kat",
        ],
        cases,
    )
}

fn leaf(prefix: u8, bytes: &[u8]) -> Vec<u8> {
    [vec![prefix], bytes.to_vec()].concat()
}

fn account_leaf_vector() -> Value {
    let cases = vec![
        json!({
            "case": "unregistered account with one balance",
            "json": json_of(&unregistered_account()),
            "leaf": hex(&leaf(0x01, &enc(&unregistered_account()))),
        }),
        json!({
            "case": "registered account with NIS and USD; its zero BTC entry is omitted",
            "omitted": "BTC",
            "json": json_of(&registered_account()),
            "leaf": hex(&leaf(0x01, &enc(&registered_account()))),
        }),
    ];
    vector("state/account-leaf", "PROTOCOL 8.6, 8.7 and 13", &[PY], cases)
}

fn link_leaf_vector() -> Value {
    vector(
        "state/link-leaf",
        "PROTOCOL 8.7, 9.5 and 13",
        &[
            PY,
            "tests/crosscheck/encoding.py: segwit v0 decode of the bip122 legacy id",
        ],
        vec![json!({ "json": json_of(&link_record()), "leaf": hex(&leaf(0x02, &enc(&link_record()))) })],
    )
}

fn block_header_vector() -> Value {
    let h = block_header(*fixed_chain().chain_id());
    vector(
        "nce/block-header",
        "PROTOCOL 7.6, 8.8 and 13",
        &[
            PY,
            "tests/crosscheck/encoding.py: Python 3 hashlib.sha3_256 for the block hash",
        ],
        vec![json!({ "json": json_of(&h), "nce": hex(&enc(&h)), "hash": h.hash().unwrap().to_string() })],
    )
}

fn session_grant_vector() -> Value {
    let g = session_grant();
    vector(
        "nce/session-grant",
        "PROTOCOL 7.6, 10.1 and 13",
        &[
            PY,
            "tests/crosscheck/encoding.py: Python 3 hashlib.sha3_256 for the grant_id",
        ],
        vec![
            json!({ "json": json_of(&g), "nce": hex(&enc(&g)), "grant_id": g.grant_id().unwrap().to_string() }),
        ],
    )
}

fn plain_vector<T: Canonical + Serialize>(name: &str, protocol: &str, values: Vec<(&str, T)>) -> Value {
    let cases = values
        .iter()
        .map(|(case, v)| json!({ "case": case, "json": json_of(v), "nce": hex(&enc(v)) }))
        .collect();
    vector(name, protocol, &[PY], cases)
}

fn session_open_vector() -> Value {
    plain_vector(
        "nce/session-open",
        "PROTOCOL 10.2 and 13",
        vec![("open", session_open())],
    )
}

fn grant_revoke_vector() -> Value {
    plain_vector("nce/grant-revoke", "PROTOCOL 10.4 and 13", grant_revokes())
}

fn order_intent_vector() -> Value {
    plain_vector("nce/order-intent", "PROTOCOL 10.5 and 13", order_intents())
}

fn cancel_intent_vector() -> Value {
    let mut v = plain_vector(
        "nce/cancel-intent",
        "PROTOCOL 10.9 and 13",
        vec![("composite/session-kat", kat_cancel())],
    );
    v["cross_checked_with"].as_array_mut().unwrap().push(json!(
        "the message stored in composite/session-kat, built by hand by the primitives slice"
    ));
    v
}

/// Every object vector of this file, by name.
fn object_vectors() -> Vec<(&'static str, Value)> {
    vec![
        ("nce/genesis-config", genesis_vector()),
        ("chain-id/fixed-genesis", chain_id_vector()),
        ("nce/tx-body", tx_body_vector()),
        ("state/account-leaf", account_leaf_vector()),
        ("state/link-leaf", link_leaf_vector()),
        ("nce/block-header", block_header_vector()),
        ("nce/session-grant", session_grant_vector()),
        ("nce/session-open", session_open_vector()),
        ("nce/grant-revoke", grant_revoke_vector()),
        ("nce/order-intent", order_intent_vector()),
        ("nce/cancel-intent", cancel_intent_vector()),
    ]
}

#[test]
fn object_vectors_are_frozen() {
    for (name, v) in object_vectors() {
        check_vector(name, &v);
    }
}

#[test]
#[ignore = "writes the object vectors of tests/proto.rs when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    for (name, v) in object_vectors() {
        write_vector(name, &v);
    }
}

/// Reads each frozen case from its JSON, encodes it, and checks the stored bytes and ids. This is
/// the path a receiver takes (API 1.3).
fn from_json<T: DeserializeOwned + Canonical + PartialEq + Debug>(case: &Value) -> (T, Vec<u8>) {
    let value: T = serde_json::from_value(case["json"].clone()).unwrap();
    let bytes = enc(&value);
    assert_eq!(nce::from_bytes::<T>(&bytes).unwrap(), value);
    (value, bytes)
}

#[test]
fn frozen_objects_decode_from_their_json() {
    let g = &load_vector("nce/genesis-config")["cases"][0];
    let (genesis, bytes) = from_json::<GenesisConfig>(g);
    assert_eq!(hex(&bytes), g["nce"]);
    let chain = Chain::new(genesis).unwrap();
    assert_eq!(chain.chain_id(), &sha3_256(&[b"NISCOA-CHAIN-V1", &bytes]));
    assert_eq!(
        chain.chain_id().to_string(),
        load_vector("chain-id/fixed-genesis")["cases"][0]["chain_id"]
    );

    for c in load_vector("nce/tx-body")["cases"].as_array().unwrap() {
        let (body, bytes) = from_json::<TxBody>(c);
        assert_eq!(hex(&bytes), c["nce"]);
        assert_eq!(body.txid().unwrap(), sha3_256(&[b"NISCOA-TX-V1", &bytes]));
        assert_eq!(body.txid().unwrap().to_string(), c["txid"]);
        assert_eq!(c["json"]["payload"]["type"], c["payload"]);
        assert_eq!(u64::from(body.payload.tag()), c["tag"].as_u64().unwrap());
    }
    for c in load_vector("state/account-leaf")["cases"].as_array().unwrap() {
        let (_, bytes) = from_json::<AccountState>(c);
        assert_eq!(hex(&leaf(0x01, &bytes)), c["leaf"]);
    }
    let c = &load_vector("state/link-leaf")["cases"][0];
    let (_, bytes) = from_json::<LinkRecord>(c);
    assert_eq!(hex(&leaf(0x02, &bytes)), c["leaf"]);
    let c = &load_vector("nce/block-header")["cases"][0];
    let (h, bytes) = from_json::<BlockHeader>(c);
    assert_eq!(bytes.len(), 149);
    assert_eq!(hex(&bytes), c["nce"]);
    assert_eq!(h.hash(), Ok(sha3_256(&[b"NISCOA-BLK-V1", &bytes])));
    assert_eq!(h.hash().unwrap().to_string(), c["hash"]);
    let c = &load_vector("nce/session-grant")["cases"][0];
    let (g, bytes) = from_json::<SessionGrant>(c);
    assert_eq!(hex(&bytes), c["nce"]);
    assert_eq!(g.grant_id().unwrap(), sha3_256(&[b"NISCOA-GRANT-V1", &bytes]));
    assert_eq!(g.grant_id().unwrap().to_string(), c["grant_id"]);
    for c in load_vector("nce/session-open")["cases"].as_array().unwrap() {
        assert_eq!(hex(&from_json::<SessionOpen>(c).1), c["nce"]);
    }
    for c in load_vector("nce/grant-revoke")["cases"].as_array().unwrap() {
        assert_eq!(hex(&from_json::<GrantRevoke>(c).1), c["nce"]);
    }
    for c in load_vector("nce/order-intent")["cases"].as_array().unwrap() {
        assert_eq!(hex(&from_json::<OrderIntent>(c).1), c["nce"]);
    }
    for c in load_vector("nce/cancel-intent")["cases"].as_array().unwrap() {
        assert_eq!(hex(&from_json::<CancelIntent>(c).1), c["nce"]);
    }
}

#[test]
fn account_leaf_omits_the_zero_entry() {
    assert_eq!(
        nce::to_bytes(&registered_account_with_zero_entry()),
        Err(NceError::OutOfRange)
    );
    let with_zero = {
        let s = registered_account_with_zero_entry();
        let mut e = niscoa_crypto::nce::Encoder::new();
        s.address.encode(&mut e).unwrap();
        e.option(&s.keys).unwrap();
        e.u64(s.nonce);
        e.u64(s.recovery_nonce);
        e.u32(3);
        for b in &s.balances {
            b.encode(&mut e).unwrap();
        }
        e.finish()
    };
    assert_eq!(
        nce::from_bytes::<AccountState>(&with_zero),
        Err(NceError::OutOfRange)
    );
}

#[test]
fn fill_is_99_bytes_and_header_149() {
    for f in fills() {
        assert_eq!(enc(&f).len(), 99);
    }
    assert_eq!(enc(&block_header(Hash32([0; 32]))).len(), 149);
}

// ---- the KAT messages of the primitives slice ---------------------------------------------------

#[test]
fn kat_messages_are_the_nce_of_the_objects() {
    assert_eq!(enc(&kat_transfer_body()), kat_messages::transfer_body());
    assert_eq!(enc(&kat_cancel()), kat_messages::cancel_intent());
    assert_eq!(
        enc(&kat_recovery_body()),
        kat_messages::recovery_rotate_body(account_pk().as_bytes())
    );
    let message = |name: &str| hex_of(&load_vector(name)["cases"][0], "message");
    assert_eq!(enc(&kat_transfer_body()), message("composite/account-kat"));
    assert_eq!(enc(&kat_cancel()), message("composite/session-kat"));
    assert_eq!(enc(&kat_recovery_body()), message("recovery/kat"));
}

// ---- Chain::new ---------------------------------------------------------------------------------

#[test]
fn fixed_genesis_is_valid() {
    let chain = fixed_chain();
    assert_eq!(chain.genesis(), &genesis());
    assert_eq!(chain.params(), &ChainParams::devnet());
    assert_eq!(chain.sequencer(), &kat_address());
    assert_eq!(
        chain.chain_id(),
        &sha3_256(&[b"NISCOA-CHAIN-V1", &enc(&genesis())])
    );
}

#[test]
fn chain_new_refuses_every_rule() {
    let refused = |change: &dyn Fn(&mut GenesisConfig)| {
        let mut g = genesis();
        change(&mut g);
        Chain::new(g).err()
    };
    use GenesisError::*;
    assert_eq!(refused(&|g| g.version = 2), Some(UnsupportedVersion));
    assert_eq!(refused(&|g| g.version = 0), Some(UnsupportedVersion));
    assert_eq!(
        refused(&|g| g.network_name = "Niscoa".into()),
        Some(InvalidNetworkName)
    );
    assert_eq!(
        refused(&|g| g.network_name = String::new()),
        Some(InvalidNetworkName)
    );
    assert_eq!(
        refused(&|g| g.network_name = "a".repeat(33)),
        Some(InvalidNetworkName)
    );
    // PROTOCOL 13 key/well-formed: y = p + 3 with sign bit 0.
    let bad_ed = |g: &mut GenesisConfig| {
        let mut pk = g.sequencer_account_pk.as_bytes().to_vec();
        let n = pk.len();
        pk[n - 32] = 0xf0;
        pk[n - 31..n - 1].fill(0xff);
        pk[n - 1] = 0x7f;
        g.sequencer_account_pk = AccountPublicKey::from_bytes(&pk).unwrap();
    };
    assert_eq!(refused(&bad_ed), Some(InvalidKey));
    assert_eq!(refused(&|g| g.sequencer = addr(0x11)), Some(SequencerMismatch));
    assert_eq!(
        refused(&|g| g.sequencer_recovery_commit = Hash32([0; 32])),
        Some(SequencerMismatch)
    );
    assert_eq!(refused(&|g| g.params.block_interval_ms = 0), Some(InvalidParams));
    assert_eq!(refused(&|g| g.params.assets.clear()), Some(InvalidParams));
    assert_eq!(refused(&|g| g.params.assets.reverse()), Some(InvalidParams));
    assert_eq!(refused(&|g| drop(g.params.assets.remove(1))), Some(InvalidParams));
    assert_eq!(
        refused(&|g| g.params.markets[0].min_qty = 1_500_000),
        Some(InvalidParams)
    );
    assert_eq!(
        refused(&|g| g.params.markets[0].qty_step = 0),
        Some(InvalidParams)
    );
    assert_eq!(
        refused(&|g| g.params.markets[0].price_tick = 1),
        Some(InvalidParams)
    );
    assert_eq!(
        refused(&|g| g.params.markets[0].market = market("BTC-USD")),
        Some(InvalidParams)
    );
    assert_eq!(
        refused(&|g| g.params.link_sunset_height = Some(10)),
        Some(InvalidParams)
    );
    assert_eq!(
        refused(&|g| g.params.link_origins.push("http://a/".into())),
        Some(InvalidParams)
    );
    assert_eq!(refused(&|g| g.params.link_origins.reverse()), Some(InvalidParams));
    assert_eq!(
        refused(&|g| g.params.link_origins = (0..9).map(|i| format!("http://h{i}")).collect()),
        Some(InvalidParams)
    );
    // tick * step is computed in 128 bits.
    assert_eq!(
        refused(&|g| {
            g.params.markets[0].price_tick = u64::MAX;
            g.params.markets[0].qty_step = 100_000_000;
            g.params.markets[0].min_qty = 100_000_000;
        }),
        None
    );
    // No market at all is allowed.
    assert_eq!(refused(&|g| g.params.markets.clear()), None);
}

// ---- JSON rules (API 1.2, 1.3) ------------------------------------------------------------------

#[test]
fn json_keys_are_camel_case_and_unknown_keys_are_ignored() {
    let open = session_open();
    let mut j = json_of(&open);
    assert_eq!(
        j.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>(),
        ["chainId", "grantId", "issuedAtMs", "version"]
            .map(String::from)
            .into()
    );
    j["somethingNew"] = json!(1);
    assert_eq!(serde_json::from_value::<SessionOpen>(j.clone()).unwrap(), open);
    let snake = json!({
        "version": 1,
        "chain_id": j["chainId"],
        "grant_id": j["grantId"],
        "issued_at_ms": j["issuedAtMs"],
    });
    assert!(serde_json::from_value::<SessionOpen>(snake).is_err());
}

#[test]
fn missing_optional_keys_read_as_null() {
    let mut j = json_of(&grant_revokes()[0].1);
    assert_eq!(j["grantId"], Value::Null);
    j.as_object_mut().unwrap().remove("grantId");
    assert_eq!(
        serde_json::from_value::<GrantRevoke>(j).unwrap(),
        grant_revokes()[0].1
    );

    let mut j = json_of(&ChainParams::devnet());
    j.as_object_mut().unwrap().remove("linkSunsetHeight");
    assert_eq!(
        serde_json::from_value::<ChainParams>(j).unwrap(),
        ChainParams::devnet()
    );

    let mut j = json_of(&unregistered_account());
    assert_eq!(j["keys"], Value::Null);
    j.as_object_mut().unwrap().remove("keys");
    assert_eq!(
        serde_json::from_value::<AccountState>(j).unwrap(),
        unregistered_account()
    );

    let rotate = json!({ "type": "recovery_rotate", "newAccountPk": hex(account_pk().as_bytes()) });
    assert_eq!(
        serde_json::from_value::<Payload>(rotate).unwrap(),
        Payload::RecoveryRotate(RecoveryRotate {
            new_account_pk: account_pk(),
            new_recovery_commit: None
        })
    );
}

#[test]
fn json_hex_is_lower_case_and_exact() {
    let mut j = json_of(&kat_cancel());
    j["grantId"] = json!("33".repeat(31) + "3A");
    assert!(serde_json::from_value::<CancelIntent>(j.clone()).is_err());
    j["grantId"] = json!("33".repeat(31));
    assert!(serde_json::from_value::<CancelIntent>(j.clone()).is_err());
    j["grantId"] = json!(format!("0x{}", "33".repeat(31)));
    assert!(serde_json::from_value::<CancelIntent>(j).is_err());

    let mut j = json_of(&session_grant());
    j["salt"] = json!("AB".repeat(16));
    assert!(serde_json::from_value::<SessionGrant>(j.clone()).is_err());
    j["salt"] = json!("ab".repeat(17));
    assert!(serde_json::from_value::<SessionGrant>(j).is_err());

    let mut j = json_of(&tx_bodies()[2].1);
    j["payload"]["legacySig"] = json!("aa".repeat(129));
    let body: TxBody = serde_json::from_value(j).unwrap();
    assert_eq!(
        nce::to_bytes(&body),
        Err(NceError::TooLong),
        "JSON is permissive, NCE is the gate"
    );
}

#[test]
fn json_numbers_stop_at_2_pow_53() {
    let mut b = kat_transfer_body();
    b.nonce = MAX_SAFE_INTEGER;
    let j = json_of(&b);
    assert_eq!(j["nonce"], json!(MAX_SAFE_INTEGER));
    assert_eq!(serde_json::from_value::<TxBody>(j.clone()).unwrap(), b);
    b.nonce = MAX_SAFE_INTEGER + 1;
    assert!(
        serde_json::to_value(&b).is_err(),
        "a writer refuses a larger value"
    );
    let mut j = j;
    j["nonce"] = json!(MAX_SAFE_INTEGER + 1);
    assert!(serde_json::from_value::<TxBody>(j.clone()).is_err());
    j["nonce"] = json!(1.5);
    assert!(serde_json::from_value::<TxBody>(j.clone()).is_err());
    j["nonce"] = json!(-1);
    assert!(serde_json::from_value::<TxBody>(j.clone()).is_err());
    j["nonce"] = json!("1");
    assert!(serde_json::from_value::<TxBody>(j).is_err());
}

/// API 1.3: a value NCE cannot encode is read from JSON, then refused by the encoding.
#[test]
fn json_is_permissive_and_nce_is_the_gate() {
    let mut j = json_of(&kat_transfer_body());
    j["version"] = json!(2);
    let body: TxBody = serde_json::from_value(j).unwrap();
    let e = nce::to_bytes(&body).unwrap_err();
    assert_eq!(
        (e, e.reason().as_str()),
        (NceError::UnsupportedVersion, "unsupported_version")
    );

    let mut j = json_of(&order_intents()[0].1);
    j["tif"] = json!("fok");
    let intent: OrderIntent = serde_json::from_value(j).unwrap();
    let e = nce::to_bytes(&intent).unwrap_err();
    assert_eq!((e, e.reason().as_str()), (NceError::InvalidTag, "malformed"));

    let mut j = json_of(&session_grant());
    j["budgets"].as_array_mut().unwrap().reverse();
    let g: SessionGrant = serde_json::from_value(j).unwrap();
    assert_eq!(nce::to_bytes(&g), Err(NceError::NotSorted));
    assert_eq!(g.grant_id(), Err(NceError::NotSorted));

    let mut j = json_of(&order_intents()[0].1);
    j["price"] = json!("0");
    let intent: OrderIntent = serde_json::from_value(j).unwrap();
    assert_eq!(nce::to_bytes(&intent), Err(NceError::OutOfRange));

    let mut j = json_of(&tx_bodies()[1].1);
    j["payload"]["memo"] = json!("m".repeat(257));
    let body: TxBody = serde_json::from_value(j).unwrap();
    assert_eq!(body.txid(), Err(NceError::TooLong));

    let mut j = json_of(&genesis());
    j["networkKind"] = json!("mainnet");
    assert!(serde_json::from_value::<GenesisConfig>(j).is_err());
}

#[test]
fn enums_use_their_api_spelling() {
    assert_eq!(json_of(&NetworkKind::Testnet), json!("testnet"));
    assert_eq!(json_of(&LegacyScheme::Eip191), json!("eip191"));
    assert_eq!(json_of(&LegacyScheme::Bip322Simple), json!("bip322_simple"));
    assert_eq!(json_of(&LegacyScheme::SolanaRaw), json!("solana_raw"));
    let names: Vec<Value> = tx_bodies()
        .iter()
        .map(|(_, b)| json_of(&b.payload)["type"].clone())
        .collect();
    assert_eq!(
        names,
        [
            "register",
            "transfer",
            "link",
            "recovery_rotate",
            "unlink",
            "trading_deposit",
            "trading_withdraw",
            "faucet",
            "settle"
        ]
        .map(|s| json!(s))
    );
    let auth = json_of(&kat_signed_recovery().auth);
    assert_eq!(auth["type"], "recovery");
    assert!(auth.get("recoveryPk").is_some());
    assert_eq!(json_of(&kat_signed_transfer().auth)["type"], "composite");
}

// ---- LegacyId text (PROTOCOL 9.2, API 1.2) ------------------------------------------------------

#[test]
fn legacy_id_normalised_text() {
    let evm = LegacyId::Evm {
        address: unhex("52908400098527886e0f7030069857d2e4169ee7")
            .try_into()
            .unwrap(),
    };
    let btc = LegacyId::BitcoinP2wpkh {
        program: bip173_program(),
    };
    let sol = LegacyId::Solana { pubkey: [0; 32] };
    for (id, text) in [
        (evm, "eip155:0x52908400098527886e0f7030069857d2e4169ee7"),
        (btc, "bip122:bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"),
        (sol, "solana:11111111111111111111111111111111"),
    ] {
        assert_eq!(id.to_string(), text);
        assert_eq!(text.parse::<LegacyId>().unwrap(), id);
        assert_eq!(json_of(&id), json!(text));
        assert_eq!(serde_json::from_value::<LegacyId>(json!(text)).unwrap(), id);
    }
    for bad in [
        "eip155:0x52908400098527886E0F7030069857D2E4169EE7",
        "0x52908400098527886e0f7030069857d2e4169ee7",
        "EIP155:0x52908400098527886e0f7030069857d2e4169ee7",
        "eip155:0x52908400098527886e0f7030069857d2e4169ee",
        " eip155:0x52908400098527886e0f7030069857d2e4169ee7",
        "bip122:BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4",
        "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
        "bip122:tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx",
        "bip122:bc1qrp33g0q5c5txsp9arysrx4k6zdkfs4nce4xj0gdcccefvpysxf3qccfmv3",
        "bip122:bc1pw508d6qejxtdg4y5r3zarvary0c5xw7kw508d6qejxtdg4y5r3zarvary0c5xw7kt5nd6y",
        "solana:1111111111111111111111111111111",
        "solana:111111111111111111111111111111111",
        "solana:0OIl",
        "11111111111111111111111111111111",
        "",
    ] {
        assert!(bad.parse::<LegacyId>().is_err(), "{bad}");
        assert!(serde_json::from_value::<LegacyId>(json!(bad)).is_err(), "{bad}");
    }
}

// ---- properties ---------------------------------------------------------------------------------

fn any_address() -> impl Strategy<Value = Address> {
    any::<[u8; 32]>().prop_map(|c| {
        let mut p = [1u8; 33];
        p[1..].copy_from_slice(&c);
        Address::from_payload(p).unwrap()
    })
}

fn any_hash() -> impl Strategy<Value = Hash32> {
    any::<[u8; 32]>().prop_map(Hash32)
}

/// A time, nonce or height: mostly JSON-safe, sometimes any `u64`.
fn any_time() -> impl Strategy<Value = u64> {
    prop_oneof![4 => 0..=MAX_SAFE_INTEGER, 1 => any::<u64>()]
}

const ASSET_RE: &str = "[A-Z0-9]{1,16}";

fn any_asset() -> impl Strategy<Value = AssetId> {
    ASSET_RE.prop_map(|s| s.parse().unwrap())
}

fn any_market() -> impl Strategy<Value = MarketId> {
    (ASSET_RE, ASSET_RE)
        .prop_filter("parts differ", |(a, b)| a != b)
        .prop_map(|(a, b)| format!("{a}-{b}").parse().unwrap())
}

fn any_price() -> impl Strategy<Value = Price> {
    (1..=i64::MAX).prop_map(Price::from_raw)
}

fn any_qty() -> impl Strategy<Value = Qty> {
    (1..=u64::MAX).prop_map(Qty::from_raw)
}

fn any_amount() -> impl Strategy<Value = Amount> {
    any::<u128>().prop_map(Amount::from_raw)
}

/// Fixed-length bytes: one fill byte and a varied tail, so values stay cheap to generate.
fn key_bytes(len: usize) -> impl Strategy<Value = Vec<u8>> {
    (any::<u8>(), any::<[u8; 32]>()).prop_map(move |(fill, tail)| {
        let mut v = vec![fill; len];
        v[len - 32..].copy_from_slice(&tail);
        v
    })
}

fn any_account_pk() -> impl Strategy<Value = AccountPublicKey> {
    key_bytes(AccountPublicKey::LEN).prop_map(|b| AccountPublicKey::from_bytes(&b).unwrap())
}

fn any_account_sig() -> impl Strategy<Value = AccountSignature> {
    key_bytes(AccountSignature::LEN).prop_map(|b| AccountSignature::from_bytes(&b).unwrap())
}

fn any_session_pk() -> impl Strategy<Value = SessionPublicKey> {
    key_bytes(SessionPublicKey::LEN).prop_map(|b| SessionPublicKey::from_bytes(&b).unwrap())
}

fn any_session_sig() -> impl Strategy<Value = SessionSignature> {
    key_bytes(SessionSignature::LEN).prop_map(|b| SessionSignature::from_bytes(&b).unwrap())
}

fn any_recovery_pk() -> impl Strategy<Value = RecoveryPublicKey> {
    key_bytes(RecoveryPublicKey::LEN).prop_map(|b| RecoveryPublicKey::from_bytes(&b).unwrap())
}

fn any_recovery_sig() -> impl Strategy<Value = RecoverySignature> {
    key_bytes(RecoverySignature::LEN).prop_map(|b| RecoverySignature::from_bytes(&b).unwrap())
}

fn any_scheme() -> impl Strategy<Value = LegacyScheme> {
    prop_oneof![
        Just(LegacyScheme::Eip191),
        Just(LegacyScheme::Bip322Simple),
        Just(LegacyScheme::SolanaRaw)
    ]
}

fn any_legacy_id() -> impl Strategy<Value = LegacyId> {
    prop_oneof![
        any::<[u8; 20]>().prop_map(|address| LegacyId::Evm { address }),
        any::<[u8; 20]>().prop_map(|program| LegacyId::BitcoinP2wpkh { program }),
        any::<[u8; 32]>().prop_map(|pubkey| LegacyId::Solana { pubkey }),
    ]
}

/// `scheme://host`, then `:port` unless the port is absent or the default of the scheme.
fn origin(scheme: &str, host: &str, port: Option<u16>, default: u16) -> String {
    match port.filter(|p| *p != default) {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    }
}

/// Origins of the grammar of PROTOCOL 9.3: https with a DNS name or an IPv4 address, http only on
/// a loopback host, and never the default port.
fn any_origin() -> impl Strategy<Value = String> {
    let label = "[a-z0-9]([a-z0-9-]{0,8}[a-z0-9])?";
    let dns = (prop::collection::vec(label, 0..3), "[a-z][a-z0-9]{0,9}").prop_map(|(mut labels, last)| {
        labels.push(last);
        labels.join(".")
    });
    let ipv4 = any::<[u8; 4]>().prop_map(|[a, b, c, d]| format!("{a}.{b}.{c}.{d}"));
    let loopback = prop_oneof![
        Just("localhost".to_owned()),
        any::<[u8; 3]>().prop_map(|[b, c, d]| format!("127.{b}.{c}.{d}")),
    ];
    let port = proptest::option::of(1u16..=65535);
    prop_oneof![
        (prop_oneof![dns, ipv4], port.clone()).prop_map(|(host, p)| origin("https", &host, p, 443)),
        (loopback, port).prop_map(|(host, p)| origin("http", &host, p, 80)),
    ]
}

fn any_side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Bid), Just(Side::Ask)]
}

fn any_fill() -> impl Strategy<Value = Fill> {
    (
        any_address(),
        any_address(),
        any_side(),
        any_price(),
        any_qty(),
        any::<u64>(),
        any::<u64>(),
    )
        .prop_map(|(maker, taker, taker_side, price, qty, m, t)| Fill {
            maker,
            taker,
            taker_side,
            price,
            qty,
            maker_order: OrderId(m),
            taker_order: OrderId(t),
        })
}

fn any_link() -> impl Strategy<Value = Link> {
    (
        any_scheme(),
        any_legacy_id(),
        any_origin(),
        any::<[u8; 16]>(),
        any_time(),
        any_time(),
        proptest::collection::vec(any::<u8>(), 0..=128),
    )
        .prop_map(
            |(scheme, legacy_id, origin, nonce, issued_at_ms, expires_at_ms, legacy_sig)| Link {
                scheme,
                legacy_id,
                origin,
                nonce,
                issued_at_ms,
                expires_at_ms,
                legacy_sig,
            },
        )
}

fn any_payload() -> impl Strategy<Value = Payload> {
    prop_oneof![
        (any_account_pk(), any_hash()).prop_map(|(account_pk, recovery_commit)| Payload::Register(
            Register {
                account_pk,
                recovery_commit
            }
        )),
        (any_address(), any_asset(), any_amount(), ".{0,60}").prop_map(|(to, asset, amount, memo)| {
            Payload::Transfer(Transfer {
                to,
                asset,
                amount,
                memo,
            })
        }),
        any_link().prop_map(Payload::Link),
        (any_account_pk(), proptest::option::of(any_hash())).prop_map(
            |(new_account_pk, new_recovery_commit)| {
                Payload::RecoveryRotate(RecoveryRotate {
                    new_account_pk,
                    new_recovery_commit,
                })
            }
        ),
        any_legacy_id().prop_map(|legacy_id| Payload::Unlink(Unlink { legacy_id })),
        (any_asset(), any_amount())
            .prop_map(|(asset, amount)| Payload::TradingDeposit(TradingDeposit { asset, amount })),
        (any_asset(), any_amount())
            .prop_map(|(asset, amount)| Payload::TradingWithdraw(TradingWithdraw { asset, amount })),
        (any_address(), any_asset(), any_amount()).prop_map(|(to, asset, amount)| Payload::Faucet(Faucet {
            to,
            asset,
            amount
        })),
        (any_market(), proptest::collection::vec(any_fill(), 0..4))
            .prop_map(|(market, fills)| Payload::Settle(Settle { market, fills })),
    ]
}

fn any_body() -> impl Strategy<Value = TxBody> {
    (any_hash(), any_address(), any_time(), any_time(), any_payload()).prop_map(
        |(chain_id, account, nonce, valid_until_ms, payload)| TxBody {
            version: 1,
            chain_id,
            account,
            nonce,
            valid_until_ms,
            payload,
        },
    )
}

fn any_auth() -> impl Strategy<Value = TxAuth> {
    prop_oneof![
        any_account_sig().prop_map(|sig| TxAuth::Composite { sig }),
        (any_recovery_pk(), any_recovery_sig())
            .prop_map(|(recovery_pk, sig)| TxAuth::Recovery { recovery_pk, sig }),
    ]
}

fn any_signed_tx() -> impl Strategy<Value = SignedTx> {
    (any_body(), any_auth()).prop_map(|(body, auth)| SignedTx { body, auth })
}

fn sorted_assets(range: std::ops::Range<usize>) -> impl Strategy<Value = Vec<AssetId>> {
    proptest::collection::btree_set(ASSET_RE, range)
        .prop_map(|s| s.iter().map(|a| a.parse().unwrap()).collect())
}

fn sorted_markets(range: std::ops::Range<usize>) -> impl Strategy<Value = Vec<MarketId>> {
    proptest::collection::btree_set(any_market().prop_map(|m| m.as_str().to_owned()), range)
        .prop_map(|s| s.iter().map(|m| m.parse().unwrap()).collect())
}

fn any_asset_spec() -> impl Strategy<Value = AssetSpec> {
    (any_asset(), any_amount()).prop_map(|(asset, faucet_amount)| AssetSpec { asset, faucet_amount })
}

fn any_market_spec() -> impl Strategy<Value = MarketSpec> {
    (any_market(), 1..=u64::MAX, 1..=u64::MAX, 1..=u64::MAX).prop_map(
        |(market, price_tick, qty_step, min_qty)| MarketSpec {
            market,
            price_tick,
            qty_step,
            min_qty,
        },
    )
}

fn any_params() -> impl Strategy<Value = ChainParams> {
    (
        1..=u32::MAX,
        sorted_assets(1..5),
        sorted_markets(0..4),
        proptest::collection::btree_set(any_origin(), 0..4),
        any_amount(),
        1..=u64::MAX,
    )
        .prop_map(
            |(block_interval_ms, assets, markets, origins, faucet, tick)| ChainParams {
                block_interval_ms,
                assets: assets
                    .into_iter()
                    .map(|asset| AssetSpec {
                        asset,
                        faucet_amount: faucet,
                    })
                    .collect(),
                markets: markets
                    .into_iter()
                    .map(|market| MarketSpec {
                        market,
                        price_tick: tick,
                        qty_step: 1,
                        min_qty: 1,
                    })
                    .collect(),
                link_origins: origins.into_iter().collect(),
                link_sunset_height: None,
            },
        )
}

fn any_genesis() -> impl Strategy<Value = GenesisConfig> {
    (
        "[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?",
        any_time(),
        any::<[u8; 16]>(),
        any_address(),
        any_account_pk(),
        any_hash(),
        any_params(),
    )
        .prop_map(
            |(network_name, created_at_ms, salt, sequencer, pk, commit, params)| GenesisConfig {
                version: 1,
                network_name,
                network_kind: NetworkKind::Testnet,
                created_at_ms,
                salt,
                sequencer,
                sequencer_account_pk: pk,
                sequencer_recovery_commit: commit,
                params,
            },
        )
}

fn any_key_state() -> impl Strategy<Value = KeyState> {
    (any_account_pk(), any_hash(), any::<u32>(), any::<u32>()).prop_map(
        |(account_pk, recovery_commit, a, r)| KeyState {
            account_pk,
            recovery_commit,
            account_generation: a,
            recovery_generation: r,
        },
    )
}

fn any_balance() -> impl Strategy<Value = BalanceEntry> {
    (any_asset(), any_amount(), any_amount()).prop_map(|(asset, main, trading)| BalanceEntry {
        asset,
        main,
        trading,
    })
}

fn any_account_state() -> impl Strategy<Value = AccountState> {
    (
        any_address(),
        proptest::option::of(any_key_state()),
        any_time(),
        any_time(),
        proptest::collection::btree_map(ASSET_RE, (any_amount(), any_amount()), 0..5),
    )
        .prop_map(|(address, keys, nonce, recovery_nonce, balances)| AccountState {
            address,
            keys,
            nonce,
            recovery_nonce,
            balances: balances
                .into_iter()
                .filter(|(_, (m, t))| !(m.is_zero() && t.is_zero()))
                .map(|(a, (main, trading))| BalanceEntry {
                    asset: a.parse().unwrap(),
                    main,
                    trading,
                })
                .collect(),
        })
}

fn any_link_record() -> impl Strategy<Value = LinkRecord> {
    (any_link(), any_address(), any_time(), any_time()).prop_map(|(l, account, height, time_ms)| LinkRecord {
        legacy_id: l.legacy_id,
        account,
        scheme: l.scheme,
        origin: l.origin,
        nonce: l.nonce,
        issued_at_ms: l.issued_at_ms,
        expires_at_ms: l.expires_at_ms,
        legacy_sig: l.legacy_sig,
        height,
        time_ms,
    })
}

fn any_header() -> impl Strategy<Value = BlockHeader> {
    (
        any_hash(),
        any_time(),
        any_hash(),
        any_hash(),
        any::<u32>(),
        any_hash(),
        any_time(),
    )
        .prop_map(
            |(chain_id, height, prev, tx_root, tx_count, state_root, time_ms)| BlockHeader {
                version: 1,
                chain_id,
                height,
                prev,
                tx_root,
                tx_count,
                state_root,
                time_ms,
            },
        )
}

fn any_block() -> impl Strategy<Value = SignedBlock> {
    (
        any_header(),
        proptest::collection::vec(any_signed_tx(), 0..3),
        any_account_sig(),
    )
        .prop_map(|(header, txs, sequencer_sig)| SignedBlock {
            header,
            txs,
            sequencer_sig,
        })
}

fn any_budget() -> impl Strategy<Value = Budget> {
    (any_asset(), 1..=u128::MAX)
        .prop_flat_map(|(asset, limit)| (Just(asset), Just(limit), 1..=limit))
        .prop_map(|(asset, limit, per)| Budget {
            asset,
            limit: Amount::from_raw(limit),
            per_order_max: Amount::from_raw(per),
        })
}

fn any_grant() -> impl Strategy<Value = SessionGrant> {
    (
        any_hash(),
        any_address(),
        any_session_pk(),
        0..=MAX_SAFE_INTEGER - MAX_GRANT_MS,
        1..=MAX_GRANT_MS,
        any::<[u8; 16]>(),
        sorted_markets(1..4),
        proptest::collection::btree_map(ASSET_RE, any_budget(), 1..4),
    )
        .prop_map(
            |(chain_id, account, session_pk, not_before_ms, span, salt, markets, budgets)| SessionGrant {
                version: 1,
                chain_id,
                account,
                session_pk,
                not_before_ms,
                expires_at_ms: not_before_ms + span,
                salt,
                markets,
                budgets: budgets
                    .into_iter()
                    .map(|(a, b)| Budget {
                        asset: a.parse().unwrap(),
                        ..b
                    })
                    .collect(),
            },
        )
}

fn any_open() -> impl Strategy<Value = SessionOpen> {
    (any_hash(), any_hash(), any_time()).prop_map(|(chain_id, grant_id, issued_at_ms)| SessionOpen {
        version: 1,
        chain_id,
        grant_id,
        issued_at_ms,
    })
}

fn any_revoke() -> impl Strategy<Value = GrantRevoke> {
    (
        any_hash(),
        any_address(),
        proptest::option::of(any_hash()),
        any_time(),
    )
        .prop_map(|(chain_id, account, grant_id, issued_at_ms)| GrantRevoke {
            version: 1,
            chain_id,
            account,
            grant_id,
            issued_at_ms,
        })
}

fn any_intent() -> impl Strategy<Value = OrderIntent> {
    (
        (any_hash(), any_address(), any_hash(), any_market()),
        (
            any_side(),
            any_price(),
            any_qty(),
            prop_oneof![Just(Tif::Gtc), Just(Tif::Ioc)],
        ),
        (any::<bool>(), any::<[u8; 16]>(), any_time()),
    )
        .prop_map(
            |(
                (chain_id, account, grant_id, market),
                (side, price, qty, tif),
                (post_only, client_id, expires_at_ms),
            )| {
                OrderIntent {
                    version: 1,
                    chain_id,
                    account,
                    grant_id,
                    market,
                    side,
                    price,
                    qty,
                    tif,
                    post_only,
                    client_id,
                    expires_at_ms,
                }
            },
        )
}

fn any_cancel() -> impl Strategy<Value = CancelIntent> {
    (any_hash(), any_hash(), any::<u64>(), any_time()).prop_map(|(chain_id, grant_id, o, issued_at_ms)| {
        CancelIntent {
            version: 1,
            chain_id,
            grant_id,
            order_id: OrderId(o),
            issued_at_ms,
        }
    })
}

/// Mutations of an encoding: replace one byte, drop the last byte, or add one.
fn mutations() -> impl Strategy<Value = (usize, u8, u8)> {
    (any::<usize>(), any::<u8>(), 0u8..3)
}

fn mutate(bytes: &[u8], (at, byte, kind): (usize, u8, u8)) -> Vec<u8> {
    let mut m = bytes.to_vec();
    if m.is_empty() {
        return vec![byte];
    }
    let i = at % m.len();
    match kind {
        0 => m[i] = byte,
        1 => {
            m.pop();
        }
        _ => m.insert(i, byte),
    }
    m
}

/// Decode of encode is the identity. Encode of any accepted mutation gives the mutated bytes back.
/// JSON round trips whenever the writer accepts the value.
fn check<T>(value: &T, mutation: (usize, u8, u8)) -> Result<(), TestCaseError>
where
    T: Canonical + PartialEq + Debug + Clone + Serialize + DeserializeOwned,
{
    let bytes = nce::to_bytes(value).unwrap();
    prop_assert_eq!(&nce::from_bytes::<T>(&bytes).unwrap(), value);
    let m = mutate(&bytes, mutation);
    if let Ok(v) = nce::from_bytes::<T>(&m) {
        prop_assert_eq!(
            nce::to_bytes(&v).unwrap(),
            m,
            "an accepted input re-encodes to itself"
        );
    }
    if let Ok(j) = serde_json::to_value(value) {
        prop_assert_eq!(&serde_json::from_value::<T>(j).unwrap(), value);
    }
    Ok(())
}

macro_rules! round_trip {
    ($($name:ident: $strategy:expr;)*) => {
        proptest! {
            #![proptest_config(ProptestConfig::with_cases(64))]
            $(
                #[test]
                fn $name(value in $strategy, mutation in mutations()) {
                    check(&value, mutation)?;
                }
            )*
        }
    };
}

round_trip! {
    round_trip_genesis: any_genesis();
    round_trip_params: any_params();
    round_trip_asset_spec: any_asset_spec();
    round_trip_market_spec: any_market_spec();
    round_trip_body: any_body();
    round_trip_payload: any_payload();
    round_trip_fill: any_fill();
    round_trip_auth: any_auth();
    round_trip_signed_tx: any_signed_tx();
    round_trip_legacy_id: any_legacy_id();
    round_trip_scheme: any_scheme();
    round_trip_link_record: any_link_record();
    round_trip_account_state: any_account_state();
    round_trip_key_state: any_key_state();
    round_trip_balance: any_balance();
    round_trip_header: any_header();
    round_trip_block: any_block();
    round_trip_grant: any_grant();
    round_trip_budget: any_budget();
    round_trip_open: any_open();
    round_trip_revoke: any_revoke();
    round_trip_intent: any_intent();
    round_trip_cancel: any_cancel();
    round_trip_signed_grant: (any_grant(), any_account_sig()).prop_map(|(grant, sig)| SignedGrant { grant, sig });
    round_trip_signed_order: (any_intent(), any_session_sig()).prop_map(|(intent, sig)| SignedOrder { intent, sig });
    round_trip_network_kind: Just(NetworkKind::Testnet);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Every generated body has a txid, and `SignedTx` refuses only what is above `MAX_TX_BYTES`.
    #[test]
    fn ids_and_tx_size(tx in any_signed_tx()) {
        let bytes = enc(&tx);
        prop_assert!(bytes.len() <= MAX_TX_BYTES);
        prop_assert_eq!(tx.body.txid().unwrap(), sha3_256(&[b"NISCOA-TX-V1", &enc(&tx.body)]));
    }

    /// Sorting rules hold on the encode path too: a list in any other order is refused.
    #[test]
    fn unsorted_lists_do_not_encode(g in any_grant()) {
        let mut swapped = g.clone();
        swapped.markets.reverse();
        if g.markets.len() > 1 {
            prop_assert_eq!(nce::to_bytes(&swapped), Err(NceError::NotSorted));
        }
        let mut dup = g.clone();
        dup.budgets.push(g.budgets[0].clone());
        prop_assert_eq!(nce::to_bytes(&dup), Err(NceError::NotSorted));
    }
}

/// The largest `SignedBlock` that the fixtures can build stays below the limit, and the limit is
/// checked on both paths.
#[test]
fn block_size_limit_is_enforced_on_both_paths() {
    let mut settle = kat_signed_recovery();
    settle.body.payload = Payload::Settle(Settle {
        market: market("NIS-USD"),
        fills: vec![fills()[0].clone(); 350],
    });
    let one = enc(&settle).len();
    assert!(one <= MAX_TX_BYTES, "{one}");
    let block = |n: usize| SignedBlock {
        header: block_header(Hash32([0; 32])),
        txs: vec![settle.clone(); n],
        sequencer_sig: account_kat_sig(),
    };
    let fits = (4_194_304 - 149 - 4 - 4691) / one;
    let ok = enc(&block(fits));
    assert_eq!(nce::from_bytes::<SignedBlock>(&ok).unwrap().txs.len(), fits);
    assert_eq!(nce::to_bytes(&block(fits + 1)), Err(NceError::TooLong));
    // The same bytes, built by hand, are refused by the decoder.
    let mut over = ok[..149].to_vec();
    over.extend_from_slice(&u32::try_from(fits + 1).unwrap().to_be_bytes());
    for _ in 0..=fits {
        over.extend_from_slice(&enc(&settle));
    }
    over.extend_from_slice(account_kat_sig().as_bytes());
    assert_eq!(nce::from_bytes::<SignedBlock>(&over), Err(NceError::TooLong));
}

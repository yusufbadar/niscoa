//! NCE of the `niscoa-types` types and the decoding rules of PROTOCOL 7.4 through every `proto`
//! type: the vectors `nce/primitives` and `nce/reject` (PROTOCOL 13), the limits of PROTOCOL 7.5 on
//! short inputs, and decoders that never panic.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod common;

use niscoa_crypto::Hash32;
use niscoa_crypto::nce::{self, Canonical, Encoder, NceError};
use niscoa_crypto::proto::{
    AssetSpec, GrantRevoke, LegacyId, LegacyScheme, MAX_TX_BYTES, NetworkKind, Payload, TradingDeposit,
};
use niscoa_types::{Amount, AssetId, MarketId, OrderId, Price, Qty, Side, Tif};
use proptest::prelude::*;
use serde_json::{Value, json};

use common::encoding::{
    TYPE_NAMES, addr, decode_as, grant_revokes, kat_transfer_body, order_intents, session_pk,
};
use common::{DATE, check_vector, hex, unhex, write_vector};

fn enc<T: Canonical>(value: &T) -> Vec<u8> {
    nce::to_bytes(value).unwrap()
}

// ---- nce/primitives -----------------------------------------------------------------------------

/// One case: the type of PROTOCOL 7.1 or 7.2, the value (API JSON where the type has one, the
/// decimal digits for a plain integer), the NCE bytes the crate writes, and the bytes written by
/// hand from the tables of PROTOCOL 7.
struct Primitive {
    ty: &'static str,
    value: Value,
    nce: Vec<u8>,
    by_hand: &'static str,
}

fn raw_case(
    ty: &'static str,
    value: Value,
    write: impl FnOnce(&mut Encoder),
    by_hand: &'static str,
) -> Primitive {
    let mut e = Encoder::new();
    write(&mut e);
    Primitive {
        ty,
        value,
        nce: e.finish(),
        by_hand,
    }
}

fn typed_case<T: Canonical + serde::Serialize>(
    ty: &'static str,
    value: &T,
    by_hand: &'static str,
) -> Primitive {
    Primitive {
        ty,
        value: serde_json::to_value(value).unwrap(),
        nce: enc(value),
        by_hand,
    }
}

fn primitives() -> Vec<Primitive> {
    let nis: AssetId = "NIS".parse().unwrap();
    vec![
        raw_case("u8", json!("42"), |e| e.u8(42), "2a"),
        raw_case("u16", json!("4660"), |e| e.u16(0x1234), "1234"),
        raw_case("u32", json!("1000"), |e| e.u32(1_000), "000003e8"),
        raw_case(
            "u64",
            json!("1796472000000"),
            |e| e.u64(1_796_472_000_000),
            "000001a246134e00",
        ),
        raw_case(
            "u64",
            json!("18446744073709551615"),
            |e| e.u64(u64::MAX),
            "ffffffffffffffff",
        ),
        raw_case(
            "u128",
            json!("100000000"),
            |e| e.u128(100_000_000),
            "00000000000000000000000005f5e100",
        ),
        raw_case("bool", json!(false), |e| e.bool(false), "00"),
        raw_case("bool", json!(true), |e| e.bool(true), "01"),
        raw_case(
            "[4]",
            json!("deadbeef"),
            |e| e.raw(&[0xde, 0xad, 0xbe, 0xef]),
            "deadbeef",
        ),
        raw_case(
            "bytes(128)",
            json!(""),
            |e| e.bytes(&[], 128).unwrap(),
            "00000000",
        ),
        raw_case(
            "bytes(128)",
            json!("010203"),
            |e| e.bytes(&[1, 2, 3], 128).unwrap(),
            "00000003010203",
        ),
        raw_case(
            "string(256)",
            json!(""),
            |e| e.string("", 256).unwrap(),
            "00000000",
        ),
        raw_case(
            "string(256)",
            json!("kat"),
            |e| e.string("kat", 256).unwrap(),
            "000000036b6174",
        ),
        raw_case(
            "string(256)",
            json!("é"),
            |e| e.string("é", 256).unwrap(),
            "00000002c3a9",
        ),
        raw_case(
            "option<u64>",
            Value::Null,
            |e| e.option::<u64>(&None).unwrap(),
            "00",
        ),
        raw_case(
            "option<u64>",
            json!("7"),
            |e| e.option(&Some(7u64)).unwrap(),
            "010000000000000007",
        ),
        raw_case(
            "list<u64>(4)",
            json!(["1", "2"]),
            |e| e.list(&[1u64, 2], 4).unwrap(),
            "0000000200000000000000010000000000000002",
        ),
        raw_case(
            "list<u64>(4)",
            json!([]),
            |e| e.list::<u64>(&[], 4).unwrap(),
            "00000000",
        ),
        typed_case(
            "struct AssetSpec",
            &AssetSpec {
                asset: nis.clone(),
                faucet_amount: Amount::from_raw(100_000_000_000),
            },
            "034e49530000000000000000000000174876e800",
        ),
        typed_case(
            "enum Payload",
            &Payload::TradingDeposit(TradingDeposit {
                asset: "USD".parse().unwrap(),
                amount: Amount::from_raw(100_000_000_000),
            }),
            "0a035553440000000000000000000000174876e800",
        ),
        typed_case("Side", &Side::Bid, "01"),
        typed_case("Side", &Side::Ask, "02"),
        typed_case("Tif", &Tif::Gtc, "01"),
        typed_case("Tif", &Tif::Ioc, "02"),
        typed_case("NetworkKind", &NetworkKind::Testnet, "02"),
        typed_case("LegacyScheme", &LegacyScheme::Eip191, "01"),
        typed_case("LegacyScheme", &LegacyScheme::Bip322Simple, "02"),
        typed_case("LegacyScheme", &LegacyScheme::SolanaRaw, "04"),
        typed_case(
            "LegacyId",
            &LegacyId::Evm { address: [0xab; 20] },
            "01abababababababababababababababababababab",
        ),
        typed_case(
            "LegacyId",
            &LegacyId::BitcoinP2wpkh { program: [0xcd; 20] },
            "02cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
        ),
        typed_case(
            "LegacyId",
            &LegacyId::Solana { pubkey: [0; 32] },
            "030000000000000000000000000000000000000000000000000000000000000000",
        ),
        typed_case(
            "Address",
            &addr(0x11),
            "011111111111111111111111111111111111111111111111111111111111111111",
        ),
        typed_case("AssetId", &nis, "034e4953"),
        typed_case("AssetId", &"A".parse::<AssetId>().unwrap(), "0141"),
        typed_case(
            "AssetId",
            &"ABCDEFGHIJKLMNOP".parse::<AssetId>().unwrap(),
            "104142434445464748494a4b4c4d4e4f50",
        ),
        typed_case(
            "MarketId",
            &"NIS-USD".parse::<MarketId>().unwrap(),
            "074e49532d555344",
        ),
        typed_case("MarketId", &"A-B".parse::<MarketId>().unwrap(), "03412d42"),
        typed_case("price", &Price::from_raw(1), "0000000000000001"),
        typed_case("price", &Price::from_raw(i64::MAX), "7fffffffffffffff"),
        typed_case("quantity", &Qty::from_raw(1), "0000000000000001"),
        typed_case("quantity", &Qty::from_raw(u64::MAX), "ffffffffffffffff"),
        typed_case("amount", &Amount::ZERO, "00000000000000000000000000000000"),
        typed_case(
            "amount",
            &Amount::from_raw(u128::MAX),
            "ffffffffffffffffffffffffffffffff",
        ),
        typed_case("OrderId", &OrderId(42), "000000000000002a"),
        raw_case(
            "time",
            json!(1_796_472_000_000u64),
            |e| e.u64(1_796_472_000_000),
            "000001a246134e00",
        ),
        typed_case(
            "hash",
            &Hash32([0x5a; 32]),
            "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a",
        ),
    ]
}

fn primitives_vector() -> Value {
    let cases: Vec<Value> = primitives()
        .iter()
        .map(|p| json!({ "type": p.ty, "value": p.value, "nce": hex(&p.nce) }))
        .collect();
    json!({
        "name": "nce/primitives",
        "protocol": "PROTOCOL 7.1, 7.2, 7.3 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "expected bytes written by hand from the tables of PROTOCOL 7 (tests/nce.rs)",
            "tests/crosscheck/encoding.py: a separate NCE encoder in Python 3 (int.to_bytes, its own bech32m, segwit and base58 decoders, decimal strings) encodes every case from its value to the same bytes",
        ],
        "cases": cases,
    })
}

#[test]
fn primitives_match_the_tables_of_protocol_7() {
    for p in primitives() {
        assert_eq!(hex(&p.nce), p.by_hand, "{} {}", p.ty, p.value);
    }
}

#[test]
fn primitives_vector_is_frozen() {
    check_vector("nce/primitives", &primitives_vector());
}

#[test]
fn typed_primitives_decode() {
    assert_eq!(
        nce::from_bytes::<Price>(&unhex("7fffffffffffffff")),
        Ok(Price::from_raw(i64::MAX))
    );
    assert_eq!(
        nce::from_bytes::<Qty>(&unhex("ffffffffffffffff")),
        Ok(Qty::from_raw(u64::MAX))
    );
    assert_eq!(
        nce::from_bytes::<AssetId>(&unhex("034e4953")),
        Ok("NIS".parse().unwrap())
    );
    assert_eq!(
        nce::from_bytes::<MarketId>(&unhex("03412d42")),
        Ok("A-B".parse().unwrap())
    );
    assert_eq!(nce::from_bytes::<Side>(&[1]), Ok(Side::Bid));
    assert_eq!(nce::from_bytes::<Tif>(&[2]), Ok(Tif::Ioc));
    assert_eq!(
        nce::from_bytes::<OrderId>(&unhex("000000000000002a")),
        Ok(OrderId(42))
    );
}

/// ARCHITECTURE 3.2, "Canonical for niscoa-types": what each type refuses on both paths.
#[test]
fn niscoa_types_refusals() {
    assert_eq!(nce::to_bytes(&Tif::Fok), Err(NceError::InvalidTag));
    assert_eq!(nce::from_bytes::<Tif>(&[3]), Err(NceError::InvalidTag));
    for raw in [0, -1, i64::MIN] {
        assert_eq!(
            nce::to_bytes(&Price::from_raw(raw)),
            Err(NceError::OutOfRange),
            "{raw}"
        );
    }
    assert_eq!(nce::to_bytes(&Qty::from_raw(0)), Err(NceError::OutOfRange));
    assert!(nce::to_bytes(&Amount::ZERO).is_ok());
    assert!(nce::to_bytes(&OrderId(0)).is_ok());
}

// ---- nce/reject ---------------------------------------------------------------------------------

/// Byte helpers that write any value, valid or not.
fn u32be(n: u32) -> Vec<u8> {
    n.to_be_bytes().to_vec()
}

fn u64be(n: u64) -> Vec<u8> {
    n.to_be_bytes().to_vec()
}

fn u128be(n: u128) -> Vec<u8> {
    n.to_be_bytes().to_vec()
}

/// `u8` length, then the bytes: the form of `AssetId` and `MarketId`.
fn short(text: &[u8]) -> Vec<u8> {
    [vec![u8::try_from(text.len()).unwrap()], text.to_vec()].concat()
}

/// `u32` length, then the bytes: the form of `bytes(max)` and `string(max)`.
fn long(text: &[u8]) -> Vec<u8> {
    [u32be(u32::try_from(text.len()).unwrap()), text.to_vec()].concat()
}

fn asset_spec(asset: &str, faucet: u128) -> Vec<u8> {
    [short(asset.as_bytes()), u128be(faucet)].concat()
}

fn market_spec(market: &str, tick: u64, step: u64, min: u64) -> Vec<u8> {
    [short(market.as_bytes()), u64be(tick), u64be(step), u64be(min)].concat()
}

fn balance(asset: &str, main: u128, trading: u128) -> Vec<u8> {
    [short(asset.as_bytes()), u128be(main), u128be(trading)].concat()
}

fn budget(asset: &str, limit: u128, per_order: u128) -> Vec<u8> {
    [short(asset.as_bytes()), u128be(limit), u128be(per_order)].concat()
}

/// `ChainParams` up to the end of `assets`: interval 1 000 and one asset, `NIS`.
fn params_head() -> Vec<u8> {
    [u32be(1_000), u32be(1), asset_spec("NIS", 0)].concat()
}

/// `ChainParams` up to the end of `markets` (none).
fn params_to_markets() -> Vec<u8> {
    [params_head(), u32be(0)].concat()
}

/// `Payload::Transfer` up to its memo.
fn transfer_head() -> Vec<u8> {
    [vec![3], enc(&addr(0x11)), short(b"NIS"), u128be(1)].concat()
}

/// `Payload::Link` up to its origin.
fn link_head() -> Vec<u8> {
    [vec![5, 4, 3], vec![0; 32]].concat()
}

/// `SessionGrant` with the given times, markets and budgets.
fn grant(not_before: u64, expires: u64, markets: &[Vec<u8>], budgets: &[Vec<u8>]) -> Vec<u8> {
    let count = |n: usize| u32be(u32::try_from(n).unwrap());
    [
        vec![1],
        vec![0; 32],
        enc(&addr(0x22)),
        session_pk().as_bytes().to_vec(),
        u64be(not_before),
        u64be(expires),
        vec![0; 16],
        count(markets.len()),
        markets.concat(),
        count(budgets.len()),
        budgets.concat(),
    ]
    .concat()
}

/// Offset of the `markets` count in [`grant`]: version, chain id, account, session key, two times,
/// salt.
const GRANT_LISTS: usize = 1 + 32 + 33 + 1984 + 8 + 8 + 16;

/// `AccountState` of an unregistered account with these balance entries.
fn account_state(entries: &[Vec<u8>]) -> Vec<u8> {
    [
        enc(&addr(0x11)),
        vec![0],
        u64be(0),
        u64be(0),
        u32be(u32::try_from(entries.len()).unwrap()),
        entries.concat(),
    ]
    .concat()
}

/// The index of the one byte where `a` and `b` differ.
fn differing_byte(a: &[u8], b: &[u8]) -> usize {
    let diffs: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
    assert_eq!(diffs.len(), 1);
    diffs[0]
}

struct Reject {
    case: &'static str,
    rule: &'static str,
    ty: &'static str,
    nce: Vec<u8>,
    error: NceError,
}

fn reject(case: &'static str, rule: &'static str, ty: &'static str, nce: Vec<u8>, error: NceError) -> Reject {
    Reject {
        case,
        rule,
        ty,
        nce,
        error,
    }
}

const END: &str = "input that ends early, and any bytes left after the object ends";
const TAG: &str = "an unknown or reserved enum tag, and tag 0x00";
const MARKER: &str = "a bool or option marker other than 0x00 or 0x01";
const LENGTH: &str = "a length or count above the stated maximum, checked before any memory is allocated";
const TEXT: &str = "a string that is not well-formed UTF-8, and an AssetId, MarketId, network name or origin that breaks its grammar";
const SORTED: &str = "a list that this document says is sorted and that is not strictly ascending";
const RANGE: &str = "a value outside the range its type or field states";
const VERSION: &str = "a version field whose value is not the one this document states (unsupported_version)";

fn rejects() -> Vec<Reject> {
    use NceError::*;
    let body = enc(&kat_transfer_body());
    let intent = &order_intents()[0].1;
    let mut post_only = intent.clone();
    post_only.post_only = true;
    let post_only_at = differing_byte(&enc(intent), &enc(&post_only));
    let revoke_all: GrantRevoke = grant_revokes()[0].1.clone();
    let mut revoke_marker = enc(&revoke_all);
    revoke_marker[1 + 32 + 33] = 2;
    let mut bool_two = enc(intent);
    bool_two[post_only_at] = 2;
    let nis_usd = short(b"NIS-USD");
    let ok_budget = budget("USD", 10, 5);
    let header = enc(&common::encoding::block_header(Hash32([0; 32])));

    vec![
        // 7.4 bullet 1
        reject(
            "TxBody one byte short",
            END,
            "TxBody",
            body[..body.len() - 1].to_vec(),
            UnexpectedEnd,
        ),
        reject("empty input", END, "Side", vec![], UnexpectedEnd),
        reject(
            "TxBody with a trailing byte",
            END,
            "TxBody",
            [body.clone(), vec![0]].concat(),
            TrailingBytes,
        ),
        reject("Address of 32 bytes", END, "Address", vec![1; 32], UnexpectedEnd),
        // 7.4 bullet 2
        reject("Payload tag 0", TAG, "Payload", vec![0], InvalidTag),
        reject("Payload reserved tag 2", TAG, "Payload", vec![2], InvalidTag),
        reject("Payload reserved tag 4", TAG, "Payload", vec![4], InvalidTag),
        reject("Payload reserved tag 6", TAG, "Payload", vec![6], InvalidTag),
        reject("Payload reserved tag 7", TAG, "Payload", vec![7], InvalidTag),
        reject("Payload unknown tag 12", TAG, "Payload", vec![12], InvalidTag),
        reject("Payload unknown tag 34", TAG, "Payload", vec![34], InvalidTag),
        reject("Payload unknown tag 255", TAG, "Payload", vec![255], InvalidTag),
        reject("TxAuth tag 0", TAG, "TxAuth", vec![0], InvalidTag),
        reject("TxAuth unknown tag 3", TAG, "TxAuth", vec![3], InvalidTag),
        reject("Side tag 0", TAG, "Side", vec![0], InvalidTag),
        reject("Side unknown tag 3", TAG, "Side", vec![3], InvalidTag),
        reject("Tif tag 0", TAG, "Tif", vec![0], InvalidTag),
        reject("Tif reserved tag 3", TAG, "Tif", vec![3], InvalidTag),
        reject("NetworkKind tag 0", TAG, "NetworkKind", vec![0], InvalidTag),
        reject(
            "NetworkKind reserved tag 1 (main network)",
            TAG,
            "NetworkKind",
            vec![1],
            InvalidTag,
        ),
        reject("LegacyScheme tag 0", TAG, "LegacyScheme", vec![0], InvalidTag),
        reject(
            "LegacyScheme reserved tag 3",
            TAG,
            "LegacyScheme",
            vec![3],
            InvalidTag,
        ),
        reject(
            "LegacyScheme reserved tag 5",
            TAG,
            "LegacyScheme",
            vec![5],
            InvalidTag,
        ),
        reject(
            "LegacyId tag 0",
            TAG,
            "LegacyId",
            [vec![0], vec![0; 20]].concat(),
            InvalidTag,
        ),
        reject(
            "LegacyId unknown tag 4",
            TAG,
            "LegacyId",
            [vec![4], vec![0; 32]].concat(),
            InvalidTag,
        ),
        reject(
            "Link with LegacyId tag 4",
            TAG,
            "Payload",
            [vec![5, 4, 4], vec![0; 32]].concat(),
            InvalidTag,
        ),
        // 7.4 bullet 3
        reject("bool 2", MARKER, "bool", vec![2], InvalidMarker),
        reject(
            "OrderIntent post_only 2",
            MARKER,
            "OrderIntent",
            bool_two,
            InvalidMarker,
        ),
        reject(
            "GrantRevoke option marker 2",
            MARKER,
            "GrantRevoke",
            revoke_marker,
            InvalidMarker,
        ),
        reject(
            "RecoveryRotate option marker 2",
            MARKER,
            "Payload",
            [vec![8], vec![0; 2624], vec![2]].concat(),
            InvalidMarker,
        ),
        // 7.4 bullet 4, each on an input that ends right after the length or count
        reject("AssetId length 17", LENGTH, "AssetId", vec![17], TooLong),
        reject("AssetId length 255", LENGTH, "AssetId", vec![255], TooLong),
        reject("MarketId length 34", LENGTH, "MarketId", vec![34], TooLong),
        reject(
            "memo length 257",
            LENGTH,
            "Payload",
            [transfer_head(), u32be(257)].concat(),
            TooLong,
        ),
        reject(
            "memo length 2^32 - 1",
            LENGTH,
            "Payload",
            [transfer_head(), u32be(u32::MAX)].concat(),
            TooLong,
        ),
        reject(
            "legacy_sig length 129",
            LENGTH,
            "Payload",
            [
                link_head(),
                long(b"http://localhost:8787"),
                vec![0; 16],
                u64be(0),
                u64be(0),
                u32be(129),
            ]
            .concat(),
            TooLong,
        ),
        reject(
            "origin length 129",
            LENGTH,
            "Payload",
            [link_head(), u32be(129)].concat(),
            TooLong,
        ),
        reject(
            "Settle fills count 501",
            LENGTH,
            "Payload",
            [vec![33], nis_usd.clone(), u32be(501)].concat(),
            TooLong,
        ),
        reject(
            "Settle fills count 2^32 - 1",
            LENGTH,
            "Payload",
            [vec![33], nis_usd.clone(), u32be(u32::MAX)].concat(),
            TooLong,
        ),
        reject(
            "network_name length 33",
            LENGTH,
            "GenesisConfig",
            [vec![1], u32be(33)].concat(),
            TooLong,
        ),
        reject(
            "ChainParams assets count 33",
            LENGTH,
            "ChainParams",
            [u32be(1_000), u32be(33)].concat(),
            TooLong,
        ),
        reject(
            "ChainParams markets count 65",
            LENGTH,
            "ChainParams",
            [params_head(), u32be(65)].concat(),
            TooLong,
        ),
        reject(
            "ChainParams link_origins count 9",
            LENGTH,
            "ChainParams",
            [params_to_markets(), u32be(9)].concat(),
            TooLong,
        ),
        reject(
            "ChainParams origin length 129",
            LENGTH,
            "ChainParams",
            [params_to_markets(), u32be(1), u32be(129)].concat(),
            TooLong,
        ),
        reject(
            "AccountState balances count 33",
            LENGTH,
            "AccountState",
            [enc(&addr(0x11)), vec![0], u64be(0), u64be(0), u32be(33)].concat(),
            TooLong,
        ),
        reject(
            "SessionGrant markets count 65",
            LENGTH,
            "SessionGrant",
            grant(0, 1, &[], &[])[..GRANT_LISTS]
                .iter()
                .copied()
                .chain(u32be(65))
                .collect(),
            TooLong,
        ),
        reject(
            "SignedBlock tx count 1001",
            LENGTH,
            "SignedBlock",
            [header.clone(), u32be(1_001)].concat(),
            TooLong,
        ),
        // 7.4 bullet 5
        reject(
            "memo not UTF-8 (ff)",
            TEXT,
            "Payload",
            [transfer_head(), long(&[0xff])].concat(),
            InvalidUtf8,
        ),
        reject(
            "memo overlong UTF-8 (c0 80)",
            TEXT,
            "Payload",
            [transfer_head(), long(&[0xc0, 0x80])].concat(),
            InvalidUtf8,
        ),
        reject(
            "memo UTF-16 surrogate (ed a0 80)",
            TEXT,
            "Payload",
            [transfer_head(), long(&[0xed, 0xa0, 0x80])].concat(),
            InvalidUtf8,
        ),
        reject("AssetId length 0", TEXT, "AssetId", vec![0], InvalidText),
        reject("AssetId lower case", TEXT, "AssetId", short(b"nis"), InvalidText),
        reject("AssetId with a dash", TEXT, "AssetId", short(b"N-S"), InvalidText),
        reject("AssetId not UTF-8", TEXT, "AssetId", short(&[0xff]), InvalidUtf8),
        reject(
            "MarketId without a dash",
            TEXT,
            "MarketId",
            short(b"NISUSD"),
            InvalidText,
        ),
        reject(
            "MarketId with two dashes",
            TEXT,
            "MarketId",
            short(b"NIS-USD-X"),
            InvalidText,
        ),
        reject(
            "MarketId with equal parts",
            TEXT,
            "MarketId",
            short(b"NIS-NIS"),
            InvalidText,
        ),
        reject(
            "MarketId with an empty part",
            TEXT,
            "MarketId",
            short(b"-USD"),
            InvalidText,
        ),
        reject(
            "network name with upper case",
            TEXT,
            "GenesisConfig",
            [vec![1], long(b"Niscoa-devnet")].concat(),
            InvalidText,
        ),
        reject(
            "network name starting with a dash",
            TEXT,
            "GenesisConfig",
            [vec![1], long(b"-devnet")].concat(),
            InvalidText,
        ),
        reject(
            "network name ending with a dash",
            TEXT,
            "GenesisConfig",
            [vec![1], long(b"devnet-")].concat(),
            InvalidText,
        ),
        reject(
            "network name empty",
            TEXT,
            "GenesisConfig",
            [vec![1], long(b"")].concat(),
            InvalidText,
        ),
        reject(
            "network name with an underscore",
            TEXT,
            "GenesisConfig",
            [vec![1], long(b"niscoa_devnet")].concat(),
            InvalidText,
        ),
        reject(
            "origin with a trailing slash",
            TEXT,
            "Payload",
            [link_head(), long(b"http://localhost:8787/")].concat(),
            InvalidText,
        ),
        reject(
            "origin with upper case",
            TEXT,
            "Payload",
            [link_head(), long(b"http://Localhost:8787")].concat(),
            InvalidText,
        ),
        reject(
            "origin with another scheme",
            TEXT,
            "Payload",
            [link_head(), long(b"ftp://localhost")].concat(),
            InvalidText,
        ),
        reject(
            "origin port with a leading zero",
            TEXT,
            "Payload",
            [link_head(), long(b"http://localhost:08787")].concat(),
            InvalidText,
        ),
        reject(
            "origin port of 6 digits",
            TEXT,
            "Payload",
            [link_head(), long(b"http://localhost:123456")].concat(),
            InvalidText,
        ),
        reject(
            "origin with a path",
            TEXT,
            "Payload",
            [link_head(), long(b"https://niscoa.test/app")].concat(),
            InvalidText,
        ),
        reject(
            "origin with an empty host",
            TEXT,
            "Payload",
            [link_head(), long(b"http://")].concat(),
            InvalidText,
        ),
        reject(
            "origin http with its default port 80",
            TEXT,
            "Payload",
            [link_head(), long(b"http://localhost:80")].concat(),
            InvalidText,
        ),
        reject(
            "origin https with its default port 443",
            TEXT,
            "Payload",
            [link_head(), long(b"https://example.com:443")].concat(),
            InvalidText,
        ),
        reject(
            "origin port 65536",
            TEXT,
            "Payload",
            [link_head(), long(b"http://localhost:65536")].concat(),
            InvalidText,
        ),
        reject(
            "origin with an empty label",
            TEXT,
            "Payload",
            [link_head(), long(b"https://example..com")].concat(),
            InvalidText,
        ),
        reject(
            "origin label starting with a dash",
            TEXT,
            "Payload",
            [link_head(), long(b"https://-a.example")].concat(),
            InvalidText,
        ),
        reject(
            "origin host with a trailing dot",
            TEXT,
            "Payload",
            [link_head(), long(b"https://example.com.")].concat(),
            InvalidText,
        ),
        reject(
            "origin host 127.1, not a dotted quad",
            TEXT,
            "Payload",
            [link_head(), long(b"https://127.1")].concat(),
            InvalidText,
        ),
        reject(
            "origin with a numeric last label",
            TEXT,
            "Payload",
            [link_head(), long(b"https://example.123")].concat(),
            InvalidText,
        ),
        reject(
            "origin http on a host that is not loopback",
            TEXT,
            "Payload",
            [link_head(), long(b"http://example.com")].concat(),
            InvalidText,
        ),
        reject(
            "ChainParams origin breaks the grammar",
            TEXT,
            "ChainParams",
            [params_to_markets(), u32be(1), long(b"localhost:8787")].concat(),
            InvalidText,
        ),
        // 7.4 bullet 6
        reject(
            "ChainParams assets out of order",
            SORTED,
            "ChainParams",
            [u32be(1_000), u32be(2), asset_spec("USD", 0), asset_spec("NIS", 0)].concat(),
            NotSorted,
        ),
        reject(
            "ChainParams assets duplicated",
            SORTED,
            "ChainParams",
            [u32be(1_000), u32be(2), asset_spec("NIS", 0), asset_spec("NIS", 1)].concat(),
            NotSorted,
        ),
        reject(
            "ChainParams markets out of order",
            SORTED,
            "ChainParams",
            [
                params_head(),
                u32be(2),
                market_spec("NIS-USD", 1, 1, 1),
                market_spec("BTC-USD", 1, 1, 1),
            ]
            .concat(),
            NotSorted,
        ),
        reject(
            "ChainParams link_origins out of order",
            SORTED,
            "ChainParams",
            [
                params_to_markets(),
                u32be(2),
                long(b"http://localhost:8787"),
                long(b"http://127.0.0.1:8787"),
            ]
            .concat(),
            NotSorted,
        ),
        reject(
            "AssetId prefix sorts first (NISX before NIS)",
            SORTED,
            "ChainParams",
            [
                u32be(1_000),
                u32be(2),
                asset_spec("NISX", 0),
                asset_spec("NIS", 0),
            ]
            .concat(),
            NotSorted,
        ),
        reject(
            "SessionGrant markets duplicated",
            SORTED,
            "SessionGrant",
            grant(
                0,
                1,
                &[nis_usd.clone(), nis_usd.clone()],
                std::slice::from_ref(&ok_budget),
            ),
            NotSorted,
        ),
        reject(
            "SessionGrant budgets out of order",
            SORTED,
            "SessionGrant",
            grant(
                0,
                1,
                std::slice::from_ref(&nis_usd),
                &[budget("USD", 1, 1), budget("NIS", 1, 1)],
            ),
            NotSorted,
        ),
        reject(
            "AccountState balances out of order",
            SORTED,
            "AccountState",
            account_state(&[balance("USD", 1, 0), balance("NIS", 1, 0)]),
            NotSorted,
        ),
        // 7.4 bullet 7
        reject("price 0", RANGE, "Price", u64be(0), OutOfRange),
        reject("price 2^63", RANGE, "Price", u64be(1 << 63), OutOfRange),
        reject("price 2^64 - 1", RANGE, "Price", u64be(u64::MAX), OutOfRange),
        reject("quantity 0", RANGE, "Qty", u64be(0), OutOfRange),
        reject(
            "Address suite 2",
            RANGE,
            "Address",
            [vec![2], vec![0; 32]].concat(),
            OutOfRange,
        ),
        reject(
            "Address suite 0",
            RANGE,
            "Address",
            [vec![0], vec![0; 32]].concat(),
            OutOfRange,
        ),
        reject(
            "ChainParams block_interval_ms 0",
            RANGE,
            "ChainParams",
            u32be(0),
            OutOfRange,
        ),
        reject(
            "ChainParams assets empty",
            RANGE,
            "ChainParams",
            [u32be(1_000), u32be(0)].concat(),
            OutOfRange,
        ),
        reject(
            "ChainParams link_sunset_height present",
            RANGE,
            "ChainParams",
            [params_to_markets(), u32be(0), vec![1], u64be(100)].concat(),
            OutOfRange,
        ),
        reject(
            "MarketSpec price_tick 0",
            RANGE,
            "MarketSpec",
            market_spec("NIS-USD", 0, 1, 1),
            OutOfRange,
        ),
        reject(
            "MarketSpec qty_step 0",
            RANGE,
            "MarketSpec",
            market_spec("NIS-USD", 1, 0, 1),
            OutOfRange,
        ),
        reject(
            "MarketSpec min_qty 0",
            RANGE,
            "MarketSpec",
            market_spec("NIS-USD", 1, 1, 0),
            OutOfRange,
        ),
        reject(
            "SessionGrant expires_at_ms equal to not_before_ms",
            RANGE,
            "SessionGrant",
            grant(
                5,
                5,
                std::slice::from_ref(&nis_usd),
                std::slice::from_ref(&ok_budget),
            ),
            OutOfRange,
        ),
        reject(
            "SessionGrant expires_at_ms before not_before_ms",
            RANGE,
            "SessionGrant",
            grant(
                5,
                4,
                std::slice::from_ref(&nis_usd),
                std::slice::from_ref(&ok_budget),
            ),
            OutOfRange,
        ),
        reject(
            "SessionGrant lifetime MAX_GRANT_MS + 1",
            RANGE,
            "SessionGrant",
            grant(
                0,
                86_400_001,
                std::slice::from_ref(&nis_usd),
                std::slice::from_ref(&ok_budget),
            ),
            OutOfRange,
        ),
        reject(
            "SessionGrant markets empty",
            RANGE,
            "SessionGrant",
            grant(0, 1, &[], std::slice::from_ref(&ok_budget)),
            OutOfRange,
        ),
        reject(
            "SessionGrant budgets empty",
            RANGE,
            "SessionGrant",
            grant(0, 1, std::slice::from_ref(&nis_usd), &[]),
            OutOfRange,
        ),
        reject("Budget limit 0", RANGE, "Budget", budget("USD", 0, 0), OutOfRange),
        reject(
            "Budget per_order_max 0",
            RANGE,
            "Budget",
            budget("USD", 10, 0),
            OutOfRange,
        ),
        reject(
            "Budget per_order_max above limit",
            RANGE,
            "Budget",
            budget("USD", 10, 11),
            OutOfRange,
        ),
        reject(
            "AccountState entry with both balances 0",
            RANGE,
            "AccountState",
            account_state(&[balance("NIS", 0, 0)]),
            OutOfRange,
        ),
        // 7.4 version paragraph: checked before the rest, so these inputs end right after it
        reject("TxBody version 0", VERSION, "TxBody", vec![0], UnsupportedVersion),
        reject("TxBody version 2", VERSION, "TxBody", vec![2], UnsupportedVersion),
        reject(
            "TxBody version 2, rest of a valid body",
            VERSION,
            "TxBody",
            [vec![2], body[1..].to_vec()].concat(),
            UnsupportedVersion,
        ),
        reject(
            "SignedTx version 2",
            VERSION,
            "SignedTx",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "v1 SignedBlock holding a v2 SignedTx",
            VERSION,
            "SignedBlock",
            [header.clone(), u32be(1), vec![2], body[1..].to_vec()].concat(),
            UnsupportedVersion,
        ),
        reject(
            "SignedTx of 65537 bytes whose first byte is 2",
            LENGTH,
            "SignedTx",
            [vec![2], vec![0; MAX_TX_BYTES]].concat(),
            TooLong,
        ),
        reject(
            "GenesisConfig version 2",
            VERSION,
            "GenesisConfig",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "BlockHeader version 2",
            VERSION,
            "BlockHeader",
            [vec![2], header[1..].to_vec()].concat(),
            UnsupportedVersion,
        ),
        reject(
            "SignedBlock version 2",
            VERSION,
            "SignedBlock",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "SessionGrant version 2",
            VERSION,
            "SessionGrant",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "SessionOpen version 2",
            VERSION,
            "SessionOpen",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "GrantRevoke version 2",
            VERSION,
            "GrantRevoke",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "OrderIntent version 2",
            VERSION,
            "OrderIntent",
            vec![2],
            UnsupportedVersion,
        ),
        reject(
            "CancelIntent version 2",
            VERSION,
            "CancelIntent",
            vec![2],
            UnsupportedVersion,
        ),
    ]
}

fn reject_vector() -> Value {
    let cases: Vec<Value> = rejects()
        .iter()
        .map(|r| {
            json!({
                "case": r.case,
                "rule": r.rule,
                "type": r.ty,
                "nce": hex(&r.nce),
                "error": format!("{:?}", r.error),
                "reason": r.error.reason().as_str(),
            })
        })
        .collect();
    json!({
        "name": "nce/reject",
        "protocol": "PROTOCOL 7.2, 7.4, 7.5, 8.1, 8.2, 8.6, 10.1 and 13",
        "source": "niscoa-kat",
        "created": DATE,
        "cross_checked_with": [
            "origin cases only: the origin grammar of PROTOCOL 9.3, written in Python from its text \
             (tests/crosscheck/encoding.py), refuses the origin text of each InvalidText case, and each \
             TooLong case declares 129 bytes. The other cases have no second implementation.",
        ],
        "cases": cases,
    })
}

#[test]
fn every_reject_case_is_rejected_with_its_error() {
    for r in rejects() {
        assert_eq!(decode_as(r.ty, &r.nce), Err(r.error), "{}", r.case);
    }
}

#[test]
fn reject_vector_is_frozen() {
    check_vector("nce/reject", &reject_vector());
}

#[test]
fn reject_vector_covers_every_rule() {
    let v = reject_vector();
    for rule in [END, TAG, MARKER, LENGTH, TEXT, SORTED, RANGE, VERSION] {
        assert!(
            v["cases"].as_array().unwrap().iter().any(|c| c["rule"] == rule),
            "{rule}"
        );
    }
    for c in v["cases"].as_array().unwrap() {
        let expected = if c["error"] == "UnsupportedVersion" {
            "unsupported_version"
        } else {
            "malformed"
        };
        assert_eq!(c["reason"], expected);
    }
}

#[test]
#[ignore = "writes tests/vectors/nce.{primitives,reject}.json when NISCOA_WRITE_VECTORS=1"]
fn write_vectors() {
    write_vector("nce/primitives", &primitives_vector());
    write_vector("nce/reject", &reject_vector());
}

// ---- limits on short inputs ---------------------------------------------------------------------

/// Every length and count prefix of the crate, each set to `u32::MAX` and followed by nothing. The
/// decoder refuses each one before it reserves memory: a 4 GiB reservation would abort the test.
#[test]
fn every_maximum_is_checked_before_allocation() {
    let max = u32be(u32::MAX);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("Payload", [transfer_head(), max.clone()].concat()),
        ("Payload", [link_head(), max.clone()].concat()),
        (
            "Payload",
            [
                link_head(),
                long(b"http://localhost:8787"),
                vec![0; 16],
                u64be(0),
                u64be(0),
                max.clone(),
            ]
            .concat(),
        ),
        ("Payload", [vec![33], short(b"NIS-USD"), max.clone()].concat()),
        ("GenesisConfig", [vec![1], max.clone()].concat()),
        ("ChainParams", [u32be(1), max.clone()].concat()),
        ("ChainParams", [params_head(), max.clone()].concat()),
        ("ChainParams", [params_to_markets(), max.clone()].concat()),
        (
            "ChainParams",
            [params_to_markets(), u32be(1), max.clone()].concat(),
        ),
        (
            "AccountState",
            [enc(&addr(0x11)), vec![0], u64be(0), u64be(0), max.clone()].concat(),
        ),
        (
            "SessionGrant",
            grant(0, 1, &[], &[])[..GRANT_LISTS]
                .iter()
                .copied()
                .chain(max.clone())
                .collect(),
        ),
        (
            "SessionGrant",
            grant(0, 1, &[short(b"NIS-USD")], &[])[..GRANT_LISTS + 4 + 8]
                .iter()
                .copied()
                .chain(max.clone())
                .collect(),
        ),
        (
            "SignedBlock",
            [enc(&common::encoding::block_header(Hash32([0; 32]))), max.clone()].concat(),
        ),
        (
            "LinkRecord",
            [vec![3], vec![0; 32], enc(&addr(1)), vec![4], max.clone()].concat(),
        ),
        (
            "LinkRecord",
            [
                vec![3],
                vec![0; 32],
                enc(&addr(1)),
                vec![4],
                long(b"http://localhost:8787"),
                vec![0; 32],
                max.clone(),
            ]
            .concat(),
        ),
    ];
    for (ty, bytes) in cases {
        assert_eq!(
            decode_as(ty, &bytes),
            Err(NceError::TooLong),
            "{ty} {}",
            hex(&bytes[..bytes.len().min(40)])
        );
    }
}

/// A list whose count is allowed but whose input ends early: the decoder does not reserve the
/// count up front beyond what the input can hold.
#[test]
fn allowed_counts_on_short_input_end_early() {
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("Payload", [vec![33], short(b"NIS-USD"), u32be(500)].concat()),
        (
            "SignedBlock",
            [
                enc(&common::encoding::block_header(Hash32([0; 32]))),
                u32be(1_000),
            ]
            .concat(),
        ),
        ("ChainParams", [u32be(1), u32be(32)].concat()),
        ("Payload", [transfer_head(), u32be(256)].concat()),
    ];
    for (ty, bytes) in cases {
        assert_eq!(decode_as(ty, &bytes), Err(NceError::UnexpectedEnd), "{ty}");
    }
}

// ---- decoders never panic -----------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn random_bytes_never_panic(ty in 0..TYPE_NAMES.len(), bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        if let Ok(again) = decode_as(TYPE_NAMES[ty], &bytes) {
            prop_assert_eq!(again, bytes);
        }
    }

    /// Inputs that start like a v1 object, so the decoders get past the version byte.
    #[test]
    fn versioned_random_bytes_never_panic(ty in 0..TYPE_NAMES.len(), bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let input = [vec![1u8], bytes].concat();
        if let Ok(again) = decode_as(TYPE_NAMES[ty], &input) {
            prop_assert_eq!(again, input);
        }
    }
}

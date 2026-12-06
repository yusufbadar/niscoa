//! Wire shapes. JSON (human-readable): numbers and ids are decimal strings, enums are lower-case words.
//! postcard (binary): numbers are their raw integers, enums are their variant index.

use std::collections::BTreeMap;
use std::fmt::Debug;

use niscoa_types::{
    Amount, AssetId, MarketId, Notional, OrderId, OrderKind, Price, Qty, Rounding, Side, Tif, Timeframe,
    TsNanos,
};
use proptest::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
}

fn from_json<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

/// Asserts the exact JSON text of `value` and that it reads back as the same value.
fn assert_json<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: T, want: &str) {
    assert_eq!(json(&value), want);
    assert_eq!(from_json::<T>(want), Ok(value));
}

fn binary<T: Serialize>(value: &T) -> Vec<u8> {
    postcard::to_allocvec(value).unwrap()
}

/// Asserts the exact postcard bytes of `value` and that they read back as the same value.
fn assert_binary<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: T, want: &[u8]) {
    assert_eq!(binary(&value), want, "{value:?}");
    assert_eq!(postcard::from_bytes::<T>(want).unwrap(), value);
}

// ---- JSON ----------------------------------------------------------------------------------------

#[test]
fn numbers_are_decimal_strings_in_json() {
    assert_json(Price::from_raw(150_000_000), r#""1.5""#);
    assert_json(Price::from_raw(-1), r#""-0.00000001""#);
    assert_json(Price::ZERO, r#""0""#);
    assert_json(Qty::from_raw(125_000), r#""0.00125""#);
    assert_json(Notional::from_raw(-250_000_000), r#""-2.5""#);
    assert_json(Amount::from_raw(100_000_000), r#""1""#);
    // Far beyond what a JSON number survives in JavaScript; the string keeps every digit.
    assert_json(Amount::MAX, r#""3402823669209384634633746074317.68211455""#);
    assert_json(Notional::MIN, r#""-1701411834604692317316873037158.84105728""#);
    assert_json(Price::MAX, r#""92233720368.54775807""#);
    assert_json(Qty::MAX, r#""184467440737.09551615""#);
}

#[test]
fn json_input_accepts_any_exact_decimal_spelling() {
    assert_eq!(from_json::<Price>(r#""7e-8""#), Ok(Price::from_raw(7)));
    assert_eq!(from_json::<Qty>(r#""1.50""#), Ok(Qty::from_raw(150_000_000)));
    assert_eq!(
        from_json::<Amount>(r#""1E3""#),
        Ok(Amount::from_raw(100_000_000_000))
    );
}

#[test]
fn json_numbers_are_refused_for_fixed_point_values() {
    // A bare JSON number is ambiguous (raw units or whole units?) and lossy in JavaScript.
    assert!(from_json::<Price>("1.5").is_err());
    assert!(from_json::<Price>("150000000").is_err());
    assert!(from_json::<Qty>("1").is_err());
    assert!(from_json::<Notional>("-1").is_err());
    assert!(from_json::<Amount>("1").is_err());
    assert!(from_json::<Price>("null").is_err());
    assert!(from_json::<Price>("true").is_err());
}

#[test]
fn json_decimal_strings_are_validated() {
    let error = from_json::<Price>(r#""abc""#).unwrap_err();
    assert!(error.contains("not a decimal number"), "{error}");
    let error = from_json::<Price>(r#""0.000000001""#).unwrap_err();
    assert!(error.contains("decimal places"), "{error}");
    let error = from_json::<Price>(r#""1e11""#).unwrap_err();
    assert!(error.contains("out of range"), "{error}");
    let error = from_json::<Qty>(r#""-1""#).unwrap_err();
    assert!(error.contains("negative"), "{error}");
    assert!(from_json::<Amount>(r#""-0.5""#).is_err());
    assert!(from_json::<Notional>(r#""""#).is_err());
    // Surrounding whitespace is not part of a number or an id.
    assert!(from_json::<Price>(r#"" 1.5""#).is_err());
    assert!(from_json::<Qty>(r#""1.5 ""#).is_err());
    assert!(from_json::<OrderId>(r#"" 7""#).is_err());
    assert!(from_json::<TsNanos>(r#""7\n""#).is_err());
}

#[test]
fn ids_and_timestamps_are_decimal_strings_in_json() {
    assert_json(OrderId(250_730_916_188), r#""250730916188""#);
    assert_json(OrderId(u64::MAX), r#""18446744073709551615""#);
    assert_json(TsNanos(1_796_509_872_157_000_000), r#""1796509872157000000""#);
    assert!(
        from_json::<OrderId>("250730916188").is_err(),
        "a bare number is refused"
    );
    assert!(from_json::<OrderId>(r#""007""#).is_err());
    assert!(from_json::<OrderId>(r#""-1""#).is_err());
    assert!(from_json::<TsNanos>("1796509872157000000").is_err());
    assert!(from_json::<TsNanos>(r#""1.5""#).is_err());
}

#[test]
fn enums_are_lower_case_words_in_json() {
    assert_json(Side::Bid, r#""buy""#);
    assert_json(Side::Ask, r#""sell""#);
    assert_json(Tif::Gtc, r#""gtc""#);
    assert_json(Tif::Ioc, r#""ioc""#);
    assert_json(Tif::Fok, r#""fok""#);
    assert_json(Rounding::Down, r#""down""#);
    assert_json(Rounding::Up, r#""up""#);
    assert_json(Rounding::HalfEven, r#""half_even""#);
    for (tf, want) in Timeframe::ALL
        .into_iter()
        .zip(["1m", "5m", "15m", "30m", "1h", "4h", "1d", "1w"])
    {
        assert_json(tf, &format!("\"{want}\""));
    }
    assert!(from_json::<Side>(r#""Bid""#).is_err());
    assert!(from_json::<Side>(r#""BUY""#).is_err());
    assert!(from_json::<Tif>(r#""GTC""#).is_err());
    assert!(from_json::<Timeframe>(r#""1D""#).is_err());
    assert!(from_json::<Timeframe>(r#""3h""#).is_err());
}

#[test]
fn json_words_match_the_text_forms() {
    // One vocabulary: what `Display` prints is what JSON carries.
    for side in [Side::Bid, Side::Ask] {
        assert_eq!(json(&side), format!("\"{side}\""));
    }
    for tif in [Tif::Gtc, Tif::Ioc, Tif::Fok] {
        assert_eq!(json(&tif), format!("\"{tif}\""));
    }
    for tf in Timeframe::ALL {
        assert_eq!(json(&tf), format!("\"{tf}\""));
    }
}

#[test]
fn order_kind_json_shape() {
    assert_json(
        OrderKind::Limit(Price::from_raw(4_378_250_000_000)),
        r#"{"limit":"43782.5"}"#,
    );
    assert_json(OrderKind::Market, r#""market""#);
    assert!(
        from_json::<OrderKind>(r#"{"limit":43782.5}"#).is_err(),
        "the price is a string"
    );
    assert!(
        from_json::<OrderKind>(r#""limit""#).is_err(),
        "a limit order needs its price"
    );
    assert!(from_json::<OrderKind>(r#"{"stop":"1"}"#).is_err());
}

#[test]
fn asset_and_market_ids_are_validated_strings_in_json() {
    assert_json("BTC".parse::<AssetId>().unwrap(), r#""BTC""#);
    assert_json("BTC-USD".parse::<MarketId>().unwrap(), r#""BTC-USD""#);
    let error = from_json::<AssetId>(r#""btc""#).unwrap_err();
    assert!(error.contains("A-Z"), "{error}");
    assert!(from_json::<AssetId>(r#""""#).is_err());
    assert!(from_json::<AssetId>("7").is_err());
    let error = from_json::<MarketId>(r#""BTCUSD""#).unwrap_err();
    assert!(error.contains("BASE-QUOTE"), "{error}");
    assert!(from_json::<MarketId>(r#""BTC-BTC""#).is_err());
}

#[test]
fn types_work_as_json_object_keys() {
    let mut balances: BTreeMap<AssetId, Amount> = BTreeMap::new();
    balances.insert("USD".parse().unwrap(), Amount::from_raw(250_000_000));
    balances.insert("BTC".parse().unwrap(), Amount::from_raw(100_000_000));
    assert_json(balances, r#"{"BTC":"1","USD":"2.5"}"#);

    let mut levels: BTreeMap<Price, Qty> = BTreeMap::new();
    levels.insert(Price::from_raw(4_378_250_000_000), Qty::from_raw(25_000_000));
    levels.insert(Price::from_raw(4_378_200_000_000), Qty::from_raw(100_000_000));
    assert_json(levels, r#"{"43782":"1","43782.5":"0.25"}"#);

    let mut orders: BTreeMap<OrderId, Side> = BTreeMap::new();
    orders.insert(OrderId(7), Side::Ask);
    assert_json(orders, r#"{"7":"sell"}"#);

    let mut markets: BTreeMap<MarketId, Timeframe> = BTreeMap::new();
    markets.insert("BTC-USD".parse().unwrap(), Timeframe::H4);
    assert_json(markets, r#"{"BTC-USD":"4h"}"#);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Order {
    id: OrderId,
    market: MarketId,
    side: Side,
    kind: OrderKind,
    qty: Qty,
    tif: Tif,
    ts: TsNanos,
}

fn sample_order() -> Order {
    Order {
        id: OrderId(7),
        market: "BTC-USD".parse().unwrap(),
        side: Side::Bid,
        kind: OrderKind::Limit(Price::from_raw(4_378_250_000_000)),
        qty: Qty::from_raw(25_000_000),
        tif: Tif::Ioc,
        ts: TsNanos::from_millis(1_796_509_872_157),
    }
}

#[test]
fn a_struct_of_these_types_reads_naturally_in_json() {
    assert_json(
        sample_order(),
        r#"{"id":"7","market":"BTC-USD","side":"buy","kind":{"limit":"43782.5"},"qty":"0.25","tif":"ioc","ts":"1796509872157000000"}"#,
    );
}

// ---- postcard ------------------------------------------------------------------------------------

#[test]
fn numbers_are_raw_integers_in_binary() {
    assert_eq!(binary(&Price::from_raw(-5)), binary(&-5i64));
    assert_eq!(binary(&Price::MIN), binary(&i64::MIN));
    assert_eq!(binary(&Qty::from_raw(300)), binary(&300u64));
    assert_eq!(binary(&Notional::from_raw(-70_000)), binary(&-70_000i128));
    assert_eq!(binary(&Notional::MAX), binary(&i128::MAX));
    assert_eq!(binary(&Amount::MAX), binary(&u128::MAX));
    assert_eq!(binary(&OrderId(300)), binary(&300u64));
    assert_eq!(binary(&TsNanos(u64::MAX)), binary(&u64::MAX));
    // zig-zag varint for signed, plain varint for unsigned
    assert_binary(Price::from_raw(1), &[2]);
    assert_binary(Price::from_raw(-1), &[1]);
    assert_binary(Qty::from_raw(1), &[1]);
    assert_binary(Qty::from_raw(300), &[0xac, 0x02]);
    assert_binary(Notional::from_raw(-1), &[1]);
    assert_binary(Amount::from_raw(1), &[1]);
    assert_binary(OrderId(1), &[1]);
    assert_binary(TsNanos(1), &[1]);
}

#[test]
fn enum_variant_numbers_are_stable_in_binary() {
    // Stored journals and block logs hold these bytes: reordering variants would corrupt old data.
    assert_binary(Side::Bid, &[0]);
    assert_binary(Side::Ask, &[1]);
    assert_binary(Tif::Gtc, &[0]);
    assert_binary(Tif::Ioc, &[1]);
    assert_binary(Tif::Fok, &[2]);
    assert_binary(Rounding::Down, &[0]);
    assert_binary(Rounding::Up, &[1]);
    assert_binary(Rounding::HalfEven, &[2]);
    for (index, tf) in Timeframe::ALL.into_iter().enumerate() {
        assert_binary(tf, &[index as u8]);
    }
    assert_binary(OrderKind::Limit(Price::from_raw(1)), &[0, 2]);
    assert_binary(OrderKind::Market, &[1]);
}

#[test]
fn asset_and_market_ids_are_validated_strings_in_binary() {
    assert_binary("BTC".parse::<AssetId>().unwrap(), &[3, b'B', b'T', b'C']);
    assert_binary(
        "BTC-USD".parse::<MarketId>().unwrap(),
        &[7, b'B', b'T', b'C', b'-', b'U', b'S', b'D'],
    );
    assert!(postcard::from_bytes::<AssetId>(&[3, b'b', b't', b'c']).is_err());
    assert!(postcard::from_bytes::<AssetId>(&[0]).is_err());
    assert!(postcard::from_bytes::<MarketId>(&[6, b'B', b'T', b'C', b'U', b'S', b'D']).is_err());
}

#[test]
fn a_struct_of_these_types_round_trips_in_binary() {
    let order = sample_order();
    let bytes = binary(&order);
    assert_eq!(postcard::from_bytes::<Order>(&bytes).unwrap(), order);
    assert!(
        bytes.len() < json(&order).len() / 3,
        "binary form is compact: {} bytes",
        bytes.len()
    );
}

// ---- properties ----------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn numbers_round_trip_in_both_formats(p in any::<i64>(), q in any::<u64>(), n in any::<i128>(), a in any::<u128>()) {
        let (price, qty, notional, amount) = (Price::from_raw(p), Qty::from_raw(q), Notional::from_raw(n), Amount::from_raw(a));

        prop_assert_eq!(json(&price), format!("\"{price}\""));
        prop_assert_eq!(json(&qty), format!("\"{qty}\""));
        prop_assert_eq!(json(&notional), format!("\"{notional}\""));
        prop_assert_eq!(json(&amount), format!("\"{amount}\""));
        prop_assert_eq!(from_json::<Price>(&json(&price)), Ok(price));
        prop_assert_eq!(from_json::<Qty>(&json(&qty)), Ok(qty));
        prop_assert_eq!(from_json::<Notional>(&json(&notional)), Ok(notional));
        prop_assert_eq!(from_json::<Amount>(&json(&amount)), Ok(amount));

        prop_assert_eq!(postcard::from_bytes::<Price>(&binary(&price)).unwrap(), price);
        prop_assert_eq!(postcard::from_bytes::<Qty>(&binary(&qty)).unwrap(), qty);
        prop_assert_eq!(postcard::from_bytes::<Notional>(&binary(&notional)).unwrap(), notional);
        prop_assert_eq!(postcard::from_bytes::<Amount>(&binary(&amount)).unwrap(), amount);
    }

    #[test]
    fn ids_round_trip_in_both_formats(id in any::<u64>(), ts in any::<u64>(), base in "[A-Z0-9]{1,16}", quote in "[A-Z0-9]{1,16}") {
        prop_assume!(base != quote);
        let asset: AssetId = base.parse().unwrap();
        let market: MarketId = format!("{base}-{quote}").parse().unwrap();

        prop_assert_eq!(json(&OrderId(id)), format!("\"{id}\""));
        prop_assert_eq!(from_json::<OrderId>(&json(&OrderId(id))), Ok(OrderId(id)));
        prop_assert_eq!(from_json::<TsNanos>(&json(&TsNanos(ts))), Ok(TsNanos(ts)));
        prop_assert_eq!(from_json::<AssetId>(&json(&asset)), Ok(asset.clone()));
        prop_assert_eq!(from_json::<MarketId>(&json(&market)), Ok(market.clone()));

        prop_assert_eq!(postcard::from_bytes::<OrderId>(&binary(&OrderId(id))).unwrap(), OrderId(id));
        prop_assert_eq!(postcard::from_bytes::<TsNanos>(&binary(&TsNanos(ts))).unwrap(), TsNanos(ts));
        prop_assert_eq!(postcard::from_bytes::<AssetId>(&binary(&asset)).unwrap(), asset);
        prop_assert_eq!(postcard::from_bytes::<MarketId>(&binary(&market)).unwrap(), market);
    }
}

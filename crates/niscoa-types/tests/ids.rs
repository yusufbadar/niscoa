//! `OrderId`, `TsNanos`, `AssetId`, `MarketId`: construction, validation and text forms.

use std::collections::BTreeMap;

use niscoa_types::{AssetId, AssetIdError, MarketId, MarketIdError, OrderId, ParseU64Error, TsNanos};
use proptest::prelude::*;

// ---- OrderId -------------------------------------------------------------------------------------

#[test]
fn order_id_wraps_a_u64() {
    let id = OrderId(250_730_916_188);
    assert_eq!(id.0, 250_730_916_188);
    assert_eq!(id.to_string(), "250730916188");
    assert_eq!("250730916188".parse::<OrderId>(), Ok(id));
    assert_eq!("0".parse::<OrderId>(), Ok(OrderId(0)));
    assert_eq!("18446744073709551615".parse::<OrderId>(), Ok(OrderId(u64::MAX)));
    assert!(OrderId(1) < OrderId(2));
}

#[test]
fn order_id_text_must_be_canonical_decimal() {
    // One spelling per id, so string equality and id equality agree.
    for text in [
        "",
        "+1",
        "-1",
        "007",
        "00",
        "1.0",
        "1e3",
        "0x10",
        " 1",
        "1 ",
        "18446744073709551616",
        "١",
    ] {
        assert_eq!(text.parse::<OrderId>(), Err(ParseU64Error), "{text:?}");
    }
    assert!(!ParseU64Error.to_string().is_empty());
}

// ---- TsNanos -------------------------------------------------------------------------------------

#[test]
fn ts_nanos_converts_from_and_to_milliseconds() {
    // A Bitfinex frame timestamp.
    let ts = TsNanos::from_millis(1_796_509_872_157);
    assert_eq!(ts, TsNanos(1_796_509_872_157_000_000));
    assert_eq!(ts.0, 1_796_509_872_157_000_000);
    assert_eq!(ts.as_millis(), 1_796_509_872_157);
    assert_eq!(TsNanos::from_millis(0), TsNanos(0));
}

#[test]
fn ts_nanos_as_millis_truncates() {
    assert_eq!(TsNanos(999_999).as_millis(), 0);
    assert_eq!(TsNanos(1_000_000).as_millis(), 1);
    assert_eq!(TsNanos(1_999_999).as_millis(), 1);
    assert_eq!(TsNanos(u64::MAX).as_millis(), 18_446_744_073_709);
}

#[test]
fn ts_nanos_from_millis_saturates_instead_of_wrapping() {
    // u64 nanoseconds run out in the year 2554; later instants pin to the maximum.
    assert_eq!(
        TsNanos::from_millis(18_446_744_073_709),
        TsNanos(18_446_744_073_709_000_000)
    );
    assert_eq!(TsNanos::from_millis(18_446_744_073_710), TsNanos(u64::MAX));
    assert_eq!(TsNanos::from_millis(u64::MAX), TsNanos(u64::MAX));
}

#[test]
fn ts_nanos_text_is_decimal_nanoseconds() {
    let ts = TsNanos(1_796_509_872_157_000_000);
    assert_eq!(ts.to_string(), "1796509872157000000");
    assert_eq!("1796509872157000000".parse::<TsNanos>(), Ok(ts));
    assert_eq!("01".parse::<TsNanos>(), Err(ParseU64Error));
    assert_eq!("".parse::<TsNanos>(), Err(ParseU64Error));
    assert!(TsNanos(1) < TsNanos(2));
}

// ---- AssetId -------------------------------------------------------------------------------------

#[test]
fn asset_id_accepts_one_to_sixteen_upper_alphanumerics() {
    for text in [
        "BTC",
        "USD",
        "A",
        "0",
        "UST",
        "1INCH",
        "TESTUSDT",
        "ABCDEFGHIJKLMNOP",
        "0123456789ABCDEF",
    ] {
        let id: AssetId = text.parse().unwrap_or_else(|e| panic!("{text:?}: {e}"));
        assert_eq!(id.as_str(), text);
        assert_eq!(id.to_string(), text);
        assert_eq!(AssetId::try_from(text), Ok(id.clone()));
        assert_eq!(AssetId::try_from(text.to_string()), Ok(id.clone()));
        assert_eq!(String::from(id), text);
    }
}

#[test]
fn asset_id_rejects_everything_else() {
    let cases: &[(&str, AssetIdError)] = &[
        ("", AssetIdError::Empty),
        ("ABCDEFGHIJKLMNOPQ", AssetIdError::TooLong),
        ("btc", AssetIdError::InvalidChar),
        ("Btc", AssetIdError::InvalidChar),
        ("BT C", AssetIdError::InvalidChar),
        ("BTC ", AssetIdError::InvalidChar),
        ("BTC-USD", AssetIdError::InvalidChar),
        ("BTC:USD", AssetIdError::InvalidChar),
        ("BTC\n", AssetIdError::InvalidChar),
        ("ÉUR", AssetIdError::InvalidChar),
        ("BTC\u{0661}", AssetIdError::InvalidChar),
        // sixteen characters but more than sixteen bytes
        ("ÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉÉ", AssetIdError::InvalidChar),
    ];
    for (text, want) in cases {
        assert_eq!(text.parse::<AssetId>(), Err(*want), "{text:?}");
        assert_eq!(AssetId::try_from(text.to_string()), Err(*want), "{text:?}");
    }
}

#[test]
fn asset_id_works_as_a_map_key_looked_up_by_str() {
    let mut balances: BTreeMap<AssetId, u32> = BTreeMap::new();
    balances.insert("USD".parse().unwrap(), 2);
    balances.insert("BTC".parse().unwrap(), 1);
    assert_eq!(balances.get("BTC"), Some(&1));
    assert_eq!(balances.get("ETH"), None);
    let order: Vec<&str> = balances.keys().map(AssetId::as_str).collect();
    assert_eq!(order, ["BTC", "USD"], "ordered as text");
    let as_ref: &str = balances.keys().next().unwrap().as_ref();
    assert_eq!(as_ref, "BTC");
}

// ---- MarketId ------------------------------------------------------------------------------------

#[test]
fn market_id_is_base_dash_quote() {
    let market: MarketId = "BTC-USD".parse().unwrap();
    assert_eq!(market.base(), "BTC");
    assert_eq!(market.quote(), "USD");
    assert_eq!(market.base_asset(), "BTC".parse::<AssetId>().unwrap());
    assert_eq!(market.quote_asset(), "USD".parse::<AssetId>().unwrap());
    assert_eq!(market.as_str(), "BTC-USD");
    assert_eq!(market.to_string(), "BTC-USD");
    assert_eq!(MarketId::try_from("BTC-USD"), Ok(market.clone()));
    assert_eq!(MarketId::try_from("BTC-USD".to_string()), Ok(market.clone()));
    assert_eq!(String::from(market), "BTC-USD");

    let long: MarketId = "TESTBTC-TESTUSDT".parse().unwrap();
    assert_eq!((long.base(), long.quote()), ("TESTBTC", "TESTUSDT"));
    let doge: MarketId = "DOGE-USD".parse().unwrap();
    assert_eq!((doge.base(), doge.quote()), ("DOGE", "USD"));
}

#[test]
fn market_id_is_built_from_two_assets() {
    let btc: AssetId = "BTC".parse().unwrap();
    let usd: AssetId = "USD".parse().unwrap();
    let market = MarketId::new(&btc, &usd).unwrap();
    assert_eq!(market.as_str(), "BTC-USD");
    assert_eq!(market, "BTC-USD".parse().unwrap());
    assert_eq!(MarketId::new(&btc, &btc), Err(MarketIdError::SameAsset));
}

#[test]
fn market_id_rejects_malformed_text() {
    let cases: &[(&str, MarketIdError)] = &[
        ("", MarketIdError::MissingSeparator),
        ("BTCUSD", MarketIdError::MissingSeparator),
        ("BTC/USD", MarketIdError::MissingSeparator),
        ("tBTCUSD", MarketIdError::MissingSeparator),
        ("-USD", MarketIdError::Base(AssetIdError::Empty)),
        ("BTC-", MarketIdError::Quote(AssetIdError::Empty)),
        ("-", MarketIdError::Base(AssetIdError::Empty)),
        ("btc-USD", MarketIdError::Base(AssetIdError::InvalidChar)),
        ("BTC-usd", MarketIdError::Quote(AssetIdError::InvalidChar)),
        ("BTC -USD", MarketIdError::Base(AssetIdError::InvalidChar)),
        ("BTC-USD-PERP", MarketIdError::Quote(AssetIdError::InvalidChar)),
        ("BTC--USD", MarketIdError::Quote(AssetIdError::InvalidChar)),
        (
            "ABCDEFGHIJKLMNOPQ-USD",
            MarketIdError::Base(AssetIdError::TooLong),
        ),
        (
            "BTC-ABCDEFGHIJKLMNOPQ",
            MarketIdError::Quote(AssetIdError::TooLong),
        ),
        ("BTC-BTC", MarketIdError::SameAsset),
    ];
    for (text, want) in cases {
        assert_eq!(text.parse::<MarketId>(), Err(*want), "{text:?}");
        assert_eq!(MarketId::try_from(text.to_string()), Err(*want), "{text:?}");
    }
}

#[test]
fn market_ids_order_as_text_and_work_as_map_keys() {
    let mut books: BTreeMap<MarketId, u32> = BTreeMap::new();
    books.insert("ETH-USD".parse().unwrap(), 2);
    books.insert("BTC-USD".parse().unwrap(), 1);
    assert_eq!(books.get("BTC-USD"), Some(&1));
    assert_eq!(
        books.keys().map(MarketId::as_str).collect::<Vec<_>>(),
        ["BTC-USD", "ETH-USD"]
    );
}

#[test]
fn id_errors_explain_themselves() {
    let messages = [
        AssetIdError::Empty.to_string(),
        AssetIdError::TooLong.to_string(),
        AssetIdError::InvalidChar.to_string(),
        MarketIdError::MissingSeparator.to_string(),
        MarketIdError::SameAsset.to_string(),
        MarketIdError::Base(AssetIdError::TooLong).to_string(),
        MarketIdError::Quote(AssetIdError::TooLong).to_string(),
    ];
    for (i, message) in messages.iter().enumerate() {
        assert!(!message.is_empty(), "message {i}");
        assert_eq!(
            messages.iter().filter(|m| *m == message).count(),
            1,
            "{message:?} is not unique"
        );
    }
    assert!(
        MarketIdError::Base(AssetIdError::TooLong)
            .to_string()
            .contains("base")
    );
    assert!(
        MarketIdError::Quote(AssetIdError::TooLong)
            .to_string()
            .contains("quote")
    );
    let _: &dyn std::error::Error = &MarketIdError::SameAsset;
    let _: &dyn std::error::Error = &AssetIdError::Empty;
}

// ---- properties ----------------------------------------------------------------------------------

/// The rule from the contract, written independently of the implementation.
fn is_valid_asset(text: &str) -> bool {
    (1..=16).contains(&text.chars().count()) && text.chars().all(|c| matches!(c, 'A'..='Z' | '0'..='9'))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn order_id_text_round_trips(raw in any::<u64>()) {
        let text = OrderId(raw).to_string();
        prop_assert_eq!(&text, &raw.to_string());
        prop_assert_eq!(text.parse::<OrderId>(), Ok(OrderId(raw)));
        prop_assert_eq!(TsNanos(raw).to_string().parse::<TsNanos>(), Ok(TsNanos(raw)));
    }

    #[test]
    fn ts_nanos_millis_round_trip(millis in 0u64..=18_446_744_073_709) {
        prop_assert_eq!(TsNanos::from_millis(millis).as_millis(), millis);
        prop_assert_eq!(u128::from(TsNanos::from_millis(millis).0), u128::from(millis) * 1_000_000);
    }

    #[test]
    fn well_formed_asset_ids_round_trip(text in "[A-Z0-9]{1,16}") {
        let id: AssetId = text.parse().unwrap();
        prop_assert_eq!(id.as_str(), &text);
        prop_assert_eq!(id.to_string().parse::<AssetId>(), Ok(id));
    }

    #[test]
    fn asset_id_validity_matches_the_rule(text in "[A-Za-z0-9 :_-]{0,18}|\\PC{0,18}") {
        prop_assert_eq!(text.parse::<AssetId>().is_ok(), is_valid_asset(&text), "{:?}", text);
    }

    #[test]
    fn market_id_splits_back_into_its_assets(base in "[A-Z0-9]{1,16}", quote in "[A-Z0-9]{1,16}") {
        let text = format!("{base}-{quote}");
        let parsed = text.parse::<MarketId>();
        if base == quote {
            prop_assert_eq!(parsed, Err(MarketIdError::SameAsset));
        } else {
            let market = parsed.unwrap();
            prop_assert_eq!(market.base(), &base);
            prop_assert_eq!(market.quote(), &quote);
            prop_assert_eq!(market.to_string(), text);
            prop_assert_eq!(MarketId::new(&market.base_asset(), &market.quote_asset()), Ok(market));
        }
    }

    #[test]
    fn market_id_validity_matches_the_rule(text in "[A-Z0-9a-z-]{0,12}|[A-Z0-9]{0,17}-[A-Z0-9]{0,17}") {
        let valid = match text.split_once('-') {
            Some((base, quote)) => is_valid_asset(base) && is_valid_asset(quote) && base != quote,
            None => false,
        };
        prop_assert_eq!(text.parse::<MarketId>().is_ok(), valid, "{:?}", text);
    }
}

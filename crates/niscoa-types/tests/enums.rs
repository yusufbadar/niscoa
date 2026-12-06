//! `Side`, `Tif`, `OrderKind`, `Timeframe`: behaviour and text forms (serde shapes are in `serde.rs`).

use niscoa_types::{OrderKind, ParseEnumError, Price, Side, Tif, Timeframe};

#[test]
fn side_opposite_swaps_bid_and_ask() {
    assert_eq!(Side::Bid.opposite(), Side::Ask);
    assert_eq!(Side::Ask.opposite(), Side::Bid);
}

#[test]
fn side_text_is_buy_and_sell() {
    assert_eq!(Side::Bid.to_string(), "buy");
    assert_eq!(Side::Ask.to_string(), "sell");
    assert_eq!(Side::Bid.as_str(), "buy");
    assert_eq!("buy".parse::<Side>(), Ok(Side::Bid));
    assert_eq!("sell".parse::<Side>(), Ok(Side::Ask));
}

#[test]
fn side_rejects_other_spellings() {
    for text in ["", "BUY", "Buy", "bid", "ask", "long", "sell "] {
        let error: ParseEnumError = text.parse::<Side>().unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("buy") && message.contains("sell"),
            "{text:?} -> {message}"
        );
    }
}

#[test]
fn tif_text_round_trips() {
    for (tif, text) in [(Tif::Gtc, "gtc"), (Tif::Ioc, "ioc"), (Tif::Fok, "fok")] {
        assert_eq!(tif.to_string(), text);
        assert_eq!(tif.as_str(), text);
        assert_eq!(text.parse::<Tif>(), Ok(tif));
    }
    let message = "GTC".parse::<Tif>().unwrap_err().to_string();
    assert!(
        message.contains("gtc") && message.contains("ioc") && message.contains("fok"),
        "{message}"
    );
}

#[test]
fn order_kind_carries_the_limit_price() {
    let limit = OrderKind::Limit(Price::from_raw(5));
    assert_eq!(limit.limit_price(), Some(Price::from_raw(5)));
    assert_eq!(OrderKind::Market.limit_price(), None);
    assert_ne!(limit, OrderKind::Limit(Price::from_raw(6)));
    assert_ne!(limit, OrderKind::Market);
}

#[test]
fn timeframe_text_and_duration() {
    let cases: &[(Timeframe, &str, u64)] = &[
        (Timeframe::M1, "1m", 60_000),
        (Timeframe::M5, "5m", 300_000),
        (Timeframe::M15, "15m", 900_000),
        (Timeframe::M30, "30m", 1_800_000),
        (Timeframe::H1, "1h", 3_600_000),
        (Timeframe::H4, "4h", 14_400_000),
        (Timeframe::D1, "1d", 86_400_000),
        (Timeframe::W1, "1w", 604_800_000),
    ];
    for (tf, text, millis) in cases {
        assert_eq!(tf.to_string(), *text);
        assert_eq!(tf.as_str(), *text);
        assert_eq!(text.parse::<Timeframe>(), Ok(*tf));
        assert_eq!(tf.duration_ms(), *millis, "{text}");
    }
    assert_eq!(cases.iter().map(|c| c.0).collect::<Vec<_>>(), Timeframe::ALL);
}

#[test]
fn timeframe_rejects_unknown_and_venue_spellings() {
    for text in ["", "1M", "1D", "1W", "2m", "3h", "1 m", "m1"] {
        let message = text.parse::<Timeframe>().unwrap_err().to_string();
        assert!(
            message.contains("1m") && message.contains("1w"),
            "{text:?} -> {message}"
        );
    }
}

#[test]
fn timeframes_sort_by_length() {
    let mut shuffled = [
        Timeframe::W1,
        Timeframe::M1,
        Timeframe::H4,
        Timeframe::M30,
        Timeframe::D1,
    ];
    shuffled.sort();
    assert_eq!(
        shuffled,
        [
            Timeframe::M1,
            Timeframe::M30,
            Timeframe::H4,
            Timeframe::D1,
            Timeframe::W1
        ]
    );
    assert!(
        Timeframe::ALL
            .windows(2)
            .all(|w| w[0] < w[1] && w[0].duration_ms() < w[1].duration_ms())
    );
}

#[test]
fn bitfinex_keys_use_the_venue_spelling() {
    assert_eq!(Timeframe::M1.bitfinex_key(), Some("1m"));
    assert_eq!(Timeframe::M5.bitfinex_key(), Some("5m"));
    assert_eq!(Timeframe::M15.bitfinex_key(), Some("15m"));
    assert_eq!(Timeframe::M30.bitfinex_key(), Some("30m"));
    assert_eq!(Timeframe::H1.bitfinex_key(), Some("1h"));
    assert_eq!(Timeframe::D1.bitfinex_key(), Some("1D"));
    assert_eq!(Timeframe::W1.bitfinex_key(), Some("1W"));
}

#[test]
fn bitfinex_has_no_four_hour_candle() {
    // Bitfinex publishes 1m 5m 15m 30m 1h 3h 6h 12h 1D 1W 14D 1M. A "4h" subscription is accepted and
    // then stays empty, so the type must not hand out that key.
    assert_eq!(Timeframe::H4.bitfinex_key(), None);
    assert_eq!(Timeframe::H4.bitfinex_source(), (Timeframe::H1, 4));
}

#[test]
fn bitfinex_source_always_names_a_native_timeframe_of_matching_length() {
    for tf in Timeframe::ALL {
        let (native, count) = tf.bitfinex_source();
        assert!(
            native.bitfinex_key().is_some(),
            "{tf}: source {native} must exist on Bitfinex"
        );
        assert_eq!(native.duration_ms() * u64::from(count), tf.duration_ms(), "{tf}");
        if tf.bitfinex_key().is_some() {
            assert_eq!(
                (native, count),
                (tf, 1),
                "{tf} is native and needs no aggregation"
            );
        }
    }
}

//! `niscoa_types::md`: the market-data types a feed produces and a book, a paper engine and a web
//! client consume. Each JSON shape is asserted character for character, because JSON is the contract
//! with the TypeScript side. Sample values are taken from live Bitfinex frames (research brief,
//! section 2), except the tickers of quiet devnet markets, which are made up.

use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;

use niscoa_types::md::{BookMeta, Candle, FeedState, L3Delta, L3Order, MarketEvent, Ticker, Trade};
use niscoa_types::wire::MAX_SAFE_INTEGER;
use niscoa_types::{Amount, MarketId, OrderId, Price, Qty, Side, Timeframe};
use proptest::prelude::*;
use serde::{Serialize, de::DeserializeOwned};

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

fn price(text: &str) -> Price {
    Price::parse(text).unwrap()
}

fn qty(text: &str) -> Qty {
    Qty::parse(text).unwrap()
}

fn btc_usd() -> MarketId {
    "BTC-USD".parse().unwrap()
}

// ---- sample values -------------------------------------------------------------------------------

fn bid_order() -> L3Order {
    L3Order {
        id: OrderId(250_730_916_188),
        side: Side::Bid,
        price: price("43770"),
        qty: qty("0.14024627"),
    }
}

fn ask_order() -> L3Order {
    L3Order {
        id: OrderId(250_730_916_181),
        side: Side::Ask,
        price: price("43799"),
        qty: qty("0.08760772"),
    }
}

fn remove_bid() -> L3Delta {
    L3Delta::Remove {
        id: OrderId(250_730_915_814),
        side: Side::Bid,
    }
}

fn full_meta() -> BookMeta {
    BookMeta {
        seq: Some(7),
        venue_time_ms: Some(1_796_509_872_157),
        recv_time_ms: Some(1_796_509_872_201),
        verified: Some(true),
    }
}

fn trade() -> Trade {
    Trade {
        id: 2_026_653_341,
        time_ms: 1_796_509_872_009,
        price: price("43788"),
        qty: qty("0.00113109"),
        taker_side: Side::Bid,
    }
}

fn ticker() -> Ticker {
    Ticker {
        bid: Some(price("43801")),
        ask: Some(price("43826")),
        last: Some(price("43801")),
        volume_24h: Amount::parse("8546.80672249").unwrap(),
        high_24h: Some(price("47515")),
        low_24h: Some(price("41310")),
        change_24h: Some(price("-3714")),
        change_24h_bps: Some(-782),
    }
}

/// A market that has never traded while orders rest on both sides: a devnet market after a reset,
/// where the bot quotes and no user order has crossed yet.
fn untraded_ticker() -> Ticker {
    Ticker {
        bid: Some(price("0.995")),
        ask: Some(price("1.005")),
        last: None,
        volume_24h: Amount::ZERO,
        high_24h: None,
        low_24h: None,
        change_24h: None,
        change_24h_bps: None,
    }
}

fn candle() -> Candle {
    Candle {
        open_time_ms: 1_796_509_860_000,
        timeframe: Timeframe::M1,
        open: price("43806"),
        high: price("43810"),
        low: price("43781"),
        close: price("43788"),
        volume: Amount::parse("0.06831744").unwrap(),
    }
}

const BID_ORDER_JSON: &str = r#"{"id":"250730916188","side":"buy","price":"43770","qty":"0.14024627"}"#;
const ASK_ORDER_JSON: &str = r#"{"id":"250730916181","side":"sell","price":"43799","qty":"0.08760772"}"#;
const SET_ASK_JSON: &str =
    r#"{"type":"set","id":"250730916181","side":"sell","price":"43799","qty":"0.08760772"}"#;
const REMOVE_BID_JSON: &str = r#"{"type":"remove","id":"250730915814","side":"buy"}"#;
const FULL_META_JSON: &str =
    r#"{"seq":"7","venueTimeMs":1796509872157,"recvTimeMs":1796509872201,"verified":true}"#;
const EMPTY_META_JSON: &str = r#"{"seq":null,"venueTimeMs":null,"recvTimeMs":null,"verified":null}"#;
const TRADE_JSON: &str =
    r#"{"id":"2026653341","timeMs":1796509872009,"price":"43788","qty":"0.00113109","takerSide":"buy"}"#;
const TICKER_JSON: &str = r#"{"bid":"43801","ask":"43826","last":"43801","volume24h":"8546.80672249","high24h":"47515","low24h":"41310","change24h":"-3714","change24hBps":-782}"#;
const UNTRADED_TICKER_JSON: &str = r#"{"bid":"0.995","ask":"1.005","last":null,"volume24h":"0","high24h":null,"low24h":null,"change24h":null,"change24hBps":null}"#;
const CANDLE_JSON: &str = r#"{"openTimeMs":1796509860000,"timeframe":"1m","open":"43806","high":"43810","low":"43781","close":"43788","volume":"0.06831744"}"#;

// ---- JSON: plain values --------------------------------------------------------------------------

#[test]
fn l3_order_json_shape() {
    assert_json(bid_order(), BID_ORDER_JSON);
    assert_json(ask_order(), ASK_ORDER_JSON);
}

#[test]
fn l3_delta_json_is_tagged_with_type() {
    assert_json(L3Delta::Set(ask_order()), SET_ASK_JSON);
    assert_json(remove_bid(), REMOVE_BID_JSON);
    assert_json(
        L3Delta::Remove {
            id: OrderId(250_730_915_824),
            side: Side::Ask,
        },
        r#"{"type":"remove","id":"250730915824","side":"sell"}"#,
    );
}

#[test]
fn book_meta_json_shape() {
    assert_json(full_meta(), FULL_META_JSON);
    assert_json(BookMeta::default(), EMPTY_META_JSON);
    assert_json(
        BookMeta {
            seq: Some(u64::MAX),
            venue_time_ms: None,
            recv_time_ms: Some(0),
            verified: Some(false),
        },
        r#"{"seq":"18446744073709551615","venueTimeMs":null,"recvTimeMs":0,"verified":false}"#,
    );
}

#[test]
fn book_meta_default_knows_nothing() {
    assert_eq!(
        BookMeta::default(),
        BookMeta {
            seq: None,
            venue_time_ms: None,
            recv_time_ms: None,
            verified: None
        }
    );
}

#[test]
fn times_are_json_numbers_up_to_2_pow_53_minus_1() {
    let largest = BookMeta {
        venue_time_ms: Some(MAX_SAFE_INTEGER),
        recv_time_ms: Some(MAX_SAFE_INTEGER),
        ..BookMeta::default()
    };
    assert_json(
        largest,
        r#"{"seq":null,"venueTimeMs":9007199254740991,"recvTimeMs":9007199254740991,"verified":null}"#,
    );
    assert_json(
        Trade {
            time_ms: MAX_SAFE_INTEGER,
            ..trade()
        },
        &TRADE_JSON.replace("1796509872009", "9007199254740991"),
    );
    assert_json(
        Candle {
            open_time_ms: MAX_SAFE_INTEGER,
            ..candle()
        },
        &CANDLE_JSON.replace("1796509860000", "9007199254740991"),
    );
}

#[test]
fn a_time_above_2_pow_53_minus_1_is_refused_both_ways() {
    let above = MAX_SAFE_INTEGER + 1;
    for meta in [
        BookMeta {
            venue_time_ms: Some(above),
            ..BookMeta::default()
        },
        BookMeta {
            recv_time_ms: Some(u64::MAX),
            ..BookMeta::default()
        },
    ] {
        assert!(serde_json::to_string(&meta).is_err(), "{meta:?}");
    }
    assert!(
        serde_json::to_string(&Trade {
            time_ms: above,
            ..trade()
        })
        .is_err()
    );
    assert!(
        serde_json::to_string(&Candle {
            open_time_ms: above,
            ..candle()
        })
        .is_err()
    );

    for key in ["venueTimeMs", "recvTimeMs"] {
        let text = format!(r#"{{"{key}":9007199254740992}}"#);
        assert!(from_json::<BookMeta>(&text).is_err(), "{text}");
    }
    assert!(from_json::<Trade>(&TRADE_JSON.replace("1796509872009", "9007199254740992")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("1796509860000", "9007199254740992")).is_err());
}

#[test]
fn a_time_must_be_a_whole_non_negative_json_number() {
    for bad in ["\"1796509872009\"", "1796509872009.5", "-1", "1e3"] {
        let text = TRADE_JSON.replace("1796509872009", bad);
        assert!(from_json::<Trade>(&text).is_err(), "{text}");
        let text = format!(r#"{{"venueTimeMs":{bad}}}"#);
        assert!(from_json::<BookMeta>(&text).is_err(), "{text}");
    }
    // An absent or null optional time is `None`.
    assert_eq!(from_json::<BookMeta>("{}"), Ok(BookMeta::default()));
    assert_eq!(
        from_json::<BookMeta>(r#"{"venueTimeMs":null,"recvTimeMs":null}"#),
        Ok(BookMeta::default())
    );
}

#[test]
fn trade_json_shape() {
    assert_json(trade(), TRADE_JSON);
    assert_json(
        Trade {
            id: u64::MAX,
            time_ms: 0,
            price: price("0.00000001"),
            qty: qty("184467440737.09551615"),
            taker_side: Side::Ask,
        },
        r#"{"id":"18446744073709551615","timeMs":0,"price":"0.00000001","qty":"184467440737.09551615","takerSide":"sell"}"#,
    );
}

#[test]
fn ticker_json_shape() {
    assert_json(ticker(), TICKER_JSON);
    // An empty side of the book has no best price; a volume can exceed what a `Qty` holds.
    assert_json(
        Ticker {
            bid: None,
            ask: None,
            last: Some(price("0.00001234")),
            volume_24h: Amount::parse("2500000000000.5").unwrap(),
            high_24h: Some(price("0.000013")),
            low_24h: Some(price("0.000012")),
            change_24h: Some(Price::ZERO),
            change_24h_bps: Some(0),
        },
        r#"{"bid":null,"ask":null,"last":"0.00001234","volume24h":"2500000000000.5","high24h":"0.000013","low24h":"0.000012","change24h":"0","change24hBps":0}"#,
    );
    let mut up = ticker();
    up.change_24h = Some(price("12.5"));
    up.change_24h_bps = Some(i32::MAX);
    assert!(json(&up).ends_with(r#""change24h":"12.5","change24hBps":2147483647}"#));
    assert_eq!(from_json::<Ticker>(&json(&up)), Ok(up));
}

#[test]
fn ticker_of_a_market_that_has_never_traded() {
    // No trade means no last price, no high or low and nothing to measure a change against. Those are
    // `null`, never a made-up zero, and the resting bid and ask are still reported.
    assert_json(untraded_ticker(), UNTRADED_TICKER_JSON);
    assert_json(
        MarketEvent::Ticker {
            market: "NIS-USD".parse().unwrap(),
            ticker: untraded_ticker(),
        },
        &format!(r#"{{"type":"ticker","market":"NIS-USD","ticker":{UNTRADED_TICKER_JSON}}}"#),
    );
    // "No price" and "a price of zero" are different values.
    let zero_last = Ticker {
        last: Some(Price::ZERO),
        ..untraded_ticker()
    };
    assert_ne!(zero_last, untraded_ticker());
    assert!(json(&zero_last).contains(r#""last":"0","#));
}

#[test]
fn ticker_with_no_trade_in_the_window() {
    // The last trade is more than 24 hours old: there is still a last price, and it has not moved
    // since the start of the window, but the window itself has no high, no low and no volume.
    assert_json(
        Ticker {
            bid: Some(price("0.995")),
            ask: None,
            last: Some(price("1")),
            volume_24h: Amount::ZERO,
            high_24h: None,
            low_24h: None,
            change_24h: Some(Price::ZERO),
            change_24h_bps: Some(0),
        },
        r#"{"bid":"0.995","ask":null,"last":"1","volume24h":"0","high24h":null,"low24h":null,"change24h":"0","change24hBps":0}"#,
    );
}

#[test]
fn ticker_of_a_market_younger_than_the_window() {
    // First traded an hour ago: last, high, low and volume exist, a price from 24 hours ago does not.
    assert_json(
        Ticker {
            bid: Some(price("1.01")),
            ask: Some(price("1.02")),
            last: Some(price("1.015")),
            volume_24h: Amount::parse("120.5").unwrap(),
            high_24h: Some(price("1.03")),
            low_24h: Some(price("0.99")),
            change_24h: None,
            change_24h_bps: None,
        },
        r#"{"bid":"1.01","ask":"1.02","last":"1.015","volume24h":"120.5","high24h":"1.03","low24h":"0.99","change24h":null,"change24hBps":null}"#,
    );
    // The absolute change can be known while the relative one is not: the earlier price was zero.
    let from_zero = Ticker {
        change_24h: Some(price("43801")),
        change_24h_bps: None,
        ..ticker()
    };
    assert!(json(&from_zero).ends_with(r#""change24h":"43801","change24hBps":null}"#));
    assert_eq!(from_json::<Ticker>(&json(&from_zero)), Ok(from_zero));
}

#[test]
fn candle_json_shape() {
    assert_json(candle(), CANDLE_JSON);
    for (timeframe, word) in Timeframe::ALL
        .into_iter()
        .zip(["1m", "5m", "15m", "30m", "1h", "4h", "1d", "1w"])
    {
        let text = json(&Candle {
            timeframe,
            ..candle()
        });
        assert!(text.contains(&format!(r#""timeframe":"{word}""#)), "{text}");
    }
}

#[test]
fn feed_state_json_is_a_lower_case_word() {
    let all = [
        (FeedState::Connecting, r#""connecting""#),
        (FeedState::Subscribing, r#""subscribing""#),
        (FeedState::Live, r#""live""#),
        (FeedState::Resyncing, r#""resyncing""#),
        (FeedState::Stale, r#""stale""#),
        (FeedState::Closed, r#""closed""#),
    ];
    for (state, want) in all {
        assert_json(state, want);
    }
    assert!(from_json::<FeedState>(r#""Live""#).is_err());
    assert!(from_json::<FeedState>(r#""maintenance""#).is_err());
    assert!(from_json::<FeedState>("2").is_err());
}

// ---- JSON: events --------------------------------------------------------------------------------

#[test]
fn book_snapshot_event_json() {
    assert_json(
        MarketEvent::BookSnapshot {
            market: btc_usd(),
            meta: full_meta(),
            depth: Some(25),
            orders: vec![bid_order(), ask_order()],
        },
        &format!(
            r#"{{"type":"book_snapshot","market":"BTC-USD","meta":{FULL_META_JSON},"depth":25,"orders":[{BID_ORDER_JSON},{ASK_ORDER_JSON}]}}"#
        ),
    );
    // A source that sends its whole book and stamps nothing.
    assert_json(
        MarketEvent::BookSnapshot {
            market: btc_usd(),
            meta: BookMeta::default(),
            depth: None,
            orders: vec![],
        },
        &format!(
            r#"{{"type":"book_snapshot","market":"BTC-USD","meta":{EMPTY_META_JSON},"depth":null,"orders":[]}}"#
        ),
    );
}

#[test]
fn book_batch_event_json() {
    assert_json(
        MarketEvent::BookBatch {
            market: btc_usd(),
            meta: full_meta(),
            deltas: vec![remove_bid(), L3Delta::Set(ask_order())],
        },
        &format!(
            r#"{{"type":"book_batch","market":"BTC-USD","meta":{FULL_META_JSON},"deltas":[{REMOVE_BID_JSON},{SET_ASK_JSON}]}}"#
        ),
    );
}

#[test]
fn trade_event_json() {
    assert_json(
        MarketEvent::Trade {
            market: btc_usd(),
            trade: trade(),
        },
        &format!(r#"{{"type":"trade","market":"BTC-USD","trade":{TRADE_JSON}}}"#),
    );
}

#[test]
fn trade_snapshot_event_json() {
    // Trade history as a stream hands it over when it starts, oldest first. The earlier trade is the
    // Bitfinex snapshot entry `[2026653339,1796509863380,0.000915,43794]`.
    let earlier = Trade {
        id: 2_026_653_339,
        time_ms: 1_796_509_863_380,
        price: price("43794"),
        qty: qty("0.000915"),
        taker_side: Side::Bid,
    };
    assert_json(
        MarketEvent::TradeSnapshot {
            market: btc_usd(),
            trades: vec![earlier, trade()],
        },
        &format!(
            r#"{{"type":"trade_snapshot","market":"BTC-USD","trades":[{{"id":"2026653339","timeMs":1796509863380,"price":"43794","qty":"0.000915","takerSide":"buy"}},{TRADE_JSON}]}}"#
        ),
    );
    // A market that has never traded has an empty history.
    assert_json(
        MarketEvent::TradeSnapshot {
            market: btc_usd(),
            trades: vec![],
        },
        r#"{"type":"trade_snapshot","market":"BTC-USD","trades":[]}"#,
    );
}

#[test]
fn a_past_trade_and_a_new_trade_are_different_events() {
    // The same trade is one thing as history and another as a print that has just happened: only the
    // second may move a queue or fill an order, and the tag is how a consumer tells them apart.
    let new = MarketEvent::Trade {
        market: btc_usd(),
        trade: trade(),
    };
    let past = MarketEvent::TradeSnapshot {
        market: btc_usd(),
        trades: vec![trade()],
    };
    assert_ne!(new, past);
    assert!(json(&new).starts_with(r#"{"type":"trade","#));
    assert!(json(&past).starts_with(r#"{"type":"trade_snapshot","#));
    // Each tag takes its own body and not the other's.
    let single = format!(r#"{{"type":"trade_snapshot","market":"BTC-USD","trade":{TRADE_JSON}}}"#);
    assert!(from_json::<MarketEvent>(&single).is_err());
    let list = format!(r#"{{"type":"trade","market":"BTC-USD","trades":[{TRADE_JSON}]}}"#);
    assert!(from_json::<MarketEvent>(&list).is_err());
    assert!(from_json::<MarketEvent>(r#"{"type":"trade_snapshot","market":"BTC-USD"}"#).is_err());
    assert!(from_json::<MarketEvent>(r#"{"type":"trade_snapshot","market":"BTC-USD","trade":[]}"#).is_err());
    assert!(from_json::<MarketEvent>(r#"{"type":"tradeSnapshot","market":"BTC-USD","trades":[]}"#).is_err());
    assert!(from_json::<MarketEvent>(r#"{"type":"trades","market":"BTC-USD","trades":[]}"#).is_err());
}

#[test]
fn ticker_event_json() {
    assert_json(
        MarketEvent::Ticker {
            market: btc_usd(),
            ticker: ticker(),
        },
        &format!(r#"{{"type":"ticker","market":"BTC-USD","ticker":{TICKER_JSON}}}"#),
    );
}

#[test]
fn candle_event_json() {
    assert_json(
        MarketEvent::Candle {
            market: btc_usd(),
            candle: candle(),
        },
        &format!(r#"{{"type":"candle","market":"BTC-USD","candle":{CANDLE_JSON}}}"#),
    );
}

#[test]
fn candle_snapshot_event_json() {
    let earlier = Candle {
        open_time_ms: 1_796_509_800_000,
        open: price("43790"),
        high: price("43806"),
        low: price("43788"),
        close: price("43806"),
        volume: Amount::parse("1.25").unwrap(),
        ..candle()
    };
    assert_json(
        MarketEvent::CandleSnapshot {
            market: btc_usd(),
            timeframe: Timeframe::M1,
            candles: vec![earlier, candle()],
        },
        &format!(
            r#"{{"type":"candle_snapshot","market":"BTC-USD","timeframe":"1m","candles":[{{"openTimeMs":1796509800000,"timeframe":"1m","open":"43790","high":"43806","low":"43788","close":"43806","volume":"1.25"}},{CANDLE_JSON}]}}"#
        ),
    );
    // An empty history still says which timeframe it answers.
    assert_json(
        MarketEvent::CandleSnapshot {
            market: btc_usd(),
            timeframe: Timeframe::H4,
            candles: vec![],
        },
        r#"{"type":"candle_snapshot","market":"BTC-USD","timeframe":"4h","candles":[]}"#,
    );
}

#[test]
fn status_event_json() {
    assert_json(
        MarketEvent::Status {
            market: btc_usd(),
            state: FeedState::Resyncing,
            reason: Some("checksum mismatch".to_string()),
        },
        r#"{"type":"status","market":"BTC-USD","state":"resyncing","reason":"checksum mismatch"}"#,
    );
    assert_json(
        MarketEvent::Status {
            market: btc_usd(),
            state: FeedState::Live,
            reason: None,
        },
        r#"{"type":"status","market":"BTC-USD","state":"live","reason":null}"#,
    );
}

#[test]
fn every_event_names_its_market() {
    let doge: MarketId = "DOGE-USD".parse().unwrap();
    let events = [
        MarketEvent::BookSnapshot {
            market: doge.clone(),
            meta: BookMeta::default(),
            depth: None,
            orders: vec![],
        },
        MarketEvent::BookBatch {
            market: doge.clone(),
            meta: BookMeta::default(),
            deltas: vec![],
        },
        MarketEvent::Trade {
            market: doge.clone(),
            trade: trade(),
        },
        MarketEvent::TradeSnapshot {
            market: doge.clone(),
            trades: vec![trade()],
        },
        MarketEvent::Ticker {
            market: doge.clone(),
            ticker: ticker(),
        },
        MarketEvent::Candle {
            market: doge.clone(),
            candle: candle(),
        },
        MarketEvent::CandleSnapshot {
            market: doge.clone(),
            timeframe: Timeframe::D1,
            candles: vec![],
        },
        MarketEvent::Status {
            market: doge.clone(),
            state: FeedState::Closed,
            reason: None,
        },
    ];
    let mut tags = HashSet::new();
    for event in &events {
        assert_eq!(event.market(), &doge, "{event:?}");
        let value: serde_json::Value = serde_json::to_value(event).unwrap();
        assert_eq!(value["market"], "DOGE-USD", "{event:?}");
        tags.insert(value["type"].as_str().unwrap().to_string());
    }
    let want = [
        "book_snapshot",
        "book_batch",
        "trade",
        "trade_snapshot",
        "ticker",
        "candle",
        "candle_snapshot",
        "status",
    ];
    assert_eq!(tags.len(), events.len());
    assert_eq!(tags, want.into_iter().map(String::from).collect());
}

// ---- JSON: what is refused, what is tolerated -----------------------------------------------------

#[test]
fn json_numbers_are_refused_where_a_decimal_string_is_the_rule() {
    // order id, price, quantity
    assert!(from_json::<L3Order>(r#"{"id":250730916188,"side":"buy","price":"43770","qty":"1"}"#).is_err());
    assert!(from_json::<L3Order>(r#"{"id":"250730916188","side":"buy","price":43770,"qty":"1"}"#).is_err());
    assert!(from_json::<L3Order>(r#"{"id":"250730916188","side":"buy","price":"43770","qty":1}"#).is_err());
    // the same inside a tagged value, which serde reads through a buffer
    assert!(from_json::<L3Delta>(r#"{"type":"remove","id":250730915814,"side":"buy"}"#).is_err());
    assert!(
        from_json::<L3Delta>(r#"{"type":"set","id":"1","side":"buy","price":43770.5,"qty":"1"}"#).is_err()
    );
    // sequence numbers and trade ids
    assert!(from_json::<BookMeta>(&FULL_META_JSON.replace(r#""seq":"7""#, r#""seq":7"#)).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""2026653341""#, "2026653341")).is_err());
    // volumes and the absolute change
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""8546.80672249""#, "8546.80672249")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""-3714""#, "-3714")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""last":"43801""#, r#""last":43801"#)).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""47515""#, "47515")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""41310""#, "41310.0")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace(r#""0.06831744""#, "0.06831744")).is_err());
}

#[test]
fn json_strings_are_refused_where_a_number_is_the_rule() {
    assert!(from_json::<Trade>(&TRADE_JSON.replace("1796509872009", r#""1796509872009""#)).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("1796509860000", r#""1796509860000""#)).is_err());
    assert!(from_json::<BookMeta>(&FULL_META_JSON.replace("1796509872157", r#""1796509872157""#)).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace("-782", r#""-782""#)).is_err());
    // times and basis points are whole numbers
    assert!(from_json::<Trade>(&TRADE_JSON.replace("1796509872009", "1796509872009.5")).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace("1796509872009", "-1")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace("-782", "-781.6")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace("-782", "2147483648")).is_err());
    // an unknown figure is `null`: not an empty string, and not the word in quotes
    assert!(from_json::<Ticker>(&UNTRADED_TICKER_JSON.replace(r#""last":null"#, r#""last":"""#)).is_err());
    assert!(
        from_json::<Ticker>(&UNTRADED_TICKER_JSON.replace(r#""last":null"#, r#""last":"null""#)).is_err()
    );
    assert!(
        from_json::<Ticker>(&UNTRADED_TICKER_JSON.replace(r#""change24hBps":null"#, r#""change24hBps":"""#))
            .is_err()
    );
}

#[test]
fn decimal_strings_inside_events_are_validated() {
    // ids and sequence numbers have one spelling
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""2026653341""#, r#""02026653341""#)).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""2026653341""#, r#""-1""#)).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""2026653341""#, r#""18446744073709551616""#)).is_err());
    assert!(from_json::<BookMeta>(&FULL_META_JSON.replace(r#""7""#, r#""7.0""#)).is_err());
    assert!(from_json::<BookMeta>(&FULL_META_JSON.replace(r#""7""#, r#""""#)).is_err());
    // fixed-point fields keep the crate's rules: exact, in range, unsigned where unsigned
    assert!(from_json::<Trade>(&TRADE_JSON.replace("0.00113109", "0.001131091")).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace("0.00113109", "-0.00113109")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("0.06831744", "0.06831744000000001")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("0.06831744", "-1")).is_err());
    assert!(from_json::<L3Order>(&BID_ORDER_JSON.replace("43770", "1e11")).is_err());
    // words
    assert!(from_json::<L3Order>(&BID_ORDER_JSON.replace("buy", "bid")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("1m", "3h")).is_err());
    // market ids
    let trade_event = format!(r#"{{"type":"trade","market":"BTC-USD","trade":{TRADE_JSON}}}"#);
    assert!(from_json::<MarketEvent>(&trade_event).is_ok());
    assert!(from_json::<MarketEvent>(&trade_event.replace("BTC-USD", "BTCUSD")).is_err());
    assert!(from_json::<MarketEvent>(&trade_event.replace("BTC-USD", "btc-usd")).is_err());
}

#[test]
fn tag_is_required_and_must_name_a_variant() {
    assert!(from_json::<L3Delta>(r#"{"id":"250730915814","side":"buy"}"#).is_err());
    assert!(from_json::<L3Delta>(r#"{"type":"delete","id":"250730915814","side":"buy"}"#).is_err());
    assert!(from_json::<L3Delta>(r#"{"type":"Set","id":"1","side":"buy","price":"1","qty":"1"}"#).is_err());
    assert!(from_json::<L3Delta>(r#"{"type":"set","id":"1","side":"buy","price":"1"}"#).is_err());
    assert!(from_json::<L3Delta>(r#"{"type":"remove","id":"1"}"#).is_err());
    assert!(from_json::<L3Delta>(r#""remove""#).is_err());

    assert!(from_json::<MarketEvent>(r#"{"market":"BTC-USD","state":"live","reason":null}"#).is_err());
    assert!(
        from_json::<MarketEvent>(r#"{"type":"feed_status","market":"BTC-USD","state":"live","reason":null}"#)
            .is_err()
    );
    assert!(
        from_json::<MarketEvent>(
            r#"{"type":"bookSnapshot","market":"BTC-USD","meta":{},"depth":null,"orders":[]}"#
        )
        .is_err()
    );
    assert!(from_json::<MarketEvent>(r#"{"type":"status","state":"live","reason":null}"#).is_err());
    assert!(from_json::<MarketEvent>(r#"{"type":"trade","market":"BTC-USD"}"#).is_err());
    // externally tagged input is not accepted
    assert!(
        from_json::<MarketEvent>(r#"{"status":{"market":"BTC-USD","state":"live","reason":null}}"#).is_err()
    );
}

#[test]
fn the_tag_may_come_in_any_position() {
    assert_eq!(
        from_json::<L3Delta>(r#"{"id":"250730915814","side":"buy","type":"remove"}"#),
        Ok(remove_bid())
    );
    assert_eq!(
        from_json::<MarketEvent>(r#"{"market":"BTC-USD","reason":null,"state":"stale","type":"status"}"#),
        Ok(MarketEvent::Status {
            market: btc_usd(),
            state: FeedState::Stale,
            reason: None
        })
    );
}

#[test]
fn absent_optional_fields_read_as_unknown() {
    assert_eq!(from_json::<BookMeta>("{}"), Ok(BookMeta::default()));
    assert_eq!(
        from_json::<BookMeta>(r#"{"seq":"7"}"#),
        Ok(BookMeta {
            seq: Some(7),
            ..BookMeta::default()
        })
    );
    assert_eq!(
        from_json::<MarketEvent>(r#"{"type":"status","market":"BTC-USD","state":"live"}"#),
        Ok(MarketEvent::Status {
            market: btc_usd(),
            state: FeedState::Live,
            reason: None
        })
    );
    assert_eq!(
        from_json::<MarketEvent>(r#"{"type":"book_snapshot","market":"BTC-USD","meta":{},"orders":[]}"#),
        Ok(MarketEvent::BookSnapshot {
            market: btc_usd(),
            meta: BookMeta::default(),
            depth: None,
            orders: vec![]
        })
    );
    let no_bid = TICKER_JSON.replace(r#""bid":"43801","#, "");
    assert_eq!(
        from_json::<Ticker>(&no_bid),
        Ok(Ticker {
            bid: None,
            ..ticker()
        })
    );
    // Every figure of a ticker that can be unknown reads as unknown when it is absent.
    assert_eq!(
        from_json::<Ticker>(r#"{"bid":"0.995","ask":"1.005","volume24h":"0"}"#),
        Ok(untraded_ticker())
    );
    assert_eq!(
        from_json::<Ticker>(&TICKER_JSON.replace(r#""last":"43801","#, "")),
        Ok(Ticker {
            last: None,
            ..ticker()
        })
    );
    // Required fields stay required.
    assert!(from_json::<Ticker>(&TICKER_JSON.replace(r#""volume24h":"8546.80672249","#, "")).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""timeMs":1796509872009,"#, "")).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace(r#""id":"2026653341","#, "")).is_err());
}

#[test]
fn unknown_fields_are_ignored() {
    // A newer producer may add fields; an older reader keeps working.
    assert_eq!(
        from_json::<Trade>(&TRADE_JSON.replace('{', r#"{"venue":"bitfinex","#)),
        Ok(trade())
    );
    assert_eq!(
        from_json::<L3Delta>(&REMOVE_BID_JSON.replace('}', r#","cause":null}"#)),
        Ok(remove_bid())
    );
    assert_eq!(
        from_json::<MarketEvent>(
            r#"{"type":"status","market":"BTC-USD","state":"live","reason":null,"connection":3}"#
        ),
        Ok(MarketEvent::Status {
            market: btc_usd(),
            state: FeedState::Live,
            reason: None
        })
    );
}

#[test]
fn field_names_are_camel_case_only() {
    assert!(from_json::<Trade>(&TRADE_JSON.replace("timeMs", "time_ms")).is_err());
    assert!(from_json::<Trade>(&TRADE_JSON.replace("takerSide", "taker_side")).is_err());
    assert!(from_json::<Candle>(&CANDLE_JSON.replace("openTimeMs", "open_time_ms")).is_err());
    assert!(from_json::<Ticker>(&TICKER_JSON.replace("volume24h", "volume_24h")).is_err());
    // The snake_case spelling of an optional field is not that field either. It is an unknown field,
    // which a reader ignores, so the figure reads as unknown instead of taking the value.
    assert_eq!(
        from_json::<Ticker>(&TICKER_JSON.replace("change24hBps", "change_24h_bps")),
        Ok(Ticker {
            change_24h_bps: None,
            ..ticker()
        })
    );
    assert_eq!(
        from_json::<Ticker>(&TICKER_JSON.replace("high24h", "high_24h")),
        Ok(Ticker {
            high_24h: None,
            ..ticker()
        })
    );
    assert_eq!(
        from_json::<BookMeta>(&FULL_META_JSON.replace("venueTimeMs", "venue_time_ms")),
        Ok(BookMeta {
            venue_time_ms: None,
            ..full_meta()
        })
    );
}

// ---- postcard ------------------------------------------------------------------------------------

#[test]
fn plain_values_are_raw_integers_in_binary() {
    // id varint, side index, price zig-zag varint, quantity varint
    assert_binary(
        L3Order {
            id: OrderId(1),
            side: Side::Ask,
            price: Price::from_raw(1),
            qty: Qty::from_raw(300),
        },
        &[1, 1, 2, 0xac, 0x02],
    );
    // each option: 0, or 1 followed by the value
    assert_binary(BookMeta::default(), &[0, 0, 0, 0]);
    assert_binary(
        BookMeta {
            seq: Some(300),
            venue_time_ms: Some(1),
            recv_time_ms: None,
            verified: Some(true),
        },
        &[1, 0xac, 0x02, 1, 1, 0, 1, 1],
    );
    assert_binary(
        Trade {
            id: 300,
            time_ms: 2,
            price: Price::from_raw(-1),
            qty: Qty::from_raw(3),
            taker_side: Side::Bid,
        },
        &[0xac, 0x02, 2, 1, 3, 0],
    );
    assert_binary(
        Ticker {
            bid: Some(Price::from_raw(1)),
            ask: None,
            last: Some(Price::from_raw(2)),
            volume_24h: Amount::from_raw(3),
            high_24h: Some(Price::from_raw(4)),
            low_24h: Some(Price::from_raw(5)),
            change_24h: Some(Price::from_raw(-1)),
            change_24h_bps: Some(-1),
        },
        &[1, 2, 0, 1, 4, 3, 1, 8, 1, 10, 1, 1, 1, 1],
    );
    // bid and ask known, volume zero, the five figures that need a trade unknown
    assert_binary(
        Ticker {
            bid: Some(Price::from_raw(1)),
            ask: Some(Price::from_raw(2)),
            ..untraded_ticker()
        },
        &[1, 2, 1, 4, 0, 0, 0, 0, 0, 0],
    );
    assert_binary(
        Candle {
            open_time_ms: 60_000,
            timeframe: Timeframe::H1,
            open: Price::from_raw(1),
            high: Price::from_raw(2),
            low: Price::from_raw(-1),
            close: Price::from_raw(-2),
            volume: Amount::from_raw(300),
        },
        &[0xe0, 0xd4, 0x03, 4, 2, 4, 1, 3, 0xac, 0x02],
    );
    assert_eq!(postcard::from_bytes::<Trade>(&binary(&trade())).unwrap(), trade());
    assert_eq!(
        postcard::from_bytes::<Ticker>(&binary(&ticker())).unwrap(),
        ticker()
    );
    assert_eq!(
        postcard::from_bytes::<Ticker>(&binary(&untraded_ticker())).unwrap(),
        untraded_ticker()
    );
    assert_eq!(
        postcard::from_bytes::<Candle>(&binary(&candle())).unwrap(),
        candle()
    );
}

#[test]
fn feed_state_variant_numbers_are_stable_in_binary() {
    assert_binary(FeedState::Connecting, &[0]);
    assert_binary(FeedState::Subscribing, &[1]);
    assert_binary(FeedState::Live, &[2]);
    assert_binary(FeedState::Resyncing, &[3]);
    assert_binary(FeedState::Stale, &[4]);
    assert_binary(FeedState::Closed, &[5]);
}

#[test]
fn tagged_enums_are_for_self_describing_formats_only() {
    // `L3Delta` and `MarketEvent` put their tag inside the object. postcard writes such a value but
    // cannot read it back, because the reader has to look ahead for the tag. The rustdoc says so; this
    // test fails, and the rustdoc needs changing, if that ever stops being true.
    let delta = binary(&remove_bid());
    assert!(postcard::from_bytes::<L3Delta>(&delta).is_err());
    let event = binary(&MarketEvent::Trade {
        market: btc_usd(),
        trade: trade(),
    });
    assert!(postcard::from_bytes::<MarketEvent>(&event).is_err());
}

// ---- traits and size -----------------------------------------------------------------------------

fn value<T: Clone + Debug + PartialEq + Eq + Hash + Send + Sync + Serialize + DeserializeOwned + 'static>() {}
fn copy<T: Copy>() {}

#[test]
fn md_types_provide_the_expected_traits() {
    value::<L3Order>();
    value::<L3Delta>();
    value::<BookMeta>();
    value::<Trade>();
    value::<Ticker>();
    value::<Candle>();
    value::<FeedState>();
    value::<MarketEvent>();

    copy::<L3Order>();
    copy::<L3Delta>();
    copy::<BookMeta>();
    copy::<Trade>();
    copy::<Ticker>();
    copy::<Candle>();
    copy::<FeedState>();
}

#[test]
fn book_values_stay_small() {
    // A book holds thousands of these and a feed moves them by value.
    assert!(size_of::<L3Order>() <= 32, "{}", size_of::<L3Order>());
    assert!(size_of::<L3Delta>() <= 40, "{}", size_of::<L3Delta>());
    assert!(size_of::<Trade>() <= 40, "{}", size_of::<Trade>());
}

// ---- properties ----------------------------------------------------------------------------------

fn any_price() -> impl Strategy<Value = Price> {
    any::<i64>().prop_map(Price::from_raw)
}

fn any_qty() -> impl Strategy<Value = Qty> {
    any::<u64>().prop_map(Qty::from_raw)
}

fn any_amount() -> impl Strategy<Value = Amount> {
    any::<u128>().prop_map(Amount::from_raw)
}

fn any_side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Bid), Just(Side::Ask)]
}

fn any_timeframe() -> impl Strategy<Value = Timeframe> {
    prop::sample::select(Timeframe::ALL.to_vec())
}

fn any_state() -> impl Strategy<Value = FeedState> {
    prop::sample::select(vec![
        FeedState::Connecting,
        FeedState::Subscribing,
        FeedState::Live,
        FeedState::Resyncing,
        FeedState::Stale,
        FeedState::Closed,
    ])
}

fn any_market() -> impl Strategy<Value = MarketId> {
    ("[A-Z0-9]{1,16}", "[A-Z0-9]{1,16}")
        .prop_filter("two different assets", |(base, quote)| base != quote)
        .prop_map(|(base, quote)| format!("{base}-{quote}").parse().unwrap())
}

fn any_order() -> impl Strategy<Value = L3Order> {
    (any::<u64>(), any_side(), any_price(), any_qty()).prop_map(|(id, side, price, qty)| L3Order {
        id: OrderId(id),
        side,
        price,
        qty,
    })
}

fn any_delta() -> impl Strategy<Value = L3Delta> {
    prop_oneof![
        any_order().prop_map(L3Delta::Set),
        (any::<u64>(), any_side()).prop_map(|(id, side)| L3Delta::Remove {
            id: OrderId(id),
            side
        }),
    ]
}

/// A time that JSON can carry: 0 to 2^53 - 1.
fn any_time() -> impl Strategy<Value = u64> {
    0..=MAX_SAFE_INTEGER
}

fn any_meta() -> impl Strategy<Value = BookMeta> {
    (
        prop::option::of(any::<u64>()),
        prop::option::of(any_time()),
        prop::option::of(any_time()),
        prop::option::of(any::<bool>()),
    )
        .prop_map(|(seq, venue_time_ms, recv_time_ms, verified)| BookMeta {
            seq,
            venue_time_ms,
            recv_time_ms,
            verified,
        })
}

fn any_trade() -> impl Strategy<Value = Trade> {
    (any::<u64>(), any_time(), any_price(), any_qty(), any_side()).prop_map(
        |(id, time_ms, price, qty, taker_side)| Trade {
            id,
            time_ms,
            price,
            qty,
            taker_side,
        },
    )
}

fn any_ticker() -> impl Strategy<Value = Ticker> {
    let maybe_price = || prop::option::of(any_price());
    (
        (maybe_price(), maybe_price()),
        (maybe_price(), any_amount(), maybe_price(), maybe_price()),
        (maybe_price(), prop::option::of(any::<i32>())),
    )
        .prop_map(
            |((bid, ask), (last, volume_24h, high_24h, low_24h), (change_24h, change_24h_bps))| Ticker {
                bid,
                ask,
                last,
                volume_24h,
                high_24h,
                low_24h,
                change_24h,
                change_24h_bps,
            },
        )
}

fn any_candle() -> impl Strategy<Value = Candle> {
    (
        any_time(),
        any_timeframe(),
        (any_price(), any_price(), any_price(), any_price()),
        any_amount(),
    )
        .prop_map(
            |(open_time_ms, timeframe, (open, high, low, close), volume)| Candle {
                open_time_ms,
                timeframe,
                open,
                high,
                low,
                close,
                volume,
            },
        )
}

fn any_event() -> impl Strategy<Value = MarketEvent> {
    let reason = prop::option::of("[ -~]{0,24}");
    prop_oneof![
        (
            any_market(),
            any_meta(),
            prop::option::of(any::<u32>()),
            prop::collection::vec(any_order(), 0..6)
        )
            .prop_map(|(market, meta, depth, orders)| MarketEvent::BookSnapshot {
                market,
                meta,
                depth,
                orders
            }),
        (any_market(), any_meta(), prop::collection::vec(any_delta(), 0..6))
            .prop_map(|(market, meta, deltas)| MarketEvent::BookBatch { market, meta, deltas }),
        (any_market(), any_trade()).prop_map(|(market, trade)| MarketEvent::Trade { market, trade }),
        (any_market(), prop::collection::vec(any_trade(), 0..4))
            .prop_map(|(market, trades)| MarketEvent::TradeSnapshot { market, trades }),
        (any_market(), any_ticker()).prop_map(|(market, ticker)| MarketEvent::Ticker { market, ticker }),
        (any_market(), any_candle()).prop_map(|(market, candle)| MarketEvent::Candle { market, candle }),
        (
            any_market(),
            any_timeframe(),
            prop::collection::vec(any_candle(), 0..4)
        )
            .prop_map(|(market, timeframe, candles)| MarketEvent::CandleSnapshot {
                market,
                timeframe,
                candles
            }),
        (any_market(), any_state(), reason).prop_map(|(market, state, reason)| MarketEvent::Status {
            market,
            state,
            reason
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn times_beyond_the_json_bound_round_trip_in_binary(
        venue in any::<u64>(),
        recv in any::<u64>(),
        time in any::<u64>(),
    ) {
        let meta = BookMeta { seq: None, venue_time_ms: Some(venue), recv_time_ms: Some(recv), verified: None };
        prop_assert_eq!(postcard::from_bytes::<BookMeta>(&binary(&meta)).unwrap(), meta);
        let trade = Trade { time_ms: time, ..trade() };
        prop_assert_eq!(postcard::from_bytes::<Trade>(&binary(&trade)).unwrap(), trade);
        let candle = Candle { open_time_ms: time, ..candle() };
        prop_assert_eq!(postcard::from_bytes::<Candle>(&binary(&candle)).unwrap(), candle);
    }


    #[test]
    fn events_round_trip_in_json(event in any_event()) {
        let text = json(&event);
        prop_assert!(text.starts_with(r#"{"type":""#), "{}", text);
        prop_assert_eq!(from_json::<MarketEvent>(&text), Ok(event.clone()));
        // The same value read through a generic JSON tree, as a JavaScript host would hand it over.
        let tree: serde_json::Value = serde_json::from_str(&text).unwrap();
        prop_assert_eq!(tree["market"].as_str(), Some(event.market().as_str()));
        prop_assert_eq!(serde_json::from_value::<MarketEvent>(tree).map_err(|e| e.to_string()), Ok(event));
    }

    #[test]
    fn deltas_round_trip_in_json(delta in any_delta()) {
        prop_assert_eq!(from_json::<L3Delta>(&json(&delta)), Ok(delta));
    }

    #[test]
    fn plain_values_round_trip_in_both_formats(
        order in any_order(),
        meta in any_meta(),
        trade in any_trade(),
        ticker in any_ticker(),
        candle in any_candle(),
        state in any_state(),
    ) {
        prop_assert_eq!(from_json::<L3Order>(&json(&order)), Ok(order));
        prop_assert_eq!(from_json::<BookMeta>(&json(&meta)), Ok(meta));
        prop_assert_eq!(from_json::<Trade>(&json(&trade)), Ok(trade));
        prop_assert_eq!(from_json::<Ticker>(&json(&ticker)), Ok(ticker));
        prop_assert_eq!(from_json::<Candle>(&json(&candle)), Ok(candle));
        prop_assert_eq!(from_json::<FeedState>(&json(&state)), Ok(state));

        prop_assert_eq!(postcard::from_bytes::<L3Order>(&binary(&order)).unwrap(), order);
        prop_assert_eq!(postcard::from_bytes::<BookMeta>(&binary(&meta)).unwrap(), meta);
        prop_assert_eq!(postcard::from_bytes::<Trade>(&binary(&trade)).unwrap(), trade);
        prop_assert_eq!(postcard::from_bytes::<Ticker>(&binary(&ticker)).unwrap(), ticker);
        prop_assert_eq!(postcard::from_bytes::<Candle>(&binary(&candle)).unwrap(), candle);
        prop_assert_eq!(postcard::from_bytes::<FeedState>(&binary(&state)).unwrap(), state);
    }
}

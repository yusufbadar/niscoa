//! Ticker and candle mapping, and four-hour aggregation.

mod common;

use common::*;
use niscoa_feed::Channel;
use niscoa_types::md::{Candle, FeedState, MarketEvent, Ticker};
use niscoa_types::{Amount, Price, Timeframe};

const H: u64 = 3_600_000;
const H4: u64 = 14_400_000;
/// A multiple of four hours.
const B: u64 = 1_796_500_800_000;

fn p(text: &str) -> Price {
    Price::parse(text).unwrap()
}

fn tickers(out: &niscoa_feed::Output) -> Vec<Ticker> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::Ticker { ticker, .. } => Some(*ticker),
            _ => None,
        })
        .collect()
}

fn candles(out: &niscoa_feed::Output) -> Vec<Candle> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::Candle { candle, .. } => Some(*candle),
            _ => None,
        })
        .collect()
}

fn candle(t: u64, tf: Timeframe, o: &str, h: &str, l: &str, c: &str, vol: &str) -> Candle {
    Candle {
        open_time_ms: t,
        timeframe: tf,
        open: p(o),
        high: p(h),
        low: p(l),
        close: p(c),
        volume: Amount::parse(vol).unwrap(),
    }
}

fn ticker_venue() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.connect();
    v.subscribed("ticker", 5, "tBTCUSD");
    v
}

#[test]
fn ticker_maps_the_eleven_fields() {
    let mut v = ticker_venue();
    let out = v.data(5, "[43801,9.99616983,43826,9.78832773,-3714,-0.07816479,43801,8546.80672249000001,47515,41310,1358182043000]");
    assert_eq!(kinds(&out), vec!["ticker", "status:live"]);
    assert_eq!(
        tickers(&out),
        vec![Ticker {
            bid: Some(p("43801")),
            ask: Some(p("43826")),
            last: Some(p("43801")),
            volume_24h: Amount::parse("8546.80672249").unwrap(),
            high_24h: Some(p("47515")),
            low_24h: Some(p("41310")),
            change_24h: Some(p("-3714")),
            change_24h_bps: Some(-782),
        }]
    );
}

#[test]
fn ticker_fields_that_do_not_parse_become_none_and_volume_zero() {
    let mut v = ticker_venue();
    let out = v.data(
        5,
        "[null,1,0.123456789,1,null,-0.07816479,\"x\",null,1e400,41310]",
    );
    assert_eq!(
        tickers(&out),
        vec![Ticker {
            bid: None,
            ask: None,
            last: None,
            volume_24h: Amount::ZERO,
            high_24h: None,
            low_24h: Some(p("41310")),
            change_24h: None,
            change_24h_bps: None,
        }]
    );
}

#[test]
fn ticker_bps_clamps_to_i32() {
    let mut v = ticker_venue();
    let out = v.data(5, "[1,1,1,1,1,1e300,1,1,1,1,0]");
    // 1e300 does not fit an i64 at scale 4: no basis points.
    assert_eq!(tickers(&out)[0].change_24h_bps, None);
    let out = v.data(5, "[1,1,1,1,1,1e10,1,1,1,1,0]");
    assert_eq!(tickers(&out)[0].change_24h_bps, Some(i32::MAX));
    let out = v.data(5, "[1,1,1,1,1,-1e10,1,1,1,1,0]");
    assert_eq!(tickers(&out)[0].change_24h_bps, Some(i32::MIN));
}

fn candle_venue(tf: Timeframe, key: &str) -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(tf)));
    v.connect();
    v.subscribed_candles(7, key);
    v
}

#[test]
fn candle_snapshot_is_oldest_first_with_ochl_mapped() {
    let mut v = candle_venue(Timeframe::M1, "trade:1m:tBTCUSD");
    let out = v.data(7, "[[1796509860000,43806,43788,43810,43781,0.06831744000000001],[1796509800000,43800,43806,43811,43790,1]]");
    assert_eq!(kinds(&out), vec!["candle_snapshot", "status:live"]);
    let MarketEvent::CandleSnapshot {
        timeframe, candles, ..
    } = &out.events[0]
    else {
        panic!()
    };
    assert_eq!(*timeframe, Timeframe::M1);
    assert_eq!(
        candles,
        &vec![
            candle(
                1796509800000,
                Timeframe::M1,
                "43800",
                "43811",
                "43790",
                "43806",
                "1"
            ),
            candle(
                1796509860000,
                Timeframe::M1,
                "43806",
                "43810",
                "43781",
                "43788",
                "0.06831744"
            ),
        ]
    );
}

#[test]
fn candle_updates_each_become_a_candle_event() {
    let mut v = candle_venue(Timeframe::M1, "trade:1m:tBTCUSD");
    v.data(7, "[[1796509860000,43806,43788,43810,43781,1]]");
    let out = v.data(7, "[1796509860000,43806,43790,43812,43781,1.5]");
    assert_eq!(
        candles(&out),
        vec![candle(
            1796509860000,
            Timeframe::M1,
            "43806",
            "43812",
            "43781",
            "43790",
            "1.5"
        )]
    );
    let out = v.data(
        7,
        "[[1796509920000,43790,43791,43791,43790,0.1],[1796509860000,43806,43790,43812,43781,1.6]]",
    );
    assert_eq!(candles(&out).len(), 2);
}

#[test]
fn empty_candle_snapshot_still_names_its_timeframe() {
    let mut v = candle_venue(Timeframe::D1, "trade:1D:tBTCUSD");
    let out = v.data(7, "[]");
    let MarketEvent::CandleSnapshot {
        timeframe, candles, ..
    } = &out.events[0]
    else {
        panic!()
    };
    assert_eq!((*timeframe, candles.len()), (Timeframe::D1, 0));
}

#[test]
fn h4_aggregates_four_hours_and_drops_the_partial_leading_bucket() {
    let mut v = candle_venue(Timeframe::H4, "trade:1h:tBTCUSD");
    // Newest first. Bucket B-H4 is partial (starts at its second hour) and is dropped.
    let hours = [
        (B + 4 * H, "10", "11", "12", "9", "1"),
        (B + 3 * H, "8", "10", "10", "8", "1"),
        (B + 2 * H, "7", "8", "9", "6", "0.5"),
        (B + H, "6", "7", "7", "5", "0.25"),
        (B, "5", "6", "6", "4", "0.25"),
        (B - H, "4", "5", "5", "3", "1"),
        (B - 2 * H, "3", "4", "4", "2", "1"),
        (B - 3 * H, "2", "3", "3", "1", "1"),
    ];
    let body: Vec<String> = hours
        .iter()
        .map(|(t, o, c, h, l, vol)| format!("[{t},{o},{c},{h},{l},{vol}]"))
        .collect();
    let out = v.data(7, &format!("[{}]", body.join(",")));
    let MarketEvent::CandleSnapshot {
        timeframe,
        candles: got,
        ..
    } = &out.events[0]
    else {
        panic!()
    };
    assert_eq!(*timeframe, Timeframe::H4);
    assert_eq!(
        got,
        &vec![
            candle(B, Timeframe::H4, "5", "10", "4", "10", "2"),
            candle(B + H4, Timeframe::H4, "10", "12", "9", "11", "1"),
        ]
    );

    // An update to the current hour updates the current four-hour candle only.
    let out = v.data(7, &format!("[{},10,13,14,9,2]", B + 4 * H));
    assert_eq!(
        candles(&out),
        vec![candle(B + H4, Timeframe::H4, "10", "14", "9", "13", "2")]
    );
    // A new hour in the same bucket.
    let out = v.data(7, &format!("[{},13,12,13,11,1]", B + 5 * H));
    assert_eq!(
        candles(&out),
        vec![candle(B + H4, Timeframe::H4, "10", "14", "9", "12", "3")]
    );
    // Nothing in one hour: no H1 events at all.
    assert!(
        out.events
            .iter()
            .all(|e| !matches!(e, MarketEvent::Candle { candle, .. } if candle.timeframe == Timeframe::H1))
    );
}

#[test]
fn h4_snapshot_starting_on_a_bucket_keeps_it() {
    let mut v = candle_venue(Timeframe::H4, "trade:1h:tBTCUSD");
    let out = v.data(7, &format!("[[{},2,3,3,1,1],[{},1,2,2,1,1]]", B + H, B));
    let MarketEvent::CandleSnapshot { candles: got, .. } = &out.events[0] else {
        panic!()
    };
    assert_eq!(got, &vec![candle(B, Timeframe::H4, "1", "3", "1", "3", "2")]);
}

#[test]
fn h4_and_h1_on_one_market_get_their_own_events() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H4)));
    v.connect();
    v.subscribed_candles(7, "trade:1h:tBTCUSD");
    let out = v.data(7, &format!("[[{},2,3,3,1,1],[{},1,2,2,1,1]]", B + H, B));
    let snaps: Vec<Timeframe> = out
        .events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::CandleSnapshot { timeframe, .. } => Some(*timeframe),
            _ => None,
        })
        .collect();
    assert_eq!(snaps, vec![Timeframe::H1, Timeframe::H4]);
    let out = v.data(7, &format!("[{},2,4,4,1,1]", B + H));
    let tfs: Vec<Timeframe> = candles(&out).iter().map(|c| c.timeframe).collect();
    assert_eq!(tfs, vec![Timeframe::H1, Timeframe::H4]);
}

#[test]
fn adding_h4_to_a_running_h1_stream_sends_an_h4_snapshot_at_once() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    v.connect();
    v.subscribed_candles(7, "trade:1h:tBTCUSD");
    v.data(7, &format!("[[{},2,3,3,1,1],[{},1,2,2,1,1]]", B + H, B));
    let out = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H4)));
    assert!(out.send.is_empty());
    assert_eq!(kinds(&out), vec!["candle_snapshot"]);
}

#[test]
fn a_market_without_a_book_is_live_after_its_first_data_and_stays_so() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Connecting));
    v.connect();
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Subscribing));
    v.subscribed("ticker", 5, "tBTCUSD");
    v.hb(5);
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Subscribing));
    v.data(5, "[1,1,1,1,1,1,1,1,1,1,0]");
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Live));
    // Another stream starting does not change the state.
    let out = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    assert!(statuses(&out).is_empty());
}

#[test]
fn adding_a_book_to_a_live_bookless_market_makes_it_subscribing_until_the_snapshot() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.connect();
    v.subscribed("ticker", 5, "tBTCUSD");
    v.data(5, "[1,1,1,1,1,1,1,1,1,1,0]");
    let out = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    assert_eq!(states(&out), vec![FeedState::Subscribing]);
    v.subscribed_book(6, "tBTCUSD");
    assert!(statuses(&v.data(5, "[1,1,1,1,1,1,1,1,1,1,0]")).is_empty());
    assert_eq!(
        kinds(&v.data(6, "[[1,1,1]]")),
        vec!["book_snapshot", "status:live"]
    );
}

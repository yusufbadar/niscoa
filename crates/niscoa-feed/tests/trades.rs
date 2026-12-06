//! Trades: snapshot order, `te` and `tu`, deduplication and the taker side.

mod common;

use common::*;
use niscoa_feed::Channel;
use niscoa_types::md::{FeedState, MarketEvent, Trade};
use niscoa_types::{Price, Qty, Side};

fn trade(id: u64, time_ms: u64, price: &str, qty: &str, taker_side: Side) -> Trade {
    Trade {
        id,
        time_ms,
        price: Price::parse(price).unwrap(),
        qty: Qty::parse(qty).unwrap(),
        taker_side,
    }
}

fn trades_of(out: &niscoa_feed::Output) -> Vec<Trade> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::Trade { trade, .. } => Some(*trade),
            _ => None,
        })
        .collect()
}

fn connected() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    v.subscribed("trades", 9, "tBTCUSD");
    v
}

const SNAP: &str =
    "[[3,1796509863380,-0.000915,43794],[2,1796509863000,0.5,43790],[1,1796509862000,7e-8,43780]]";

#[test]
fn snapshot_is_oldest_first_and_makes_a_bookless_market_live() {
    let mut v = connected();
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Subscribing));
    let out = v.data(9, SNAP);
    assert_eq!(kinds(&out), vec!["trade_snapshot", "status:live"]);
    let MarketEvent::TradeSnapshot { trades, .. } = &out.events[0] else {
        panic!()
    };
    assert_eq!(
        trades,
        &vec![
            trade(1, 1796509862000, "43780", "0.00000007", Side::Bid),
            trade(2, 1796509863000, "43790", "0.5", Side::Bid),
            trade(3, 1796509863380, "43794", "0.000915", Side::Ask),
        ]
    );
}

#[test]
fn te_makes_a_trade_and_tu_is_ignored() {
    let mut v = connected();
    v.data(9, SNAP);
    let out = v.tagged(9, "te", "[4,1796509872009,-0.00113109,43788]");
    assert_eq!(
        trades_of(&out),
        vec![trade(4, 1796509872009, "43788", "0.00113109", Side::Ask)]
    );
    let out = v.tagged(9, "tu", "[4,1796509872009,-0.00113109,43788]");
    assert!(out.events.is_empty());
    let out = v.tagged(9, "tu", "[5,1796509872010,1,43788]");
    assert!(out.events.is_empty());
}

#[test]
fn trades_are_deduplicated_against_the_snapshot_and_each_other() {
    let mut v = connected();
    v.data(9, SNAP);
    assert!(
        v.tagged(9, "te", "[3,1796509863380,-0.000915,43794]")
            .events
            .is_empty()
    );
    assert_eq!(
        trades_of(&v.tagged(9, "te", "[7,1796509872009,1,43788]")).len(),
        1
    );
    assert!(v.tagged(9, "te", "[7,1796509872009,1,43788]").events.is_empty());
    // Ids need not rise.
    assert_eq!(
        trades_of(&v.tagged(9, "te", "[6,1796509872010,1,43788]")).len(),
        1
    );
}

#[test]
fn a_trade_is_never_sent_twice_across_a_reconnect() {
    let mut v = connected();
    v.data(9, SNAP);
    v.tagged(9, "te", "[7,1796509872009,1,43788]");
    v.close();
    v.connect();
    v.subscribed("trades", 12, "tBTCUSD");
    let out = v.data(12, "[[8,1796509872100,1,43788],[7,1796509872009,1,43788]]");
    let MarketEvent::TradeSnapshot { trades, .. } = &out.events[0] else {
        panic!("{:?}", out.events)
    };
    assert_eq!(trades.iter().map(|t| t.id).collect::<Vec<_>>(), vec![7, 8]);
    assert!(v.tagged(12, "te", "[8,1796509872100,1,43788]").events.is_empty());
    assert!(v.tagged(12, "te", "[7,1796509872009,1,43788]").events.is_empty());
}

#[test]
fn te_before_the_snapshot_waits_for_it() {
    let mut v = connected();
    let out = v.tagged(9, "te", "[4,1796509872009,1,43788]");
    assert!(out.events.is_empty());
    let out = v.data(9, SNAP);
    assert_eq!(kinds(&out), vec!["trade_snapshot", "status:live", "trade"]);
    // A buffered trade that the snapshot already holds is dropped.
    let mut v = connected();
    v.tagged(9, "te", "[3,1796509863380,-0.000915,43794]");
    assert_eq!(kinds(&v.data(9, SNAP)), vec!["trade_snapshot", "status:live"]);
}

#[test]
fn a_malformed_trade_is_skipped() {
    let mut v = connected();
    v.data(9, SNAP);
    assert!(v.tagged(9, "te", r#"["x",1,1,1]"#).events.is_empty());
    assert!(v.tagged(9, "te", "[10,1,0,1]").events.is_empty());
    assert_eq!(trades_of(&v.tagged(9, "te", "[11,1,1,1,\"extra\"]")).len(), 1);
}

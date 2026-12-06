//! Raw book: snapshot, batches, removal, price moves, exact tokens, the checksum and frame shape.

mod common;

use common::*;
use niscoa_feed::{Channel, raw_book_checksum};
use niscoa_types::md::{BookMeta, FeedState, L3Delta, L3Order, MarketEvent};
use niscoa_types::{OrderId, Price, Qty, Side};

const SNAPSHOT: &str = "[[101,43782,0.5],[102,43777,7e-8],[201,43790,-0.25],[202,43795,-1.5]]";

fn order(id: u64, side: Side, price: &str, qty: &str) -> L3Order {
    L3Order {
        id: OrderId(id),
        side,
        price: Price::parse(price).unwrap(),
        qty: Qty::parse(qty).unwrap(),
    }
}

fn deltas(out: &niscoa_feed::Output) -> Vec<Vec<L3Delta>> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::BookBatch { deltas, .. } => Some(deltas.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn snapshot_keeps_venue_order_and_is_followed_by_live() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.now += 40;
    let out = v.data(17, SNAPSHOT);
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);
    let MarketEvent::BookSnapshot {
        market: m,
        meta,
        depth,
        orders,
    } = &out.events[0]
    else {
        panic!()
    };
    assert_eq!(m, &market("BTC-USD"));
    assert_eq!(*depth, Some(250));
    assert_eq!(
        *meta,
        BookMeta {
            seq: Some(1),
            venue_time_ms: Some(v.now),
            recv_time_ms: Some(v.now),
            verified: Some(false)
        }
    );
    assert_eq!(
        orders,
        &vec![
            order(101, Side::Bid, "43782", "0.5"),
            order(102, Side::Bid, "43777", "0.00000007"),
            order(201, Side::Ask, "43790", "0.25"),
            order(202, Side::Ask, "43795", "1.5"),
        ]
    );
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Live));
}

#[test]
fn empty_snapshot_is_an_empty_book() {
    let mut v = live_book(17, "[]");
    let out = v.data(17, "[[101,43782,0.5]]");
    assert_eq!(kinds(&out), vec!["book_batch"]);
}

#[test]
fn every_later_frame_is_one_batch_even_with_one_entry() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, "[[103,43781,0.023],[201,0,-1]]");
    assert_eq!(
        deltas(&out),
        vec![vec![
            L3Delta::Set(order(103, Side::Bid, "43781", "0.023")),
            L3Delta::Remove {
                id: OrderId(201),
                side: Side::Ask
            },
        ]]
    );
    let out = v.data(17, "[[104,43796,-2]]");
    assert_eq!(
        deltas(&out),
        vec![vec![L3Delta::Set(order(104, Side::Ask, "43796", "2"))]]
    );
    // Without BULK_UPDATES a single entry arrives flat.
    let out = v.data(17, "[105,43700,1]");
    assert_eq!(
        deltas(&out),
        vec![vec![L3Delta::Set(order(105, Side::Bid, "43700", "1"))]]
    );
}

#[test]
fn removal_takes_its_side_from_the_amount_sign() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, "[[101,0,1],[202,0,-1]]");
    assert_eq!(
        deltas(&out),
        vec![vec![
            L3Delta::Remove {
                id: OrderId(101),
                side: Side::Bid
            },
            L3Delta::Remove {
                id: OrderId(202),
                side: Side::Ask
            },
        ]]
    );
}

#[test]
fn a_known_id_with_a_new_price_moves_the_order() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, "[[101,43760,0.5]]");
    assert_eq!(
        deltas(&out),
        vec![vec![L3Delta::Set(order(101, Side::Bid, "43760", "0.5"))]]
    );
    // Now 102 is the best bid: the checksum must see the move.
    let sum = raw_book_checksum(
        &[(OrderId(102), "7e-8"), (OrderId(101), "0.5")],
        &[(OrderId(201), "-0.25"), (OrderId(202), "-1.5")],
    );
    v.cs(17, sum);
    let out = v.data(17, "[[103,43700,1]]");
    assert_eq!(batch_metas(&out)[0].verified, Some(true));
}

#[test]
fn exponent_tokens_parse_exactly_and_feed_the_checksum_verbatim() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, "[[106,43701,1e-8],[207,43799,-5.9e-7]]");
    assert_eq!(
        deltas(&out),
        vec![vec![
            L3Delta::Set(order(106, Side::Bid, "43701", "0.00000001")),
            L3Delta::Set(order(207, Side::Ask, "43799", "0.00000059")),
        ]]
    );
    let sum = raw_book_checksum(
        &[
            (OrderId(101), "0.5"),
            (OrderId(102), "7e-8"),
            (OrderId(106), "1e-8"),
        ],
        &[
            (OrderId(201), "-0.25"),
            (OrderId(202), "-1.5"),
            (OrderId(207), "-5.9e-7"),
        ],
    );
    let out = v.cs(17, sum);
    assert!(out.events.is_empty() && out.send.is_empty());
    assert_eq!(batch_metas(&v.data(17, "[[108,1,1]]"))[0].verified, Some(true));
}

#[test]
fn equal_prices_rank_by_ascending_id_in_the_checksum() {
    let mut v = live_book(17, "[[300,100,1],[200,100,2],[400,101,-1],[350,101,-3]]");
    let sum = raw_book_checksum(
        &[(OrderId(200), "2"), (OrderId(300), "1")],
        &[(OrderId(350), "-3"), (OrderId(400), "-1")],
    );
    v.cs(17, sum);
    assert_eq!(batch_metas(&v.data(17, "[]"))[0].verified, Some(true));
}

#[test]
fn checksum_covers_only_the_best_25_per_side() {
    let mut entries = Vec::new();
    for i in 0..30u64 {
        entries.push(format!("[{},{},1]", 1000 + i, 500 - i));
        entries.push(format!("[{},{},-1]", 2000 + i, 600 + i));
    }
    let mut v = live_book(17, &format!("[{}]", entries.join(",")));
    let bids: Vec<(OrderId, &str)> = (0..25).map(|i| (OrderId(1000 + i), "1")).collect();
    let asks: Vec<(OrderId, &str)> = (0..25).map(|i| (OrderId(2000 + i), "-1")).collect();
    v.cs(17, raw_book_checksum(&bids, &asks));
    assert_eq!(batch_metas(&v.data(17, "[]"))[0].verified, Some(true));
}

#[test]
fn checksum_mismatch_resyncs_the_book() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.cs(17, 12345);
    assert_eq!(
        statuses(&out),
        vec![(
            "BTC-USD".to_owned(),
            FeedState::Resyncing,
            Some("checksum_mismatch".to_owned())
        )]
    );
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );

    // Frames still in flight on the old channel are dropped.
    assert!(v.data(17, "[[110,43700,1]]").events.is_empty());

    let out = v.unsubscribed(17);
    assert_eq!(out.send, vec![book_frame("tBTCUSD")]);
    v.subscribed_book(23, "tBTCUSD");
    let out = v.data(23, "[[101,43782,0.5]]");
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);
    // The new snapshot starts unverified.
    assert_eq!(batch_metas(&v.data(23, "[]"))[0].verified, Some(false));
    v.cs(23, raw_book_checksum(&[(OrderId(101), "0.5")], &[]));
    assert_eq!(batch_metas(&v.data(23, "[]"))[0].verified, Some(true));
}

#[test]
fn checksum_before_snapshot_is_ignored() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    let out = v.cs(17, 99);
    assert!(out.events.is_empty() && out.send.is_empty());
}

#[test]
fn an_inexact_amount_closes_the_market() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, "[[109,43700,0.000000001]]");
    assert_eq!(kinds(&out), vec!["status:closed"]);
    assert_eq!(statuses(&out)[0].2.as_deref(), Some("unsupported_precision"));
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );
    assert_eq!(v.session.subscription_count(), 0);
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Closed));
}

#[test]
fn an_unrepresentable_price_in_the_snapshot_closes_every_channel_of_the_market() {
    let mut v = Venue::with_default();
    v.subscribe(sub("CH-BTC", "tCH100:BTC", Channel::Book));
    v.subscribe(sub("CH-BTC", "tCH100:BTC", Channel::Trades));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.connect();
    v.subscribed_book(30, "tCH100:BTC");
    v.subscribed("trades", 31, "tCH100:BTC");
    v.subscribed("ticker", 32, "tBTCUSD");
    let out = v.data(30, "[[1,0.00012345678912345,1]]");
    assert_eq!(kinds(&out), vec!["status:closed"]);
    let mut sent = out.send.clone();
    sent.sort();
    assert_eq!(
        sent,
        vec![
            r#"{"event":"unsubscribe","chanId":30}"#.to_owned(),
            r#"{"event":"unsubscribe","chanId":31}"#.to_owned()
        ]
    );
    assert_eq!(v.session.subscription_count(), 1);
}

#[test]
fn an_inexact_trade_amount_closes_the_market() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    v.subscribed("trades", 9, "tBTCUSD");
    v.data(9, "[[1,1796509863380,0.000915,43794]]");
    let out = v.tagged(9, "te", "[2,1796509863390,0.00013063357282821686,43794]");
    assert_eq!(kinds(&out), vec!["status:closed"]);
    assert_eq!(statuses(&out)[0].2.as_deref(), Some("unsupported_precision"));
}

#[test]
fn a_heartbeat_before_its_subscribed_reply_is_ignored() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    let out = v.hb(17);
    assert!(out.events.is_empty() && out.send.is_empty());
    v.subscribed_book(17, "tBTCUSD");
    let out = v.data(17, SNAPSHOT);
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);
    assert_eq!(v.session.reconnect_delay_ms(), None);
}

#[test]
fn frames_for_unknown_channels_are_ignored() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(99, "[[1,2,3]]");
    assert!(out.events.is_empty() && out.send.is_empty());
}

#[test]
fn extra_trailing_fields_are_ignored() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.text(r#"{"event":"subscribed","channel":"book","chanId":17,"symbol":"tBTCUSD","prec":"R0","freq":"F0","len":"250","subId":1,"pair":"BTCUSD","future":[1,2]}"#);
    let (seq, ts) = v.next_seq();
    let out = v.text(&format!(
        "[17,[[101,43782,0.5,\"x\",9],[201,43790,-0.25,null]],{seq},{ts},\"extra\",[1]]"
    ));
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);
    let (seq, ts) = v.next_seq();
    let out = v.text(&format!("[17,\"hb\",{seq},{ts},42]"));
    assert!(out.events.is_empty());
    let (seq, ts) = v.next_seq();
    let sum = raw_book_checksum(&[(OrderId(101), "0.5")], &[(OrderId(201), "-0.25")]);
    v.text(&format!("[17,\"cs\",{sum},{seq},{ts},0]"));
    assert_eq!(batch_metas(&v.data(17, "[]"))[0].verified, Some(true));
    assert_eq!(v.session.reconnect_delay_ms(), None);
}

#[test]
fn a_malformed_book_frame_resyncs_the_book() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.data(17, r#"[["x",1,1]]"#);
    assert_eq!(kinds(&out), vec!["status:resyncing"]);
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );
}

#[test]
fn a_flat_first_frame_is_not_a_snapshot() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    // A snapshot is always a list of entries. One entry on its own is an update.
    let out = v.data(17, "[101,43782,0.5]");
    assert_eq!(kinds(&out), vec!["status:resyncing"]);
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );
}

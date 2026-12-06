//! Handshake order, subscribe frames, the subscription limit and subscription bookkeeping.

mod common;

use common::*;
use niscoa_feed::{Channel, FeedError, MAX_SUBSCRIPTIONS, Output, SessionConfig};
use niscoa_types::Timeframe;
use niscoa_types::md::FeedState;

#[test]
fn subscribe_before_open_sends_nothing_and_reports_connecting() {
    let mut v = Venue::with_default();
    let out = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    assert!(out.send.is_empty());
    assert_eq!(states(&out), vec![FeedState::Connecting]);
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Connecting));
    assert_eq!(v.session.state(&market("ETH-USD")), None);
}

#[test]
fn handshake_waits_for_info_then_conf_then_subscribes() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    assert!(v.open().send.is_empty());

    let out = v.text(INFO);
    assert_eq!(out.send, vec![CONF_FRAME.to_owned()]);

    let out = v.text(CONF_OK);
    assert_eq!(out.send, vec![book_frame("tBTCUSD")]);
    assert_eq!(states(&out), vec![FeedState::Subscribing]);
}

#[test]
fn data_before_conf_reply_is_ignored_and_nothing_is_subscribed_early() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.open();
    let out = v.text(r#"{"event":"conf","status":"OK","flags":537100288}"#);
    assert!(
        out.send.is_empty(),
        "conf reply before info must not trigger subscribes"
    );
    let out = v.text(INFO);
    assert_eq!(out.send, vec![CONF_FRAME.to_owned()]);
}

#[test]
fn info_in_maintenance_does_not_send_conf_and_asks_for_reconnect() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.open();
    let out = v.text(r#"{"event":"info","version":2,"platform":{"status":0}}"#);
    assert!(out.send.is_empty());
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
}

#[test]
fn subscribe_frames_for_each_channel() {
    let mut v = Venue::new(SessionConfig {
        book_len: 25,
        ..SessionConfig::default()
    });
    v.connect();
    let cases = [
        (
            sub("BTC-USD", "tBTCUSD", Channel::Book),
            r#"{"event":"subscribe","channel":"book","symbol":"tBTCUSD","prec":"R0","len":"25"}"#,
        ),
        (
            sub("BTC-USD", "tBTCUSD", Channel::Trades),
            r#"{"event":"subscribe","channel":"trades","symbol":"tBTCUSD"}"#,
        ),
        (
            sub("DOGE-USD", "tDOGE:USD", Channel::Ticker),
            r#"{"event":"subscribe","channel":"ticker","symbol":"tDOGE:USD"}"#,
        ),
        (
            sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::M1)),
            r#"{"event":"subscribe","channel":"candles","key":"trade:1m:tBTCUSD"}"#,
        ),
        (
            sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::D1)),
            r#"{"event":"subscribe","channel":"candles","key":"trade:1D:tBTCUSD"}"#,
        ),
        (
            sub("ETH-USD", "tETHUSD", Channel::Candles(Timeframe::H4)),
            r#"{"event":"subscribe","channel":"candles","key":"trade:1h:tETHUSD"}"#,
        ),
    ];
    for (s, frame) in cases {
        let out = v.subscribe(s);
        assert_eq!(out.send, vec![frame.to_owned()]);
    }
}

#[test]
fn default_book_len_is_250() {
    let mut v = Venue::with_default();
    v.connect();
    let out = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    assert_eq!(out.send, vec![book_frame("tBTCUSD")]);
}

#[test]
fn h1_and_h4_of_one_market_share_one_wire_subscription() {
    let mut v = Venue::with_default();
    v.connect();
    let first = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    assert_eq!(first.send.len(), 1);
    let second = v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H4)));
    assert!(second.send.is_empty());
    assert_eq!(v.session.subscription_count(), 2);
}

#[test]
fn the_26th_subscription_is_refused_and_sends_nothing() {
    let mut v = Venue::with_default();
    v.connect();
    let tfs = [
        Timeframe::M1,
        Timeframe::M5,
        Timeframe::M15,
        Timeframe::M30,
        Timeframe::H1,
    ];
    let mut n = 0;
    'outer: for m in 0..10 {
        let market_text = format!("A{m}-USD");
        let symbol = format!("tA{m}USD");
        for ch in [Channel::Book, Channel::Trades, Channel::Ticker]
            .into_iter()
            .chain(tfs.map(Channel::Candles))
        {
            if n == MAX_SUBSCRIPTIONS {
                break 'outer;
            }
            v.subscribe(sub(&market_text, &symbol, ch));
            n += 1;
        }
    }
    assert_eq!(v.session.subscription_count(), 25);
    let mut out = Output::default();
    let err = v
        .session
        .subscribe(sub("Z-USD", "tZUSD", Channel::Ticker), v.now, &mut out);
    assert_eq!(err, Err(FeedError::SubscriptionLimit));
    assert_eq!(out, Output::default());
    assert_eq!(v.session.subscription_count(), 25);
}

#[test]
fn duplicate_subscription_is_refused() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    let mut out = Output::default();
    assert_eq!(
        v.session
            .subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book), v.now, &mut out),
        Err(FeedError::AlreadySubscribed)
    );
    // Another market on the same symbol and channel would collide on the wire.
    assert_eq!(
        v.session
            .subscribe(sub("XBT-USD", "tBTCUSD", Channel::Book), v.now, &mut out),
        Err(FeedError::AlreadySubscribed)
    );
    assert_eq!(out, Output::default());
}

#[test]
fn invalid_symbols_are_refused() {
    let mut v = Venue::with_default();
    for bad in [
        "",
        "t",
        "tbtcusd",
        "BTCUSD",
        "fUSD",
        "tBTC:",
        "t:USD",
        "tBTC\"USD",
        "tA:B:C",
        "tBTC USD",
    ] {
        let mut out = Output::default();
        assert_eq!(
            v.session
                .subscribe(sub("BTC-USD", bad, Channel::Ticker), v.now, &mut out),
            Err(FeedError::InvalidSymbol),
            "{bad:?}"
        );
    }
    let mut out = Output::default();
    assert_eq!(
        v.session
            .subscribe(sub("DOGE-USD", "tDOGE:USD", Channel::Ticker), v.now, &mut out),
        Ok(())
    );
    assert_eq!(
        v.session
            .subscribe(sub("BTC-UST", "tBTCF0:USTF0", Channel::Ticker), v.now, &mut out),
        Ok(())
    );
}

#[test]
fn unsubscribe_sends_the_channel_id_and_closes_a_market_with_nothing_left() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.subscribed("trades", 18, "tBTCUSD");

    let mut out = Output::default();
    v.session
        .unsubscribe(&market("BTC-USD"), Channel::Book, v.now, &mut out)
        .unwrap();
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );
    assert_eq!(v.session.subscription_count(), 1);
    assert!(states(&out).iter().all(|s| *s != FeedState::Closed));

    let mut out = Output::default();
    v.session
        .unsubscribe(&market("BTC-USD"), Channel::Trades, v.now, &mut out)
        .unwrap();
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":18}"#.to_owned()]
    );
    assert_eq!(states(&out), vec![FeedState::Closed]);
    assert_eq!(v.session.subscription_count(), 0);

    let mut out = Output::default();
    assert_eq!(
        v.session
            .unsubscribe(&market("BTC-USD"), Channel::Trades, v.now, &mut out),
        Err(FeedError::NotSubscribed)
    );
}

#[test]
fn unsubscribe_before_the_subscribed_reply_unsubscribes_when_it_arrives() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.connect();
    let mut out = Output::default();
    v.session
        .unsubscribe(&market("BTC-USD"), Channel::Ticker, v.now, &mut out)
        .unwrap();
    assert!(out.send.is_empty());
    let out = v.subscribed("ticker", 40, "tBTCUSD");
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":40}"#.to_owned()]
    );
    // Data on the dying channel is not delivered.
    let out = v.data(40, "[1,1,2,1,0,0,1,10,2,1,0]");
    assert!(out.events.is_empty());
}

#[test]
fn a_subscribe_error_closes_the_market_and_drops_the_subscription() {
    let mut v = Venue::with_default();
    v.subscribe(sub("FOO-BAR", "tFOOBAR", Channel::Book));
    v.connect();
    let out = v.text(
        r#"{"channel":"book","symbol":"tFOOBAR","prec":"R0","len":"250","event":"error","msg":"symbol: invalid","code":10300,"pair":"FOOBAR"}"#,
    );
    assert_eq!(states(&out), vec![FeedState::Closed]);
    assert_eq!(v.session.subscription_count(), 0);
}

#[test]
fn a_dup_error_is_ignored() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    let out = v.text(
        r#"{"channel":"trades","symbol":"tBTCUSD","event":"error","msg":"subscribe: dup","code":10301,"chanId":10,"pair":"BTCUSD"}"#,
    );
    assert!(out.events.is_empty());
    assert_eq!(v.session.subscription_count(), 1);
}

#[test]
fn ping_is_sent_when_nothing_was_sent_for_ping_ms() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.connect(); // sends conf and the subscribe frame at T0
    v.subscribed("ticker", 5, "tBTCUSD");
    assert!(v.tick(10_000).send.is_empty());
    v.hb(5);
    assert!(v.tick(9_999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![r#"{"event":"ping","cid":1}"#.to_owned()]);
    v.hb(5);
    assert!(v.tick(10_000).send.is_empty());
    v.hb(5);
    assert_eq!(
        v.tick(10_000).send,
        vec![r#"{"event":"ping","cid":2}"#.to_owned()]
    );
}

#[test]
fn no_ping_before_the_socket_is_open() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    assert!(v.tick(60_000).send.is_empty());
}

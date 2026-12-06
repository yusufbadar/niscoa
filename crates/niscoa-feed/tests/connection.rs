//! Sequence gaps, stalls, info codes, reconnect and backoff.

mod common;

use common::*;
use niscoa_feed::{Channel, SessionConfig};
use niscoa_types::md::FeedState;

const SNAPSHOT: &str = "[[101,43782,0.5],[201,43790,-0.25]]";

/// A live book market and a live ticker-only market on one connection.
fn two_markets() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("ETH-USD", "tETHUSD", Channel::Ticker));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.subscribed("ticker", 18, "tETHUSD");
    v.data(17, SNAPSHOT);
    v.data(18, "[1,1,1,1,1,1,1,1,1,1,0]");
    v
}

#[test]
fn a_sequence_gap_resyncs_every_book_and_asks_for_reconnect() {
    let mut v = two_markets();
    assert_eq!(v.session.reconnect_delay_ms(), None);
    v.seq += 1; // the venue skips one
    let out = v.hb(17);
    let st = statuses(&out);
    assert!(
        st.contains(&(
            "BTC-USD".to_owned(),
            FeedState::Resyncing,
            Some("sequence_gap".to_owned())
        )),
        "{st:?}"
    );
    // A market without a book is never Resyncing.
    assert!(
        st.iter()
            .all(|(m, s, _)| !(m == "ETH-USD" && *s == FeedState::Resyncing))
    );
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
    // The connection is suspect: no more data comes out of it.
    assert!(v.data(17, "[[102,43781,1]]").events.is_empty());
}

#[test]
fn sequence_counts_heartbeats_checksums_and_unknown_channels() {
    let mut v = two_markets();
    v.hb(17);
    v.hb(99);
    v.cs(
        17,
        niscoa_feed::raw_book_checksum(
            &[(niscoa_types::OrderId(101), "0.5")],
            &[(niscoa_types::OrderId(201), "-0.25")],
        ),
    );
    v.tagged(18, "te", "[1,1,1,1]");
    v.data(17, "[]");
    assert_eq!(v.session.reconnect_delay_ms(), None);
}

#[test]
fn a_stall_makes_every_market_stale_and_asks_for_reconnect() {
    let mut v = two_markets();
    assert!(states(&v.tick(29_999)).is_empty());
    let out = v.tick(1);
    let mut st = statuses(&out);
    st.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        st.iter().map(|(m, s, _)| (m.as_str(), *s)).collect::<Vec<_>>(),
        vec![("BTC-USD", FeedState::Stale), ("ETH-USD", FeedState::Stale)]
    );
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
}

#[test]
fn any_frame_resets_the_stall_timer() {
    let mut v = two_markets();
    v.tick(20_000);
    v.hb(17);
    assert!(states(&v.tick(20_000)).is_empty());
    assert_eq!(v.session.reconnect_delay_ms(), None);
}

#[test]
fn failed_connects_double_the_delay_to_the_cap() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    let mut delays = Vec::new();
    // A connect that fails never reaches on_open: the caller reports each one with on_close.
    for _ in 0..7 {
        let out = v.close();
        delays.push(v.session.reconnect_delay_ms());
        assert!(out.send.is_empty());
        v.now += 100;
    }
    assert_eq!(
        delays,
        [1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]
            .map(Some)
            .to_vec()
    );
}

#[test]
fn a_zero_minimum_backoff_still_grows() {
    let mut v = Venue::new(SessionConfig {
        backoff_min_ms: 0,
        ..SessionConfig::default()
    });
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    let delays: Vec<_> = (0..3)
        .map(|_| {
            v.close();
            v.session.reconnect_delay_ms()
        })
        .collect();
    assert_eq!(delays, [1, 2, 4].map(Some).to_vec());
}

#[test]
fn a_zero_ping_interval_does_not_ping_on_every_tick() {
    let mut v = Venue::new(SessionConfig {
        ping_ms: 0,
        ..SessionConfig::default()
    });
    v.connect();
    assert!(v.tick(500).send.is_empty());
    assert_eq!(v.tick(500).send.len(), 1);
}

#[test]
fn sockets_that_open_and_close_again_double_the_delay_to_the_cap() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    let mut delays = Vec::new();
    for _ in 0..7 {
        let out = v.close();
        delays.push(v.session.reconnect_delay_ms());
        assert!(out.send.is_empty());
        v.now += 100;
        v.open(); // the socket opens and drops before the handshake
        assert_eq!(v.session.reconnect_delay_ms(), None);
    }
    assert_eq!(
        delays,
        [1_000, 2_000, 4_000, 8_000, 16_000, 30_000, 30_000]
            .map(Some)
            .to_vec()
    );
}

#[test]
fn close_after_a_requested_reconnect_does_not_double_again() {
    let mut v = two_markets();
    v.tick(30_000); // stall
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
    let out = v.close();
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
    let mut st = statuses(&out);
    st.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        st.iter().map(|(m, s, _)| (m.as_str(), *s)).collect::<Vec<_>>(),
        vec![
            ("BTC-USD", FeedState::Connecting),
            ("ETH-USD", FeedState::Connecting)
        ]
    );
    v.open();
    v.close();
    assert_eq!(v.session.reconnect_delay_ms(), Some(2_000));
}

fn keep_alive(v: &mut Venue, total_ms: u64) {
    let mut t = 0;
    while t < total_ms {
        v.tick(1_000);
        v.hb(17);
        t += 1_000;
    }
}

#[test]
fn backoff_returns_to_the_minimum_after_60_s_all_live() {
    let mut v = Venue::new(SessionConfig {
        backoff_min_ms: 500,
        ..SessionConfig::default()
    });
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    for _ in 0..3 {
        v.close();
        v.open();
    }
    v.close();
    assert_eq!(v.session.reconnect_delay_ms(), Some(4_000));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.data(17, SNAPSHOT);
    keep_alive(&mut v, 59_000);
    v.close();
    assert_eq!(v.session.reconnect_delay_ms(), Some(8_000), "59 s is not enough");
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.data(17, SNAPSHOT);
    keep_alive(&mut v, 60_000);
    v.close();
    assert_eq!(v.session.reconnect_delay_ms(), Some(500));
}

#[test]
fn reconnect_subscribes_everything_again_and_streams_restart_with_snapshots() {
    let mut v = two_markets();
    v.close();
    let out = v.connect();
    assert_eq!(out.send.len(), 3, "{:?}", out.send);
    assert_eq!(out.send[0], CONF_FRAME);
    assert!(out.send.contains(&book_frame("tBTCUSD")));
    assert!(
        out.send
            .contains(&r#"{"event":"subscribe","channel":"ticker","symbol":"tETHUSD"}"#.to_owned())
    );
    // Frames for the old channel ids mean nothing now.
    assert!(v.data(17, "[[1,2,3]]").events.is_empty());
    v.subscribed_book(41, "tBTCUSD");
    assert_eq!(kinds(&v.data(41, SNAPSHOT)), vec!["book_snapshot", "status:live"]);
    assert_eq!(v.session.reconnect_delay_ms(), None);
}

#[test]
fn info_20051_asks_for_reconnect() {
    let mut v = two_markets();
    v.text(r#"{"event":"info","code":20051,"msg":"Stopping. Please try to reconnect"}"#);
    assert_eq!(v.session.reconnect_delay_ms(), Some(1_000));
}

#[test]
fn info_20060_pauses_until_20061_resubscribes_everything() {
    let mut v = two_markets();
    let out = v.text(r#"{"event":"info","code":20060,"msg":"Entering in Maintenance mode"}"#);
    assert_eq!(states(&out), vec![FeedState::Stale, FeedState::Stale]);
    assert!(v.data(17, "[[102,43781,1]]").events.is_empty());
    assert!(v.data(18, "[1,1,1,1,1,1,1,1,1,1,0]").events.is_empty());
    assert_eq!(v.session.reconnect_delay_ms(), None);

    let out = v.text(r#"{"event":"info","code":20061,"msg":"Maintenance ended"}"#);
    let mut sent = out.send.clone();
    sent.sort();
    assert_eq!(
        sent,
        vec![
            r#"{"event":"unsubscribe","chanId":17}"#.to_owned(),
            r#"{"event":"unsubscribe","chanId":18}"#.to_owned()
        ]
    );
    assert_eq!(states(&out), vec![FeedState::Subscribing, FeedState::Subscribing]);
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    let out = v.text(r#"{"event":"error","msg":"unsubscribe: invalid","chanId":18,"code":10400}"#);
    assert_eq!(
        out.send,
        vec![r#"{"event":"subscribe","channel":"ticker","symbol":"tETHUSD"}"#.to_owned()]
    );
    v.subscribed_book(50, "tBTCUSD");
    assert_eq!(kinds(&v.data(50, SNAPSHOT)), vec!["book_snapshot", "status:live"]);
}

#[test]
fn opening_a_new_socket_while_live_reports_connecting_first() {
    let mut v = two_markets();
    v.text(r#"{"event":"info","code":20051,"msg":"Stopping. Please try to reconnect"}"#);
    // The caller acts on the delay and opens a new socket without calling on_close.
    let out = v.open();
    let mut st = statuses(&out);
    st.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        st,
        vec![
            (
                "BTC-USD".to_owned(),
                FeedState::Connecting,
                Some("reconnecting".to_owned())
            ),
            (
                "ETH-USD".to_owned(),
                FeedState::Connecting,
                Some("reconnecting".to_owned())
            ),
        ]
    );
    // After on_close nothing more is reported.
    v.close();
    assert!(statuses(&v.open()).is_empty());
}

#[test]
fn a_book_the_venue_unsubscribes_is_resynced() {
    let mut v = two_markets();
    let out = v.unsubscribed(17);
    assert_eq!(
        statuses(&out),
        vec![(
            "BTC-USD".to_owned(),
            FeedState::Resyncing,
            Some("venue_unsubscribed".to_owned())
        )]
    );
    assert_eq!(out.send, vec![book_frame("tBTCUSD")]);
    // Frames for the old id mean nothing now.
    assert!(v.data(17, "[[102,43781,1]]").events.is_empty());
    v.subscribed_book(30, "tBTCUSD");
    assert_eq!(kinds(&v.data(30, SNAPSHOT)), vec!["book_snapshot", "status:live"]);
}

#[test]
fn a_ticker_the_venue_unsubscribes_is_subscribed_again() {
    let mut v = two_markets();
    let out = v.unsubscribed(18);
    assert_eq!(
        statuses(&out),
        vec![(
            "ETH-USD".to_owned(),
            FeedState::Subscribing,
            Some("venue_unsubscribed".to_owned())
        )]
    );
    assert_eq!(
        out.send,
        vec![r#"{"event":"subscribe","channel":"ticker","symbol":"tETHUSD"}"#.to_owned()]
    );
    v.subscribed("ticker", 31, "tETHUSD");
    assert_eq!(
        kinds(&v.data(31, "[1,1,1,1,1,1,1,1,1,1,0]")),
        vec!["ticker", "status:live"]
    );
}

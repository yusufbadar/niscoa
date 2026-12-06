//! Regression tests for the security audit, run 1: frame and token caps, fail-closed gaps,
//! chanId reuse, checksum resync backoff, info codes before the handshake, per-frame count caps,
//! a resync hold under a clock that steps back, backoff for each cause of a book resubscribe, and
//! no backoff on any other channel.

mod common;

use common::*;
use niscoa_feed::{Channel, MAX_FRAME_BYTES, raw_book_checksum};
use niscoa_types::md::{Candle, FeedState, MarketEvent};
use niscoa_types::{Amount, OrderId, Timeframe};

const SNAPSHOT: &str = "[[101,43782,0.5],[201,43790,-0.25]]";

/// The longest amount or price token a book entry may carry.
const TOKEN_CAP: usize = 64;

fn good_checksum() -> i32 {
    raw_book_checksum(&[(OrderId(101), "0.5")], &[(OrderId(201), "-0.25")])
}

fn resyncing(reason: &str) -> Vec<(String, FeedState, Option<String>)> {
    vec![(
        "BTC-USD".to_owned(),
        FeedState::Resyncing,
        Some(reason.to_owned()),
    )]
}

/// `[chan,<body>,SEQ,TS]` padded with JSON whitespace to exactly `len` bytes.
fn padded(v: &mut Venue, chan: u64, body: &str, len: usize) -> String {
    let (seq, ts) = v.next_seq();
    let mut frame = format!("[{chan},{body},{seq},{ts}");
    let room = len - frame.len() - 1;
    frame.push_str(&" ".repeat(room));
    frame.push(']');
    assert_eq!(frame.len(), len);
    frame
}

// ---- lead 3: the frame length cap ------------------------------------------------------------

#[test]
fn a_frame_longer_than_the_cap_is_dropped_unread() {
    let mut v = live_book(17, SNAPSHOT);
    let frame = padded(&mut v, 17, "[[103,43781,1]]", MAX_FRAME_BYTES + 1);
    let out = v.text(&frame);
    assert!(out.events.is_empty() && out.send.is_empty(), "{out:?}");
    // The venue counted the dropped frame, so the next one shows the gap.
    let out = v.hb(17);
    assert_eq!(statuses(&out), resyncing("sequence_gap"));
    assert!(v.session.reconnect_delay_ms().is_some());
}

#[test]
fn a_frame_at_the_cap_is_read() {
    let mut v = live_book(17, SNAPSHOT);
    let frame = padded(&mut v, 17, "[[103,43781,1]]", MAX_FRAME_BYTES);
    assert_eq!(kinds(&v.text(&frame)), vec!["book_batch"]);
}

#[test]
fn the_widest_snapshot_the_session_accepts_fits_under_the_cap() {
    // MAX_ORDERS entries with 20-digit ids and both tokens at the cap.
    const MAX_ORDERS: u64 = 10_000;
    let token = |head: &str| format!("{head}.{}", "0".repeat(TOKEN_CAP - head.len() - 1));
    let price = token("43782");
    let bid = token("1");
    let ask = token("-1");
    assert_eq!(
        (price.len(), bid.len(), ask.len()),
        (TOKEN_CAP, TOKEN_CAP, TOKEN_CAP)
    );
    let entries: Vec<String> = (0..MAX_ORDERS)
        .map(|i| {
            let amount = if i % 2 == 0 { &bid } else { &ask };
            format!("[{},{price},{amount}]", 10_000_000_000_000_000_000 + i)
        })
        .collect();
    let body = format!("[{}]", entries.join(","));

    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    let (seq, ts) = v.next_seq();
    let frame = format!("[17,{body},{seq},{ts}]");
    assert!(frame.len() <= MAX_FRAME_BYTES, "{} bytes", frame.len());
    let out = v.text(&frame);
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);
    let MarketEvent::BookSnapshot { orders, .. } = &out.events[0] else {
        panic!()
    };
    assert_eq!(orders.len(), 10_000);
}

// ---- lead 4: the amount token cap ------------------------------------------------------------

#[test]
fn an_amount_token_longer_than_the_cap_is_refused_before_the_mirror() {
    let mut v = live_book(17, SNAPSHOT);
    let long = format!("1.{}", "0".repeat(TOKEN_CAP - 1));
    assert_eq!(long.len(), TOKEN_CAP + 1);
    let out = v.data(17, &format!("[[103,43781,{long}]]"));
    assert_eq!(kinds(&out), vec!["status:resyncing"]);
    assert_eq!(statuses(&out), resyncing("malformed_frame"));
    assert_eq!(
        out.send,
        vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()]
    );
}

#[test]
fn an_amount_token_at_the_cap_is_kept_verbatim_for_the_checksum() {
    let mut v = live_book(17, SNAPSHOT);
    let token = format!("1.{}", "0".repeat(TOKEN_CAP - 2));
    assert_eq!(token.len(), TOKEN_CAP);
    assert_eq!(
        kinds(&v.data(17, &format!("[[103,43781,{token}]]"))),
        vec!["book_batch"]
    );
    let sum = raw_book_checksum(
        &[(OrderId(101), "0.5"), (OrderId(103), token.as_str())],
        &[(OrderId(201), "-0.25")],
    );
    assert!(v.cs(17, sum).events.is_empty());
    assert_eq!(batch_metas(&v.data(17, "[]"))[0].verified, Some(true));
}

#[test]
fn a_price_token_longer_than_the_cap_is_refused() {
    let mut v = live_book(17, SNAPSHOT);
    let long = format!("43781.{}", "0".repeat(TOKEN_CAP));
    let out = v.data(17, &format!("[[103,{long},1]]"));
    assert_eq!(statuses(&out), resyncing("malformed_frame"));
}

// ---- note 4: fail-closed sequence numbers, checksums and chanIds ------------------------------

#[test]
fn a_data_frame_without_a_sequence_number_is_a_gap() {
    let mut v = live_book(17, SNAPSHOT);
    let out = v.text("[17,[[103,43781,1]]]");
    assert!(kinds(&out).iter().all(|k| *k != "book_batch"), "{out:?}");
    assert_eq!(statuses(&out), resyncing("sequence_gap"));
    assert!(v.session.reconnect_delay_ms().is_some());
}

#[test]
fn a_data_frame_with_an_unreadable_sequence_number_is_a_gap() {
    for seq in ["\"2\"", "2.5", "-2", "null"] {
        let mut v = live_book(17, SNAPSHOT);
        let out = v.text(&format!("[17,\"hb\",{seq},{T0}]"));
        assert_eq!(statuses(&out), resyncing("sequence_gap"), "seq {seq}");
        assert!(v.session.reconnect_delay_ms().is_some(), "seq {seq}");
    }
}

#[test]
fn an_unreadable_checksum_resyncs_the_book() {
    for token in ["\"x\"", "4294967296", "1.5", "null"] {
        let mut v = live_book(17, SNAPSHOT);
        let out = v.tagged(17, "cs", token);
        assert_eq!(statuses(&out), resyncing("checksum_mismatch"), "cs {token}");
        assert_eq!(
            out.send,
            vec![r#"{"event":"unsubscribe","chanId":17}"#.to_owned()],
            "cs {token}"
        );
    }
}

#[test]
fn a_subscribed_reply_whose_chan_id_is_already_routed_is_refused() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("ETH-USD", "tETHUSD", Channel::Ticker));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    assert_eq!(v.session.reconnect_delay_ms(), None);
    // The ticker reply reuses the book's channel id.
    v.subscribed("ticker", 17, "tETHUSD");
    assert!(v.session.reconnect_delay_ms().is_some());
    // The book keeps its route.
    assert_eq!(kinds(&v.data(17, SNAPSHOT)), vec!["book_snapshot", "status:live"]);
}

#[test]
fn a_subscribed_reply_for_a_chan_id_being_unsubscribed_is_refused() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("ETH-USD", "tETHUSD", Channel::Ticker));
    v.connect();
    v.subscribed_book(17, "tBTCUSD");
    v.data(17, SNAPSHOT);
    // A mismatch sends unsubscribe for 17. Before the reply the ticker claims 17.
    v.cs(17, good_checksum().wrapping_add(1));
    v.subscribed("ticker", 17, "tETHUSD");
    assert!(v.session.reconnect_delay_ms().is_some());
    // The book's unsubscribe completes as usual.
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
}

// ---- checksum resync backoff -----------------------------------------------------------------

#[test]
fn a_book_that_keeps_failing_its_checksum_is_resubscribed_with_backoff() {
    let mut v = live_book(17, SNAPSHOT);
    let bad = good_checksum().wrapping_add(1);

    // The first failure resubscribes at once.
    v.cs(17, bad);
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    v.subscribed_book(23, "tBTCUSD");
    v.data(23, SNAPSHOT);

    // The second in a row waits backoff_min_ms (1 000).
    v.cs(23, bad);
    assert!(v.unsubscribed(23).send.is_empty());
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    v.subscribed_book(24, "tBTCUSD");
    v.data(24, SNAPSHOT);

    // The third waits twice as long.
    v.cs(24, bad);
    assert!(v.unsubscribed(24).send.is_empty());
    assert!(v.tick(1_999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    v.subscribed_book(25, "tBTCUSD");
    let out = v.data(25, SNAPSHOT);
    assert_eq!(kinds(&out), vec!["book_snapshot", "status:live"]);

    // A matching checksum clears the count: the next failure resubscribes at once again.
    v.cs(25, good_checksum());
    v.cs(25, bad);
    assert_eq!(v.unsubscribed(25).send, vec![book_frame("tBTCUSD")]);
}

#[test]
fn a_held_book_is_subscribed_after_its_delay_on_a_new_connection_too() {
    let mut v = live_book(17, SNAPSHOT);
    let bad = good_checksum().wrapping_add(1);
    v.cs(17, bad);
    v.unsubscribed(17);
    v.subscribed_book(23, "tBTCUSD");
    v.data(23, SNAPSHOT);
    v.cs(23, bad);
    v.unsubscribed(23);
    // The connection drops while the book waits.
    v.close();
    let out = v.connect();
    assert!(!out.send.contains(&book_frame("tBTCUSD")), "{:?}", out.send);
    assert_eq!(v.tick(1_000).send, vec![book_frame("tBTCUSD")]);
}

// ---- info codes ------------------------------------------------------------------------------

#[test]
fn info_codes_before_the_handshake_do_nothing() {
    for code in [20_051, 20_060, 20_061] {
        let mut v = Venue::with_default();
        v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
        v.open();
        let out = v.text(&format!(r#"{{"event":"info","code":{code},"msg":"x"}}"#));
        assert!(out.events.is_empty() && out.send.is_empty(), "{code}: {out:?}");
        assert_eq!(v.session.reconnect_delay_ms(), None, "{code}");
        // The handshake then runs as usual.
        let out = v.text(INFO);
        assert_eq!(out.send, vec![CONF_FRAME.to_owned()], "{code}");
        let out = v.text(CONF_OK);
        assert_eq!(out.send, vec![book_frame("tBTCUSD")], "{code}");
        v.subscribed_book(17, "tBTCUSD");
        assert_eq!(
            kinds(&v.data(17, SNAPSHOT)),
            vec!["book_snapshot", "status:live"],
            "{code}"
        );
    }
}

// ---- fix round 1: count caps per frame -------------------------------------------------------

const H: u64 = 3_600_000;
/// A multiple of four hours.
const B: u64 = 1_796_500_800_000;
/// The most candles one update frame may carry.
const CANDLE_UPDATE_CAP: usize = 16;
/// The most candles a snapshot may carry.
const CANDLE_SNAPSHOT_CAP: usize = 1024;
/// The most trades a snapshot may carry.
const TRADE_SNAPSHOT_CAP: usize = 1024;

fn candle_events(out: &niscoa_feed::Output) -> Vec<Candle> {
    out.events
        .iter()
        .filter_map(|e| match e {
            MarketEvent::Candle { candle, .. } => Some(*candle),
            _ => None,
        })
        .collect()
}

/// One-hour candles for H1 and H4 consumers, past a snapshot of the hours `B` and `B + H`, each
/// with volume 1.
fn h1_and_h4() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H4)));
    v.connect();
    v.subscribed_candles(7, "trade:1h:tBTCUSD");
    let out = v.data(7, &format!("[[{},1,1,1,1,1],[{B},1,1,1,1,1]]", B + H));
    assert_eq!(
        kinds(&out),
        vec!["candle_snapshot", "candle_snapshot", "status:live"]
    );
    v
}

/// The store holds exactly the hours `B` and `B + H`: an update of `B + 2 * H` makes a four-hour
/// candle with volume 3.
fn assert_store_unchanged(v: &mut Venue) {
    let out = v.data(7, &format!("[{},1,1,1,1,1]", B + 2 * H));
    let got = candle_events(&out);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[1].timeframe, Timeframe::H4);
    assert_eq!(got[1].open_time_ms, B);
    assert_eq!(got[1].volume, Amount::parse("3").unwrap());
}

#[test]
fn a_two_mib_candle_update_of_junk_elements_gives_no_candles() {
    let mut v = h1_and_h4();
    let (seq, ts) = v.next_seq();
    let head = format!("[7,[[{},1,1,1,1,100]", B + 3 * H);
    let tail = format!("],{seq},{ts}]");
    let count = (MAX_FRAME_BYTES - head.len() - tail.len()) / 2;
    let frame = format!("{head}{}{tail}", ",0".repeat(count));
    assert!(frame.len() <= MAX_FRAME_BYTES);
    let out = v.text(&frame);
    assert!(candle_events(&out).is_empty(), "{:?}", kinds(&out));
    assert!(v.session.reconnect_delay_ms().is_none());
    assert_store_unchanged(&mut v);
}

#[test]
fn a_candle_update_over_the_cap_is_refused() {
    let mut v = h1_and_h4();
    let candles: Vec<String> = (0..=CANDLE_UPDATE_CAP as u64)
        .map(|i| format!("[{},1,1,1,1,100]", B + (3 + i) * H))
        .collect();
    let out = v.data(7, &format!("[{}]", candles.join(",")));
    assert!(candle_events(&out).is_empty(), "{:?}", kinds(&out));
    assert_store_unchanged(&mut v);
}

#[test]
fn a_candle_update_at_the_cap_is_read() {
    let mut v = h1_and_h4();
    let candles: Vec<String> = (0..CANDLE_UPDATE_CAP as u64)
        .map(|i| format!("[{},1,1,1,1,1]", B + (2 + i) * H))
        .collect();
    let out = v.data(7, &format!("[{}]", candles.join(",")));
    let h1 = candle_events(&out)
        .into_iter()
        .filter(|c| c.timeframe == Timeframe::H1)
        .count();
    assert_eq!(h1, CANDLE_UPDATE_CAP);
}

fn candle_list(count: usize) -> String {
    let items: Vec<String> = (0..count as u64)
        .rev()
        .map(|i| format!("[{},1,1,1,1,1]", B + i * H))
        .collect();
    format!("[{}]", items.join(","))
}

#[test]
fn a_candle_snapshot_over_the_store_cap_is_refused() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    v.connect();
    v.subscribed_candles(7, "trade:1h:tBTCUSD");
    let out = v.data(7, &candle_list(CANDLE_SNAPSHOT_CAP + 1));
    assert!(out.events.is_empty(), "{:?}", kinds(&out));
    // The stream still waits for its snapshot.
    let out = v.data(7, &candle_list(CANDLE_SNAPSHOT_CAP));
    assert_eq!(kinds(&out), vec!["candle_snapshot", "status:live"]);
    let MarketEvent::CandleSnapshot { candles, .. } = &out.events[0] else {
        panic!()
    };
    assert_eq!(candles.len(), CANDLE_SNAPSHOT_CAP);
}

fn trades_venue() -> Venue {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    v.subscribed("trades", 9, "tBTCUSD");
    v
}

fn trade_list(count: usize) -> String {
    let items: Vec<String> = (1..=count as u64)
        .rev()
        .map(|id| format!("[{id},{T0},1,100]"))
        .collect();
    format!("[{}]", items.join(","))
}

#[test]
fn a_trades_snapshot_over_the_cap_is_refused() {
    let mut v = trades_venue();
    let out = v.data(9, &trade_list(TRADE_SNAPSHOT_CAP + 1));
    assert!(out.events.is_empty(), "{:?}", kinds(&out));
    // The stream still waits for its snapshot.
    let out = v.data(9, &trade_list(TRADE_SNAPSHOT_CAP));
    assert_eq!(kinds(&out), vec!["trade_snapshot", "status:live"]);
    let MarketEvent::TradeSnapshot { trades, .. } = &out.events[0] else {
        panic!()
    };
    assert_eq!(trades.len(), TRADE_SNAPSHOT_CAP);
}

#[test]
fn a_two_mib_trades_snapshot_of_junk_elements_is_refused() {
    let mut v = trades_venue();
    let (seq, ts) = v.next_seq();
    let head = format!("[9,[[1,{T0},1,100]");
    let tail = format!("],{seq},{ts}]");
    let count = (MAX_FRAME_BYTES - head.len() - tail.len()) / 2;
    let frame = format!("{head}{}{tail}", ",0".repeat(count));
    let out = v.text(&frame);
    assert!(out.events.is_empty(), "{:?}", kinds(&out));
    assert_eq!(
        kinds(&v.data(9, &trade_list(3))),
        vec!["trade_snapshot", "status:live"]
    );
}

// ---- fix round 1: a resync hold under a clock that steps back ---------------------------------

#[test]
fn a_resync_hold_never_outlasts_backoff_max_when_the_clock_steps_back() {
    let mut v = live_book(17, SNAPSHOT);
    let bad = good_checksum().wrapping_add(1);
    v.cs(17, bad);
    v.unsubscribed(17);
    v.subscribed_book(23, "tBTCUSD");
    v.data(23, SNAPSHOT);
    // The second failure in a row holds the subscribe for 1 000 ms.
    v.cs(23, bad);
    assert!(v.unsubscribed(23).send.is_empty());
    // The caller's clock steps back an hour.
    v.now -= 3_600_000;
    let mut subscribes = Vec::new();
    for _ in 0..30 {
        let out = v.tick(1_000);
        subscribes.extend(out.send.into_iter().filter(|f| *f == book_frame("tBTCUSD")));
    }
    assert_eq!(subscribes, vec![book_frame("tBTCUSD")]);
}

// ---- fix round 2: each cause of a book resubscribe counts toward the resync backoff -------------

const MAINTENANCE_END: &str = r#"{"event":"info","code":20061,"msg":"Maintenance ended"}"#;

/// The venue confirms the book's subscribe on channel `next` and sends its snapshot.
fn resubscribed(v: &mut Venue, next: u64) {
    v.subscribed_book(next, "tBTCUSD");
    assert_eq!(
        kinds(&v.data(next, SNAPSHOT)),
        vec!["book_snapshot", "status:live"]
    );
}

#[test]
fn a_book_the_venue_keeps_unsubscribing_is_resubscribed_with_backoff() {
    let mut v = live_book(17, SNAPSHOT);

    // The first resubscribe in a row goes out at once.
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 23);

    // The second waits backoff_min_ms (1 000).
    let out = v.unsubscribed(23);
    assert_eq!(statuses(&out), resyncing("venue_unsubscribed"));
    assert!(out.send.is_empty(), "{:?}", out.send);
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 24);

    // A matching checksum ends the run.
    v.cs(24, good_checksum());
    assert_eq!(v.unsubscribed(24).send, vec![book_frame("tBTCUSD")]);
}

#[test]
fn a_book_that_keeps_sending_malformed_entries_is_resubscribed_with_backoff() {
    let mut v = live_book(17, SNAPSHOT);
    let malformed = r#"[["x",43781,1]]"#;
    let unsub = |chan: u64| vec![format!(r#"{{"event":"unsubscribe","chanId":{chan}}}"#)];

    // The first malformed entry resubscribes at once.
    let out = v.data(17, malformed);
    assert_eq!(statuses(&out), resyncing("malformed_frame"));
    assert_eq!(out.send, unsub(17));
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 23);

    // The second in a row waits backoff_min_ms (1 000).
    let out = v.data(23, malformed);
    assert_eq!(statuses(&out), resyncing("malformed_frame"));
    assert_eq!(out.send, unsub(23));
    assert!(v.unsubscribed(23).send.is_empty());
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 24);

    // A matching checksum ends the run.
    v.cs(24, good_checksum());
    assert_eq!(v.data(24, malformed).send, unsub(24));
    assert_eq!(v.unsubscribed(24).send, vec![book_frame("tBTCUSD")]);
}

#[test]
fn an_error_with_the_chan_id_of_a_live_book_counts_as_a_resync() {
    let mut v = live_book(17, SNAPSHOT);
    let bad = good_checksum().wrapping_add(1);
    v.cs(17, bad);
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 23);

    // The venue drops the new channel with an error event: the second resync in a row.
    let out = v.text(r#"{"event":"error","msg":"channel: closed","chanId":23,"code":10400}"#);
    assert!(out.send.is_empty(), "{:?}", out.send);
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
}

#[test]
fn repeated_maintenance_ends_resubscribe_the_book_with_backoff() {
    let mut v = live_book(17, SNAPSHOT);
    let unsub = |chan: u64| vec![format!(r#"{{"event":"unsubscribe","chanId":{chan}}}"#)];

    assert_eq!(v.text(MAINTENANCE_END).send, unsub(17));
    assert_eq!(v.unsubscribed(17).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 23);

    // A second one with no matching checksum between them holds the subscribe.
    assert_eq!(v.text(MAINTENANCE_END).send, unsub(23));
    assert!(v.unsubscribed(23).send.is_empty());
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    resubscribed(&mut v, 24);

    // After a matching checksum the next one is immediate again.
    v.cs(24, good_checksum());
    assert_eq!(v.text(MAINTENANCE_END).send, unsub(24));
    assert_eq!(v.unsubscribed(24).send, vec![book_frame("tBTCUSD")]);
}

// ---- fix round 3: the resync backoff holds books only ------------------------------------------

#[test]
fn repeated_maintenance_ends_never_hold_trades_ticker_or_candles() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Ticker));
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::H1)));
    v.connect();
    // The trades, ticker and candles subscribe frames, sorted.
    let others = [
        r#"{"event":"subscribe","channel":"candles","key":"trade:1h:tBTCUSD"}"#.to_owned(),
        r#"{"event":"subscribe","channel":"ticker","symbol":"tBTCUSD"}"#.to_owned(),
        r#"{"event":"subscribe","channel":"trades","symbol":"tBTCUSD"}"#.to_owned(),
    ];
    // The venue confirms every stream, with the book's channel first.
    let confirm = |v: &mut Venue, base: u64| {
        resubscribed(v, base);
        v.subscribed("trades", base + 1, "tBTCUSD");
        v.subscribed("ticker", base + 2, "tBTCUSD");
        v.subscribed_candles(base + 3, "trade:1h:tBTCUSD");
    };
    // The venue answers info 20061's four unsubscribes and returns the subscribe frames sent.
    let maintenance_end = |v: &mut Venue, base: u64| {
        let mut sent = v.text(MAINTENANCE_END).send;
        sent.sort();
        let mut unsubs: Vec<String> = (base..base + 4)
            .map(|chan| format!(r#"{{"event":"unsubscribe","chanId":{chan}}}"#))
            .collect();
        unsubs.sort();
        assert_eq!(sent, unsubs);
        let mut subscribes = Vec::new();
        for chan in base..base + 4 {
            subscribes.extend(v.unsubscribed(chan).send);
        }
        subscribes
    };
    confirm(&mut v, 10);

    // The first 20061: every stream goes out again at once.
    let mut first = maintenance_end(&mut v, 10);
    first.sort();
    let mut all = others.to_vec();
    all.push(book_frame("tBTCUSD"));
    all.sort();
    assert_eq!(first, all);
    confirm(&mut v, 20);

    // The second, with no matching checksum between: only the book waits.
    let mut second = maintenance_end(&mut v, 20);
    second.sort();
    assert_eq!(second, others.to_vec());
    assert!(v.tick(999).send.is_empty());
    assert_eq!(v.tick(1).send, vec![book_frame("tBTCUSD")]);
    confirm(&mut v, 30);

    // A third holds the book longer and the other streams still not at all.
    let mut third = maintenance_end(&mut v, 30);
    third.sort();
    assert_eq!(third, others.to_vec());
}

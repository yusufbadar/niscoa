//! Replays the synthetic fixtures in `tests/fixtures/` and checks what comes out.

mod common;

use common::market;
use niscoa_feed::{BitfinexSession, Channel, Output, SessionConfig, Subscription, raw_book_checksum};
use niscoa_types::md::{Candle, FeedState, MarketEvent};
use niscoa_types::{Amount, OrderId, Price, Side, Timeframe};

/// Runs a fixture and returns every event, checking each `>` line against the frames sent.
fn replay(script: &str) -> Vec<MarketEvent> {
    let mut session = BitfinexSession::new(SessionConfig::default());
    let mut now = common::T0;
    let mut out = Output::default();
    let mut sent_checked = 0;
    for (n, line) in script.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (op, rest) = line.split_at(1);
        let rest = rest.trim();
        match op {
            "!" => {
                let words: Vec<&str> = rest.split_whitespace().collect();
                match words.as_slice() {
                    ["open"] => session.on_open(now, &mut out),
                    ["subscribe", m, symbol, ch] => {
                        let channel = match *ch {
                            "book" => Channel::Book,
                            "trades" => Channel::Trades,
                            "ticker" => Channel::Ticker,
                            other => Channel::Candles(other.trim_start_matches("candles:").parse().unwrap()),
                        };
                        let s = Subscription {
                            market: market(m),
                            symbol: (*symbol).to_owned(),
                            channel,
                        };
                        session.subscribe(s, now, &mut out).unwrap();
                    }
                    other => panic!("line {}: unknown directive {other:?}", n + 1),
                }
            }
            "@" => now += rest.parse::<u64>().unwrap(),
            "<" => session.on_text(rest, now, &mut out),
            ">" => {
                assert_eq!(
                    out.send.get(sent_checked).map(String::as_str),
                    Some(rest),
                    "line {}",
                    n + 1
                );
                sent_checked += 1;
            }
            _ => panic!("line {}: bad line", n + 1),
        }
    }
    assert_eq!(
        sent_checked,
        out.send.len(),
        "unexpected frames sent: {:?}",
        &out.send[sent_checked..]
    );
    out.events
}

#[test]
fn book_fixture() {
    let script = include_str!("fixtures/book_tbtcusd.txt");
    // The checksums written in the fixture are what raw_book_checksum gives for the mirror.
    assert!(script.contains(&format!(
        "\"cs\",{},",
        raw_book_checksum(
            &[(OrderId(101), "0.5"), (OrderId(103), "0.023")],
            &[(OrderId(201), "-0.25"), (OrderId(202), "-1.5")]
        )
    )));
    assert!(script.contains(&format!(
        "\"cs\",{},",
        raw_book_checksum(
            &[(OrderId(103), "0.023")],
            &[(OrderId(201), "-0.25"), (OrderId(202), "-1.5")]
        )
    )));

    let events = replay(script);
    let mut verified = Vec::new();
    let mut order = Vec::new();
    for e in &events {
        match e {
            MarketEvent::Status { state, .. } => order.push(format!("{state:?}")),
            MarketEvent::BookSnapshot { orders, meta, .. } => {
                order.push("snapshot".into());
                assert_eq!(orders.len(), 4);
                assert_eq!(orders[1].qty.raw(), 7);
                assert_eq!(orders[2].side, Side::Ask);
                assert_eq!(meta.seq, Some(2));
            }
            MarketEvent::BookBatch { meta, .. } => {
                order.push("batch".into());
                verified.push(meta.verified);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        order,
        [
            "Connecting",
            "Subscribing",
            "snapshot",
            "Live",
            "batch",
            "batch",
            "batch"
        ]
    );
    assert_eq!(verified, [Some(false), Some(true), Some(true)]);
}

#[test]
fn trades_fixture() {
    let events = replay(include_str!("fixtures/trades_tbtcusd.txt"));
    let mut ids = Vec::new();
    for e in &events {
        match e {
            MarketEvent::TradeSnapshot { trades, .. } => {
                assert_eq!(
                    trades.iter().map(|t| t.id).collect::<Vec<_>>(),
                    [2026653338, 2026653339]
                );
                assert_eq!(trades[0].taker_side, Side::Ask);
            }
            MarketEvent::Trade { trade, .. } => ids.push((trade.id, trade.taker_side, trade.qty.raw())),
            MarketEvent::Status { .. } => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        ids,
        [(2026653341, Side::Bid, 113_109), (2026653342, Side::Ask, 59)]
    );
    assert!(matches!(events.last(), Some(MarketEvent::Trade { .. })));
    assert!(events.iter().any(|e| matches!(
        e,
        MarketEvent::Status {
            state: FeedState::Live,
            ..
        }
    )));
}

#[test]
fn candles_h4_fixture() {
    let b = 1_796_500_800_000;
    let p = |s: &str| Price::parse(s).unwrap();
    let c = |t: u64, o: &str, h: &str, l: &str, cl: &str, v: &str| Candle {
        open_time_ms: t,
        timeframe: Timeframe::H4,
        open: p(o),
        high: p(h),
        low: p(l),
        close: p(cl),
        volume: Amount::parse(v).unwrap(),
    };
    let events = replay(include_str!("fixtures/candles_h4_tbtcusd.txt"));
    let mut seen = Vec::new();
    for e in events {
        match e {
            MarketEvent::CandleSnapshot {
                timeframe, candles, ..
            } => {
                assert_eq!(timeframe, Timeframe::H4);
                assert_eq!(candles, vec![c(b, "101", "106", "100", "105", "2.56831744")]);
                seen.push("snapshot");
            }
            MarketEvent::Candle { candle, .. } => {
                if candle.open_time_ms == b {
                    assert_eq!(candle, c(b, "101", "108", "100", "107", "2.81831744"));
                } else {
                    assert_eq!(candle, c(b + 14_400_000, "107", "107", "105", "106", "1"));
                }
                seen.push("candle");
            }
            MarketEvent::Status { .. } => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(seen, ["snapshot", "candle", "candle"]);
}

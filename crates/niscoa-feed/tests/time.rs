//! Time tokens (ARCHITECTURE 3.6 rule 6): a time above 2^53 - 1 is malformed.

mod common;

use common::*;
use niscoa_feed::Channel;
use niscoa_types::Timeframe;
use niscoa_types::md::{FeedState, MarketEvent};

/// 2^53 - 1, the largest time a frame may carry.
const MAX: u64 = (1 << 53) - 1;
/// 2^53, the first time that has no JSON form.
const OVER: u64 = 1 << 53;

fn trade_ids(out: &niscoa_feed::Output) -> Vec<u64> {
    out.events
        .iter()
        .flat_map(|e| match e {
            MarketEvent::Trade { trade, .. } => vec![trade.id],
            MarketEvent::TradeSnapshot { trades, .. } => trades.iter().map(|t| t.id).collect(),
            _ => Vec::new(),
        })
        .collect()
}

fn candle_times(out: &niscoa_feed::Output) -> Vec<u64> {
    out.events
        .iter()
        .flat_map(|e| match e {
            MarketEvent::Candle { candle, .. } => vec![candle.open_time_ms],
            MarketEvent::CandleSnapshot { candles, .. } => candles.iter().map(|c| c.open_time_ms).collect(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_trade_at_2_pow_53_is_dropped_and_one_at_2_pow_53_minus_1_is_kept() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Trades));
    v.connect();
    v.subscribed("trades", 9, "tBTCUSD");
    let out = v.data(9, &format!("[[2,{OVER},1,43790],[1,{MAX},1,43780]]"));
    assert_eq!(trade_ids(&out), vec![1]);
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Live));
    assert!(
        v.tagged(9, "te", &format!("[3,{OVER},1,43788]"))
            .events
            .is_empty()
    );
    assert_eq!(
        trade_ids(&v.tagged(9, "te", &format!("[4,{MAX},1,43788]"))),
        vec![4]
    );
}

#[test]
fn a_candle_at_2_pow_53_is_dropped_and_one_at_2_pow_53_minus_1_is_kept() {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Candles(Timeframe::M1)));
    v.connect();
    v.subscribed_candles(7, "trade:1m:tBTCUSD");
    let out = v.data(7, &format!("[[{OVER},2,3,3,1,1],[{MAX},1,2,2,1,1]]"));
    assert_eq!(candle_times(&out), vec![MAX]);
    assert!(candle_times(&v.data(7, &format!("[{OVER},2,3,3,1,1]"))).is_empty());
    assert_eq!(candle_times(&v.data(7, &format!("[{MAX},2,3,3,1,1]"))), vec![MAX]);
}

#[test]
fn a_frame_timestamp_of_2_pow_53_gives_no_venue_time() {
    let mut v = live_book(17, "[[101,43782,0.5],[201,43790,-0.25]]");
    let (seq, _) = v.next_seq();
    let out = v.text(&format!("[17,[[102,43777,1]],{seq},{OVER}]"));
    let metas = batch_metas(&out);
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].seq, Some(seq));
    assert_eq!(metas[0].venue_time_ms, None);
    assert_eq!(metas[0].recv_time_ms, Some(v.now));
    let (seq, _) = v.next_seq();
    let out = v.text(&format!("[17,[[103,43776,1]],{seq},{MAX}]"));
    assert_eq!(batch_metas(&out)[0].venue_time_ms, Some(MAX));
}

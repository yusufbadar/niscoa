//! Smoke test against the real public endpoint. Ignored by default. Run it with
//! `cargo test -p niscoa-feed --features native -- --ignored`.
//!
//! It reads public market data only, needs no account and keeps nothing it receives.
#![cfg(feature = "native")]

mod common;

use std::time::Duration;

use common::sub;
use niscoa_feed::native::run;
use niscoa_feed::{Channel, SessionConfig};
use niscoa_types::md::{FeedState, MarketEvent};
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout_at};

#[tokio::test]
#[ignore = "connects to api-pub.bitfinex.com"]
async fn live_tbtcusd_book_and_trades() {
    let (tx, mut rx) = mpsc::channel(4096);
    let subs = vec![
        sub("BTC-USD", "tBTCUSD", Channel::Book),
        sub("BTC-USD", "tBTCUSD", Channel::Trades),
    ];
    let runner = tokio::spawn(run(SessionConfig::default(), subs, tx));

    let deadline = Instant::now() + Duration::from_secs(25);
    let (mut snapshots, mut batches, mut verified, mut trade_snapshots) = (0, 0, 0, 0);
    while snapshots == 0 || batches < 3 || verified == 0 {
        let event = match timeout_at(deadline, rx.recv()).await {
            Ok(Some(e)) => e,
            Ok(None) => panic!("runner ended: {:?}", runner.await),
            Err(_) => panic!(
                "timed out: snapshots {snapshots}, batches {batches}, verified {verified}, trade snapshots {trade_snapshots}"
            ),
        };
        match event {
            MarketEvent::BookSnapshot { orders, .. } => {
                assert!(!orders.is_empty());
                snapshots += 1;
            }
            MarketEvent::BookBatch { meta, .. } => {
                batches += 1;
                if meta.verified == Some(true) {
                    verified += 1;
                }
            }
            MarketEvent::TradeSnapshot { .. } => trade_snapshots += 1,
            MarketEvent::Status { state, reason, .. } => {
                assert!(
                    !matches!(state, FeedState::Resyncing | FeedState::Closed | FeedState::Stale),
                    "{state:?} {reason:?}"
                );
            }
            _ => {}
        }
    }
    eprintln!(
        "live: snapshots {snapshots}, batches {batches}, verified batches {verified}, trade snapshots {trade_snapshots}"
    );
    drop(rx);
    let _ = tokio::time::timeout(Duration::from_secs(5), runner).await;
}

//! Regression tests for the findings of the second review.

mod common;

use common::*;
use niscoa_book::Book;
use niscoa_paper::{Liquidity, PaperAccount, PaperConfig, PaperReject};
use niscoa_types::md::FeedState;
use niscoa_types::{OrderId, Side};

const MAX_SAFE: u64 = (1 << 53) - 1;

// ---- an order placed while not live is checked against the book before it rests ---------------

#[test]
fn a_crossing_limit_placed_before_the_first_snapshot_takes_once_the_market_is_live() {
    let mut h = Harness::new(25);
    h.status(FeedState::Subscribing);
    let id = h.place(limit(Side::Bid, "1000", "1")).unwrap();
    h.snapshot(&[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Live);
    assert!(h.fills().is_empty());
    h.trade("99", "0.01", Side::Ask);
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    let fill = &fills[0];
    assert_eq!(fill.order_id, id);
    assert_eq!(fill.price, px("100"));
    assert_eq!(fill.qty, qty("1"));
    assert_eq!(fill.liquidity, Liquidity::Taker);
    assert!(!fill.trade_through);
    assert_eq!(h.account.cash(), amt("99899.8"));
    assert!(h.account.orders().is_empty());
}

#[test]
fn a_crossing_limit_placed_before_the_first_snapshot_takes_at_the_next_book_change() {
    let mut h = Harness::new(25);
    h.status(FeedState::Subscribing);
    let id = h.place(limit(Side::Bid, "1000", "3")).unwrap();
    h.snapshot(&[bid(9, "99", "5"), ask(1, "100", "1"), ask(2, "101", "1")]);
    h.status(FeedState::Live);
    h.set(bid(8, "98", "1"));
    assert_eq!(filled_qty(&h.events, id), qty("2"));
    assert!(h.fills().iter().all(|f| f.liquidity == Liquidity::Taker));
    // The remainder rests at its limit with nothing ahead.
    let order = h.order(id).unwrap();
    assert!(!order.estimated);
    assert_eq!(h.ahead(id), Some(amt("0")));
}

#[test]
fn an_order_waiting_for_a_usable_book_is_not_filled_by_a_print() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Resyncing);
    h.book = Book::new();
    let id = h.place(limit(Side::Bid, "1000", "1")).unwrap();
    h.trade("99", "0.01", Side::Ask);
    assert!(h.fills().is_empty());
    h.snapshot(&[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Live);
    h.trade("99", "0.01", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("1"));
    assert!(h.fills().iter().all(|f| f.price == px("100") && !f.trade_through));
}

#[test]
fn post_only_is_refused_while_the_market_is_not_live() {
    let mut h = Harness::new(25);
    h.status(FeedState::Subscribing);
    let mut request = limit(Side::Bid, "1000", "1");
    request.post_only = true;
    assert_eq!(h.place(request), Err(PaperReject::MarketNotLive));
}

// ---- the account never writes a snapshot it cannot read back ---------------------------------

fn live_from_snapshot(next: u64) -> Harness {
    let mut s = PaperAccount::new(PaperConfig::default(), T0).snapshot();
    s.next_order_id = OrderId(next);
    let mut out = Vec::new();
    let mut h = Harness::new(25);
    h.account = PaperAccount::restore(s, T0, &mut out).unwrap();
    h.account.set_market(spec(25));
    h.snapshot(&[bid(9, "99", "5"), ask(1, "101", "5")]);
    h.status(FeedState::Live);
    h
}

/// The snapshot encodes as JSON, decodes to itself, and restores.
fn round_trips(h: &Harness) -> bool {
    let snapshot = h.account.snapshot();
    let Ok(json) = serde_json::to_string(&snapshot) else {
        return false;
    };
    let Ok(decoded) = serde_json::from_str::<niscoa_paper::PaperSnapshot>(&json) else {
        return false;
    };
    let mut out = Vec::new();
    decoded == snapshot && PaperAccount::restore(decoded, T0, &mut out).is_ok()
}

#[test]
fn the_last_usable_order_id_round_trips() {
    let mut h = live_from_snapshot(MAX_SAFE - 1);
    assert_eq!(h.place(limit(Side::Bid, "98", "1")), Ok(OrderId(MAX_SAFE - 1)));
    assert!(round_trips(&h));
}

#[test]
fn no_order_id_is_given_out_past_the_bound() {
    let mut h = live_from_snapshot(MAX_SAFE);
    assert_eq!(
        h.place(limit(Side::Bid, "98", "1")),
        Err(PaperReject::UnknownOrder)
    );
    assert!(round_trips(&h));
}

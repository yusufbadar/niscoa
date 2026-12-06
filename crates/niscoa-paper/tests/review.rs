//! Regression tests for the findings of the first review.

mod common;

use common::*;
use niscoa_paper::{PaperAccount, PaperCancelReason, PaperError, PaperEvent, PaperReject};
use niscoa_types::md::FeedState;
use niscoa_types::{OrderId, Price, Qty, Side};

fn restore(snapshot: niscoa_paper::PaperSnapshot) -> Result<PaperAccount, PaperError> {
    let mut out = Vec::new();
    PaperAccount::restore(snapshot, T0, &mut out)
}

fn busy() -> Harness {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.place(limit(Side::Ask, "105", "0.5")).unwrap();
    h
}

fn cancel_reasons(events: &[PaperEvent]) -> Vec<(OrderId, PaperCancelReason)> {
    events
        .iter()
        .filter_map(|e| match e {
            PaperEvent::Cancelled { order, reason } => Some((order.id, *reason)),
            _ => None,
        })
        .collect()
}

// ---- order ids are never reused --------------------------------------------------------------

#[test]
fn restore_refuses_a_next_order_id_that_could_run_out() {
    for next in [u64::MAX, u64::MAX - 1, 1 << 53] {
        let mut s = busy().account.snapshot();
        s.orders.clear();
        s.next_order_id = OrderId(next);
        assert_eq!(restore(s).err(), Some(PaperError::Inconsistent), "{next}");
    }
}

#[test]
fn restore_refuses_a_next_order_id_the_journal_has_already_used() {
    let mut s = busy().account.snapshot();
    s.orders.clear();
    s.next_order_id = OrderId(1);
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
    let mut s = busy().account.snapshot();
    s.orders.clear();
    s.next_order_id = OrderId(3);
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
    let mut s = busy().account.snapshot();
    s.orders.clear();
    s.next_order_id = OrderId(4);
    assert!(restore(s).is_ok());
}

// ---- a fill that cannot apply changes nothing ------------------------------------------------

#[test]
fn restore_refuses_a_negative_average_cost_or_a_cost_without_quantity() {
    let good = busy().account.snapshot();
    let mut s = good.clone();
    s.positions[0].avg_cost = Price::from_raw(-1);
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
    let mut s = good;
    s.positions[0].qty = Qty::ZERO;
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
}

#[test]
fn a_buy_fill_that_cannot_apply_keeps_the_reservation() {
    let mut s = busy().account.snapshot();
    s.orders.clear();
    s.positions[0].qty = Qty::MAX;
    let mut out = Vec::new();
    let mut account = PaperAccount::restore(s, T0, &mut out).unwrap();
    account.set_market(spec(25));
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.account = account;
    h.snapshot(&[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Live);
    let id = h.place(limit(Side::Bid, "98", "1")).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("98.196"));
    for _ in 0..3 {
        h.trade("97", "1", Side::Ask);
    }
    assert_eq!(h.account.reserved_cash(), amt("98.196"));
    assert_eq!(h.order(id).unwrap().remaining, qty("1"));
}

// ---- rule 10 on every path -------------------------------------------------------------------

#[test]
fn place_in_a_closed_market_is_refused_and_cancels_its_open_orders() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "101", "5")]);
    let open = h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.take_events();
    h.state = FeedState::Closed;
    assert_eq!(
        h.place(limit(Side::Bid, "97", "1")),
        Err(PaperReject::MarketNotLive)
    );
    assert_eq!(
        cancel_reasons(&h.events),
        vec![(open, PaperCancelReason::MarketClosed)]
    );
    assert!(h.account.orders().is_empty());
}

#[test]
fn a_trade_that_reports_a_closed_market_cancels_its_open_orders() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "101", "5")]);
    let open = h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.take_events();
    h.state = FeedState::Closed;
    h.trade("99", "1", Side::Ask);
    assert_eq!(
        cancel_reasons(&h.events),
        vec![(open, PaperCancelReason::MarketClosed)]
    );
    assert!(h.account.orders().is_empty());
}

#[test]
fn a_limit_order_that_would_take_while_not_live_is_refused() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Stale);
    assert_eq!(
        h.place(limit(Side::Bid, "100", "1")),
        Err(PaperReject::MarketNotLive)
    );
    assert!(h.events.is_empty());
}

#[test]
fn an_order_placed_before_the_book_is_live_joins_at_the_next_snapshot() {
    let mut h = Harness::new(25);
    h.status(FeedState::Subscribing);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    let order = h.order(id).unwrap();
    assert!(order.estimated);
    assert_eq!(order.queue, None);
    h.snapshot(&[bid(1, "99", "50"), ask(2, "101", "5")]);
    h.status(FeedState::Live);
    assert_eq!(h.ahead(id), Some(amt("50")));
    h.trade("99", "0.01", Side::Ask);
    assert!(h.fills().is_empty());
    assert_eq!(h.ahead(id), Some(amt("49.99")));
}

// ---- rule 8 needs a taker on the other side --------------------------------------------------

#[test]
fn a_print_by_our_own_side_beyond_our_price_does_not_trade_through() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "1"), ask(2, "102", "5")]);
    let id = h.place(limit(Side::Bid, "101", "3")).unwrap();
    assert_eq!(filled_qty(&h.events, id), qty("1"));
    h.take_events();
    h.trade("100", "0.01", Side::Bid);
    assert!(h.fills().is_empty());
    h.trade("100", "0.01", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("2"));
}

// ---- post-only against the visible book ------------------------------------------------------

#[test]
fn post_only_is_refused_at_a_price_that_crosses_liquidity_a_paper_order_took() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "1"), ask(2, "102", "5")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    let mut request = limit(Side::Bid, "100", "1");
    request.post_only = true;
    assert_eq!(h.place(request), Err(PaperReject::PostOnlyWouldCross));
}

// ---- joining while a trade credit is outstanding ---------------------------------------------

#[test]
fn an_order_joining_behind_an_outstanding_trade_credit_does_not_count_it_ahead() {
    let mut h = Harness::live(25, &[bid(1, "99", "5"), ask(2, "101", "5")]);
    let a = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.trade("99", "3", Side::Ask);
    assert_eq!(h.ahead(a), Some(amt("2")));
    h.advance(50);
    let b = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(b), Some(amt("2")));
    h.set(bid(1, "99", "2"));
    assert_eq!(h.ahead(a), Some(amt("2")));
    assert_eq!(h.ahead(b), Some(amt("2")));
}

// ---- rule 7 with two paper orders at one price -----------------------------------------------

#[test]
fn a_paper_fill_at_one_price_does_not_advance_later_paper_orders() {
    let mut h = Harness::live(25, &[bid(1, "99", "4"), ask(9, "101", "5")]);
    let a = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.set(bid(2, "99", "3"));
    let b = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(a), Some(amt("4")));
    assert_eq!(h.ahead(b), Some(amt("7")));
    h.trade("99", "5", Side::Ask);
    assert_eq!(filled_qty(&h.events, a), qty("1"));
    // The unit that filled A counts as A's, not as venue quantity ahead of B.
    assert_eq!(h.ahead(b), Some(amt("3")));
}

// ---- times beyond 2^53 - 1 -------------------------------------------------------------------

#[test]
fn a_huge_time_leaves_the_snapshot_serializable() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "101", "5")]);
    h.now = 1 << 60;
    h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.tick();
    h.advance(1);
    h.trade("97", "1", Side::Ask);
    assert!(serde_json::to_string(&h.account.snapshot()).is_ok());
}

// ---- average cost does not drift -------------------------------------------------------------

#[test]
fn average_cost_is_the_exact_basis_over_quantity_rounded_up_once() {
    let mut h = Harness::live(25, &[bid(9, "1", "1")]);
    let mut basis: u128 = 0;
    let mut held: u128 = 0;
    for i in 0..40u64 {
        let price = Price::from_raw(9_000_000_000 + i64::try_from(i * 7_919_993 % 2_000_000_000).unwrap());
        let q = Qty::from_raw(10_000 + (i * 3_331) % 90_001);
        h.set(niscoa_types::md::L3Order {
            id: OrderId(100 + i),
            side: Side::Ask,
            price,
            qty: q,
        });
        let request = niscoa_paper::PaperOrderRequest {
            qty: q,
            ..market_order(Side::Bid, "1")
        };
        h.place(request).unwrap();
        let fills = h.fills();
        assert_eq!(fills.len(), usize::try_from(i + 1).unwrap());
        let fill = fills.last().unwrap();
        assert_eq!((fill.price, fill.qty), (price, q));
        // Cost basis in units of 10^-16 quote: price raw * qty raw, plus the buy fee raw * 10^8.
        basis += u128::try_from(price.raw()).unwrap() * u128::from(q.raw()) + fill.fee.raw() * 100_000_000;
        held += u128::from(q.raw());
    }
    let position = &h.account.positions()[0];
    assert_eq!(u128::from(position.qty.raw()), held);
    let exact = basis.div_ceil(held);
    assert_eq!(u128::try_from(position.avg_cost.raw()).unwrap(), exact);
}

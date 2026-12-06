//! One test or more for each of the thirteen fill rules of ARCHITECTURE 3.7.

mod common;

use common::*;
use niscoa_paper::{Liquidity, PaperCancelReason, PaperEvent, PaperOrderStatus, PaperReject};
use niscoa_types::md::{BookMeta, FeedState, MarketEvent, Trade};
use niscoa_types::{OrderId, Side, Tif};

fn cancel_reasons(events: &[PaperEvent]) -> Vec<(OrderId, PaperCancelReason)> {
    events
        .iter()
        .filter_map(|e| match e {
            PaperEvent::Cancelled { order, reason } => Some((order.id, *reason)),
            _ => None,
        })
        .collect()
}

fn estimated_changes(events: &[PaperEvent]) -> Vec<(OrderId, bool)> {
    events
        .iter()
        .filter_map(|e| match e {
            PaperEvent::EstimatedChanged { order_id, estimated } => Some((*order_id, *estimated)),
            _ => None,
        })
        .collect()
}

fn book_a() -> Vec<niscoa_types::md::L3Order> {
    vec![
        bid(10, "99", "1"),
        ask(1, "100", "1"),
        ask(2, "100", "1"),
        ask(3, "101", "2"),
    ]
}

// ---- rule 1: taking ----------------------------------------------------------------------------

#[test]
fn rule1_market_buy_walks_the_asks_from_the_best_price_as_taker() {
    let mut h = Harness::live(25, &book_a());
    let id = h.place(market_order(Side::Bid, "2.5")).unwrap();
    let fills = h.fills();
    assert_eq!(fills.len(), 2);
    assert_eq!((fills[0].price, fills[0].qty), (px("100"), qty("2")));
    assert_eq!((fills[1].price, fills[1].qty), (px("101"), qty("0.5")));
    assert!(
        fills
            .iter()
            .all(|f| f.liquidity == Liquidity::Taker && !f.trade_through)
    );
    assert!(matches!(h.events[0], PaperEvent::Accepted { .. }));
    assert!(cancel_reasons(&h.events).is_empty());
    assert!(h.order(id).is_none());
    match h.events.last().unwrap() {
        PaperEvent::Filled { order, .. } => {
            assert_eq!(order.status, PaperOrderStatus::Filled);
            assert_eq!(order.remaining, qty("0"));
        }
        other => panic!("last event {other:?}"),
    }
}

#[test]
fn rule1_market_remainder_is_cancelled_for_insufficient_visible_depth() {
    let mut h = Harness::live(25, &book_a());
    let id = h.place(market_order(Side::Bid, "5")).unwrap();
    assert_eq!(filled_qty(&h.events, id), qty("4"));
    assert_eq!(
        cancel_reasons(&h.events),
        vec![(id, PaperCancelReason::InsufficientVisibleDepth)]
    );
    match h.events.last().unwrap() {
        PaperEvent::Cancelled { order, .. } => {
            assert_eq!(order.remaining, qty("1"));
            assert_eq!(order.status, PaperOrderStatus::Cancelled);
        }
        other => panic!("last event {other:?}"),
    }
}

#[test]
fn rule1_market_order_into_an_empty_side_is_accepted_and_cancelled() {
    let mut h = Harness::live(25, &[bid(10, "99", "1")]);
    let id = h.place(market_order(Side::Bid, "1")).unwrap();
    assert!(h.fills().is_empty());
    assert_eq!(
        cancel_reasons(&h.events),
        vec![(id, PaperCancelReason::InsufficientVisibleDepth)]
    );
}

#[test]
fn rule1_gtc_limit_stops_at_its_price_and_rests_the_remainder() {
    let mut h = Harness::live(25, &book_a());
    let id = h.place(limit(Side::Bid, "100", "3")).unwrap();
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    assert_eq!((fills[0].price, fills[0].qty), (px("100"), qty("2")));
    let order = h.order(id).unwrap();
    assert_eq!(order.status, PaperOrderStatus::Open);
    assert_eq!(order.remaining, qty("1"));
    assert!(order.queue.is_some());
    assert!(cancel_reasons(&h.events).is_empty());
}

#[test]
fn rule1_ioc_limit_remainder_is_cancelled() {
    let mut h = Harness::live(25, &book_a());
    let mut request = limit(Side::Bid, "100", "3");
    request.tif = Tif::Ioc;
    let id = h.place(request).unwrap();
    assert_eq!(filled_qty(&h.events, id), qty("2"));
    assert_eq!(
        cancel_reasons(&h.events),
        vec![(id, PaperCancelReason::IocRemainder)]
    );
    assert!(h.order(id).is_none());
}

#[test]
fn rule1_market_sell_walks_the_bids() {
    let mut h = Harness::live(25, &[bid(10, "99", "1"), bid(11, "98", "1"), ask(1, "100", "3")]);
    h.place(market_order(Side::Bid, "2")).unwrap();
    h.take_events();
    h.place(market_order(Side::Ask, "1.5")).unwrap();
    let fills = h.fills();
    assert_eq!(fills.len(), 2);
    assert_eq!((fills[0].price, fills[0].qty), (px("99"), qty("1")));
    assert_eq!((fills[1].price, fills[1].qty), (px("98"), qty("0.5")));
}

// ---- rule 2: consumed liquidity ----------------------------------------------------------------

#[test]
fn rule2_liquidity_a_paper_order_took_is_not_taken_again() {
    let mut h = Harness::live(25, &[ask(1, "100", "1"), ask(2, "101", "1")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    h.place(market_order(Side::Bid, "1")).unwrap();
    let prices: Vec<_> = h.fills().iter().map(|f| f.price).collect();
    assert_eq!(prices, vec![px("100"), px("101")]);
    // Both venue orders are used up for paper orders: a third market buy finds nothing.
    let third = h.place(market_order(Side::Bid, "1")).unwrap();
    assert_eq!(filled_qty(&h.events, third), qty("0"));
}

#[test]
fn rule2_the_memory_goes_when_the_venue_changes_the_order() {
    let mut h = Harness::live(25, &[ask(1, "100", "1"), ask(2, "101", "1")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    h.set(ask(1, "100", "0.5"));
    h.take_events();
    h.place(market_order(Side::Bid, "0.5")).unwrap();
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].price, px("100"));
}

#[test]
fn rule2_partial_take_leaves_the_rest_available() {
    let mut h = Harness::live(25, &[ask(1, "100", "1"), ask(2, "101", "1")]);
    h.place(market_order(Side::Bid, "0.25")).unwrap();
    h.take_events();
    h.place(market_order(Side::Bid, "1")).unwrap();
    let fills = h.fills();
    assert_eq!((fills[0].price, fills[0].qty), (px("100"), qty("0.75")));
    assert_eq!((fills[1].price, fills[1].qty), (px("101"), qty("0.25")));
}

// ---- rule 3: post-only and time in force -------------------------------------------------------

#[test]
fn rule3_post_only_that_would_take_is_refused() {
    let mut h = Harness::live(25, &book_a());
    let mut request = limit(Side::Bid, "100", "1");
    request.post_only = true;
    assert_eq!(h.place(request), Err(PaperReject::PostOnlyWouldCross));
    assert!(h.events.is_empty());
    assert!(h.account.orders().is_empty());
}

#[test]
fn rule3_post_only_that_does_not_cross_rests() {
    let mut h = Harness::live(25, &book_a());
    let mut request = limit(Side::Bid, "99.5", "1");
    request.post_only = true;
    let id = h.place(request).unwrap();
    assert!(h.order(id).is_some());
}

#[test]
fn rule3_post_only_with_ioc_and_fok_are_refused() {
    let mut h = Harness::live(25, &book_a());
    let mut request = limit(Side::Bid, "99", "1");
    request.post_only = true;
    request.tif = Tif::Ioc;
    assert_eq!(h.place(request), Err(PaperReject::PostOnlyNeedsGtc));
    let mut fok = limit(Side::Bid, "99", "1");
    fok.tif = Tif::Fok;
    assert_eq!(h.place(fok), Err(PaperReject::UnsupportedTif));
    let mut market = market_order(Side::Bid, "1");
    market.post_only = true;
    assert_eq!(h.place(market), Err(PaperReject::PostOnlyNeedsGtc));
}

// ---- rule 4: joining ---------------------------------------------------------------------------

#[test]
fn rule4_ahead_is_the_visible_quantity_at_the_price_and_later_arrivals_are_behind() {
    let mut h = Harness::live(25, &[bid(1, "99", "1"), bid(2, "99", "2"), ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    let queue = h.order(id).unwrap().queue.unwrap();
    assert_eq!(queue.orders_ahead, 2);
    assert_eq!(queue.qty_ahead, amt("3"));
    h.set(bid(3, "99", "5"));
    assert_eq!(h.ahead(id), Some(amt("3")));
}

#[test]
fn rule4_paper_orders_at_one_price_queue_in_join_order() {
    let mut h = Harness::live(25, &[bid(1, "99", "1"), bid(2, "99", "2"), ask(5, "101", "1")]);
    let a = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.set(bid(3, "99", "1"));
    let b = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(a), Some(amt("3")));
    assert_eq!(h.ahead(b), Some(amt("4")));
    h.trade("99", "4.5", Side::Ask);
    assert_eq!(filled_qty(&h.events, a), qty("1"));
    assert_eq!(filled_qty(&h.events, b), qty("0"));
    assert_eq!(h.ahead(b), Some(amt("0.5")));
}

// ---- rule 5: the window ------------------------------------------------------------------------

#[test]
fn rule5_orders_outside_the_window_are_estimated() {
    let mut h = Harness::live(2, &[bid(1, "99", "1"), bid(2, "98", "1"), ask(5, "101", "1")]);
    let worse = h.place(limit(Side::Bid, "97", "1")).unwrap();
    let at_edge = h.place(limit(Side::Bid, "98", "1")).unwrap();
    let inside = h.place(limit(Side::Bid, "98.5", "1")).unwrap();
    assert!(h.order(worse).unwrap().estimated);
    assert!(h.order(worse).unwrap().queue.is_none());
    assert!(h.order(at_edge).unwrap().estimated);
    assert!(!h.order(inside).unwrap().estimated);
    assert_eq!(h.ahead(inside), Some(amt("0")));
    assert!(estimated_changes(&h.events).is_empty());
}

#[test]
fn rule5_entering_and_leaving_the_window_emit_events() {
    let mut h = Harness::live(2, &[bid(1, "99", "1"), bid(2, "98", "1"), ask(5, "101", "1")]);
    let a = h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.take_events();

    // One side order fewer than the window: the order enters with everything visible at its price.
    h.remove(1, Side::Bid);
    assert_eq!(estimated_changes(&h.events), vec![(a, false)]);
    assert_eq!(h.ahead(a), Some(amt("1")));

    // A better bid fills the window again: the order, at the worst visible price, leaves it.
    h.take_events();
    h.set(bid(6, "99.5", "1"));
    assert_eq!(estimated_changes(&h.events), vec![(a, true)]);
    assert!(h.order(a).unwrap().queue.is_none());
}

#[test]
fn rule5_an_estimated_order_fills_only_on_a_trade_through() {
    let mut h = Harness::live(2, &[bid(1, "99", "1"), bid(2, "98", "1"), ask(5, "101", "1")]);
    let a = h.place(limit(Side::Bid, "97", "1")).unwrap();
    h.trade("97", "50", Side::Ask);
    assert!(h.fills().is_empty());
    h.trade("96", "0.01", Side::Ask);
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    assert_eq!(
        (fills[0].order_id, fills[0].qty, fills[0].price),
        (a, qty("1"), px("97"))
    );
    assert!(fills[0].estimated && fills[0].trade_through);
}

// ---- rule 6: removal ahead ---------------------------------------------------------------------

#[test]
fn rule6_removed_reduced_increased_and_moved_ahead() {
    let mut h = Harness::live(
        25,
        &[
            bid(1, "99", "1"),
            bid(2, "99", "2"),
            bid(3, "99", "3"),
            ask(5, "101", "1"),
        ],
    );
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(id), Some(amt("6")));
    h.remove(2, Side::Bid);
    assert_eq!(h.ahead(id), Some(amt("4")));
    h.set(bid(3, "99", "1"));
    assert_eq!(h.ahead(id), Some(amt("2")));
    h.set(bid(1, "99", "2"));
    assert_eq!(h.ahead(id), Some(amt("3")));
    h.set(bid(1, "98", "2"));
    assert_eq!(h.ahead(id), Some(amt("1")));
    h.set(bid(7, "99", "4"));
    assert_eq!(h.ahead(id), Some(amt("1")));
    assert_eq!(h.order(id).unwrap().queue.unwrap().orders_ahead, 1);
    assert!(h.fills().is_empty());
}

#[test]
fn rule6_changes_of_untracked_orders_do_not_move_the_queue() {
    let mut h = Harness::live(25, &[bid(1, "99", "1"), ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.set(bid(2, "99", "3"));
    h.set(bid(2, "99", "1"));
    h.remove(2, Side::Bid);
    assert_eq!(h.ahead(id), Some(amt("1")));
}

// ---- rule 7: trade at our price ----------------------------------------------------------------

#[test]
fn rule7_a_trade_consumes_the_queue_then_fills_as_maker() {
    let mut h = Harness::live(25, &[bid(1, "99", "2"), ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.trade("99", "1", Side::Ask);
    assert_eq!(h.ahead(id), Some(amt("1")));
    assert!(h.fills().is_empty());
    h.trade("99", "1.5", Side::Ask);
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    assert_eq!((fills[0].qty, fills[0].price), (qty("0.5"), px("99")));
    assert_eq!(fills[0].liquidity, Liquidity::Maker);
    assert!(!fills[0].trade_through && !fills[0].estimated);
    assert_eq!(h.ahead(id), Some(amt("0")));
}

#[test]
fn rule7_a_trade_taken_by_our_own_side_does_nothing() {
    let mut h = Harness::live(25, &[bid(1, "99", "2"), ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.trade("99", "5", Side::Bid);
    assert_eq!(h.ahead(id), Some(amt("2")));
    assert!(h.fills().is_empty());
}

#[test]
fn rule7_a_fill_never_exceeds_the_remaining_quantity() {
    let mut h = Harness::live(25, &[ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.trade("99", "10", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("1"));
    assert!(h.order(id).is_none());
}

// ---- rule 8: trade through ---------------------------------------------------------------------

#[test]
fn rule8_a_trade_beyond_the_price_fills_the_whole_remainder() {
    let mut h = Harness::live(25, &[bid(1, "99", "100"), ask(5, "101", "100")]);
    let buy = h.place(limit(Side::Bid, "99", "2")).unwrap();
    let sell_setup = h.place(market_order(Side::Bid, "1")).unwrap();
    assert_eq!(filled_qty(&h.events, sell_setup), qty("1"));
    let sell = h.place(limit(Side::Ask, "101", "1")).unwrap();
    h.take_events();
    h.trade("98.99", "0.0001", Side::Ask);
    h.trade("101.01", "0.0001", Side::Bid);
    let fills = h.fills();
    assert_eq!(fills.len(), 2);
    assert_eq!(
        (fills[0].order_id, fills[0].qty, fills[0].price),
        (buy, qty("2"), px("99"))
    );
    assert_eq!(
        (fills[1].order_id, fills[1].qty, fills[1].price),
        (sell, qty("1"), px("101"))
    );
    assert!(
        fills
            .iter()
            .all(|f| f.trade_through && f.liquidity == Liquidity::Maker)
    );
}

// ---- rule 9: credits ---------------------------------------------------------------------------

fn credit_setup() -> (Harness, OrderId) {
    let mut h = Harness::live(25, &[bid(1, "99", "4"), bid(2, "99", "6"), ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(id), Some(amt("10")));
    (h, id)
}

#[test]
fn rule9_book_change_then_trade_for_one_venue_fill_advances_once() {
    let (mut h, id) = credit_setup();
    h.set(bid(1, "99", "1"));
    h.advance(100);
    h.trade("99", "3", Side::Ask);
    assert_eq!(h.ahead(id), Some(amt("7")));
    assert!(h.fills().is_empty());
}

#[test]
fn rule9_trade_then_book_change_for_one_venue_fill_advances_once() {
    let (mut h, id) = credit_setup();
    h.trade("99", "3", Side::Ask);
    h.advance(100);
    h.set(bid(1, "99", "1"));
    assert_eq!(h.ahead(id), Some(amt("7")));
    h.advance(100);
    h.remove(1, Side::Bid);
    assert_eq!(h.ahead(id), Some(amt("6")));
}

#[test]
fn rule9_a_cancel_ahead_then_a_trade_600_ms_later_fills_as_if_no_credit_existed() {
    let (mut h, id) = credit_setup();
    h.remove(2, Side::Bid);
    assert_eq!(h.ahead(id), Some(amt("4")));
    h.advance(600);
    h.trade("99", "5", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("1"));
}

#[test]
fn rule9_a_fresh_removal_credit_absorbs_the_trade() {
    let (mut h, id) = credit_setup();
    h.remove(2, Side::Bid);
    h.advance(100);
    h.trade("99", "5", Side::Ask);
    assert!(h.fills().is_empty());
    assert_eq!(h.ahead(id), Some(amt("4")));
}

#[test]
fn rule9_on_time_drops_expired_credits() {
    let (mut h, id) = credit_setup();
    h.remove(2, Side::Bid);
    h.advance(500);
    h.tick();
    h.trade("99", "4.5", Side::Ask);
    assert_eq!(h.ahead(id), Some(amt("0")));
    assert_eq!(filled_qty(&h.events, id), qty("0.5"));
}

// ---- rule 10: feed state -----------------------------------------------------------------------

#[test]
fn rule10_rules_6_and_7_are_suspended_while_not_live() {
    let (mut h, id) = credit_setup();
    h.status(FeedState::Stale);
    h.remove(2, Side::Bid);
    h.trade("99", "20", Side::Ask);
    assert_eq!(h.ahead(id), Some(amt("10")));
    assert!(h.fills().is_empty());
    h.trade("98", "0.01", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("1"));
}

#[test]
fn rule10_market_orders_need_a_live_market_and_limit_orders_do_not() {
    let mut h = Harness::live(25, &book_a());
    h.status(FeedState::Resyncing);
    assert_eq!(
        h.place(market_order(Side::Bid, "1")),
        Err(PaperReject::MarketNotLive)
    );
    assert!(h.place(limit(Side::Bid, "99", "1")).is_ok());
}

#[test]
fn rule10_closed_cancels_every_open_order_of_the_market() {
    let mut h = Harness::live(25, &book_a());
    let a = h.place(limit(Side::Bid, "99", "1")).unwrap();
    let b = h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.take_events();
    h.status(FeedState::Closed);
    assert_eq!(
        cancel_reasons(&h.events),
        vec![
            (a, PaperCancelReason::MarketClosed),
            (b, PaperCancelReason::MarketClosed)
        ]
    );
    assert!(h.account.orders().is_empty());
}

// ---- rule 11: book reset -----------------------------------------------------------------------

#[test]
fn rule11_a_new_snapshot_keeps_tracked_orders_at_the_smaller_quantity() {
    let mut h = Harness::live(
        25,
        &[
            bid(1, "99", "2"),
            bid(2, "99", "3"),
            bid(3, "99", "1"),
            ask(5, "101", "1"),
        ],
    );
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(id), Some(amt("6")));
    h.snapshot(&[
        bid(4, "99", "2"),
        bid(1, "99", "1"),
        bid(2, "99", "5"),
        ask(5, "101", "1"),
    ]);
    assert_eq!(h.ahead(id), Some(amt("4")));
    assert_eq!(h.order(id).unwrap().queue.unwrap().orders_ahead, 2);
}

#[test]
fn rule11_a_new_snapshot_clears_the_credits_of_the_market() {
    let (mut h, id) = credit_setup();
    h.remove(2, Side::Bid);
    h.snapshot(&[bid(1, "99", "4"), ask(5, "101", "1")]);
    h.advance(100);
    h.trade("99", "4.5", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("0.5"));
}

#[test]
fn rule11_ahead_never_grows_on_a_reset() {
    let (mut h, id) = credit_setup();
    h.trade("99", "8", Side::Ask);
    assert_eq!(h.ahead(id), Some(amt("2")));
    h.snapshot(&[bid(1, "99", "4"), bid(2, "99", "6"), ask(5, "101", "1")]);
    assert_eq!(h.ahead(id), Some(amt("2")));
}

// ---- rule 12: snapshot trades ------------------------------------------------------------------

#[test]
fn rule12_trade_snapshots_never_fill() {
    let mut h = Harness::live(25, &[ask(5, "101", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    let trades = vec![
        Trade {
            id: 1,
            time_ms: T0,
            price: px("99"),
            qty: qty("5"),
            taker_side: Side::Ask,
        },
        Trade {
            id: 2,
            time_ms: T0,
            price: px("90"),
            qty: qty("5"),
            taker_side: Side::Ask,
        },
    ];
    h.feed(&MarketEvent::TradeSnapshot {
        market: btc(),
        trades,
    });
    assert!(h.fills().is_empty());
    assert!(h.order(id).is_some());
    h.feed(&MarketEvent::BookSnapshot {
        market: btc(),
        meta: BookMeta::default(),
        depth: Some(25),
        orders: vec![ask(5, "101", "1")],
    });
    assert!(h.fills().is_empty());
}

// ---- rule 13: restore --------------------------------------------------------------------------

#[test]
fn rule13_restore_cancels_open_orders_and_keeps_the_rest() {
    let mut h = Harness::live(25, &book_a());
    h.place(market_order(Side::Bid, "1")).unwrap();
    let open_buy = h.place(limit(Side::Bid, "98", "1")).unwrap();
    let open_sell = h.place(limit(Side::Ask, "105", "0.5")).unwrap();
    let before = h.account.snapshot();
    assert_eq!(before.orders.len(), 2);

    let mut out = Vec::new();
    let restored = niscoa_paper::PaperAccount::restore(before.clone(), h.now + 5, &mut out).unwrap();
    assert_eq!(
        cancel_reasons(&out),
        vec![
            (open_buy, PaperCancelReason::Restored),
            (open_sell, PaperCancelReason::Restored)
        ]
    );
    assert!(restored.orders().is_empty());
    assert_eq!(restored.reserved_cash(), amt("0"));
    assert_eq!(restored.cash(), before.cash);
    assert_eq!(restored.positions(), before.positions);
    assert_eq!(restored.stats(), before.stats);
    assert_eq!(restored.equity_curve(), &before.equity_curve[..]);
    assert_eq!(&restored.journal()[..before.journal.len()], &before.journal[..]);
    assert_eq!(restored.journal().len(), before.journal.len() + 2);

    // Ids continue after the restore.
    let mut restored = restored;
    restored.set_market(spec(25));
    let mut out = Vec::new();
    let next = restored
        .place(
            limit(Side::Bid, "97", "1"),
            &h.book,
            FeedState::Live,
            h.now + 6,
            &mut out,
        )
        .unwrap();
    assert_eq!(next, OrderId(open_sell.0 + 1));
}

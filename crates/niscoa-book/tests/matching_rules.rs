//! The matching rules of `MatchingBook` (PROTOCOL 10.7).

mod common;

use common::{ask, bid};
use niscoa_book::{
    BookChange, CancelError, CancelReason, MatchEvent, MatchFill, MatchingBook, NewOrder, RejectReason,
};
use niscoa_types::{OrderId, Price, Qty, Side, Tif};

fn new(id: u64, owner: u64, side: Side, price: i64, qty: u64, tif: Tif) -> NewOrder {
    NewOrder {
        id: OrderId(id),
        owner,
        side,
        price: Price::from_raw(price),
        qty: Qty::from_raw(qty),
        tif,
        post_only: false,
    }
}

fn post_only(mut order: NewOrder) -> NewOrder {
    order.post_only = true;
    order
}

fn submit(book: &mut MatchingBook, order: NewOrder) -> (Vec<MatchEvent>, Vec<BookChange>) {
    let mut events = Vec::new();
    let mut changes = Vec::new();
    book.submit(order, &mut events, &mut changes);
    (events, changes)
}

fn rested(id: u64, remaining: u64) -> MatchEvent {
    MatchEvent::Rested {
        id: OrderId(id),
        remaining: Qty::from_raw(remaining),
    }
}

fn cancelled(id: u64, remaining: u64, reason: CancelReason) -> MatchEvent {
    MatchEvent::Cancelled {
        id: OrderId(id),
        remaining: Qty::from_raw(remaining),
        reason,
    }
}

fn rejected(id: u64, reason: RejectReason) -> MatchEvent {
    MatchEvent::Rejected {
        id: OrderId(id),
        reason,
    }
}

#[allow(clippy::too_many_arguments)]
fn fill(
    maker: (u64, u64),
    taker: (u64, u64),
    taker_side: Side,
    price: i64,
    qty: u64,
    maker_remaining: u64,
    taker_remaining: u64,
) -> MatchEvent {
    MatchEvent::Fill(MatchFill {
        maker_order: OrderId(maker.0),
        taker_order: OrderId(taker.0),
        maker_owner: maker.1,
        taker_owner: taker.1,
        taker_side,
        price: Price::from_raw(price),
        qty: Qty::from_raw(qty),
        maker_remaining: Qty::from_raw(maker_remaining),
        taker_remaining: Qty::from_raw(taker_remaining),
    })
}

#[test]
fn gtc_order_with_nothing_to_match_rests() {
    let mut book = MatchingBook::new();
    let (events, changes) = submit(&mut book, new(1, 7, Side::Bid, 100, 5, Tif::Gtc));
    assert_eq!(events, vec![rested(1, 5)]);
    assert_eq!(changes, vec![BookChange::Added(bid(1, 100, 5))]);
    assert_eq!(book.owner(OrderId(1)), Some(7));
    assert_eq!(book.remaining(OrderId(1)), Some(Qty::from_raw(5)));
    assert_eq!(book.book().len(), 1);
}

#[test]
fn incoming_buy_takes_the_lowest_ask_first_at_the_resting_price() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 102, 5, Tif::Gtc));
    submit(&mut book, new(2, 1, Side::Ask, 101, 5, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(3, 2, Side::Bid, 105, 7, Tif::Gtc));
    assert_eq!(
        events,
        vec![
            fill((2, 1), (3, 2), Side::Bid, 101, 5, 0, 2),
            fill((1, 1), (3, 2), Side::Bid, 102, 2, 3, 0),
        ]
    );
    assert_eq!(
        changes,
        vec![
            BookChange::Removed(ask(2, 101, 5)),
            BookChange::Reduced {
                order: ask(1, 102, 3),
                by: Qty::from_raw(2)
            },
        ]
    );
    assert_eq!(book.owner(OrderId(2)), None);
    assert_eq!(book.owner(OrderId(3)), None);
    assert_eq!(book.remaining(OrderId(1)), Some(Qty::from_raw(3)));
}

#[test]
fn incoming_sell_takes_the_highest_bid_first() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Bid, 99, 5, Tif::Gtc));
    submit(&mut book, new(2, 1, Side::Bid, 100, 5, Tif::Gtc));
    let (events, _) = submit(&mut book, new(3, 2, Side::Ask, 99, 6, Tif::Gtc));
    assert_eq!(
        events,
        vec![
            fill((2, 1), (3, 2), Side::Ask, 100, 5, 0, 1),
            fill((1, 1), (3, 2), Side::Ask, 99, 1, 4, 0),
        ]
    );
}

#[test]
fn oldest_order_at_a_price_matches_first() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 2, Tif::Gtc));
    submit(&mut book, new(2, 3, Side::Ask, 100, 2, Tif::Gtc));
    let (events, _) = submit(&mut book, new(3, 2, Side::Bid, 100, 3, Tif::Gtc));
    assert_eq!(
        events,
        vec![
            fill((1, 1), (3, 2), Side::Bid, 100, 2, 0, 1),
            fill((2, 3), (3, 2), Side::Bid, 100, 1, 1, 0),
        ]
    );
}

#[test]
fn matching_stops_at_the_limit_and_the_gtc_remainder_rests() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 2, Tif::Gtc));
    submit(&mut book, new(2, 1, Side::Ask, 102, 2, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(3, 2, Side::Bid, 101, 5, Tif::Gtc));
    assert_eq!(
        events,
        vec![fill((1, 1), (3, 2), Side::Bid, 100, 2, 0, 3), rested(3, 3)]
    );
    assert_eq!(
        changes,
        vec![
            BookChange::Removed(ask(1, 100, 2)),
            BookChange::Added(bid(3, 101, 3))
        ]
    );
    assert_eq!(book.owner(OrderId(3)), Some(2));
}

#[test]
fn ioc_remainder_is_cancelled() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 2, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(2, 2, Side::Bid, 100, 5, Tif::Ioc));
    assert_eq!(
        events,
        vec![
            fill((1, 1), (2, 2), Side::Bid, 100, 2, 0, 3),
            cancelled(2, 3, CancelReason::IocRemainder),
        ]
    );
    assert_eq!(changes, vec![BookChange::Removed(ask(1, 100, 2))]);
    assert!(book.book().is_empty());
}

#[test]
fn ioc_with_nothing_to_match_is_cancelled_whole() {
    let mut book = MatchingBook::new();
    let (events, changes) = submit(&mut book, new(1, 1, Side::Bid, 100, 5, Tif::Ioc));
    assert_eq!(events, vec![cancelled(1, 5, CancelReason::IocRemainder)]);
    assert!(changes.is_empty());
}

#[test]
fn complete_fill_has_no_final_event() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    let (events, _) = submit(&mut book, new(2, 2, Side::Bid, 100, 5, Tif::Ioc));
    assert_eq!(events, vec![fill((1, 1), (2, 2), Side::Bid, 100, 5, 0, 0)]);
}

#[test]
fn self_trade_cancels_the_taker_and_leaves_the_maker() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 2, Tif::Gtc));
    submit(&mut book, new(2, 7, Side::Ask, 101, 2, Tif::Gtc));
    submit(&mut book, new(3, 1, Side::Ask, 102, 2, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(4, 7, Side::Bid, 105, 6, Tif::Gtc));
    assert_eq!(
        events,
        vec![
            fill((1, 1), (4, 7), Side::Bid, 100, 2, 0, 4),
            cancelled(4, 4, CancelReason::SelfTrade),
        ]
    );
    assert_eq!(changes, vec![BookChange::Removed(ask(1, 100, 2))]);
    assert_eq!(book.remaining(OrderId(2)), Some(Qty::from_raw(2)));
    assert_eq!(book.remaining(OrderId(3)), Some(Qty::from_raw(2)));
    assert_eq!(book.remaining(OrderId(4)), None);
}

#[test]
fn fok_is_rejected() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(2, 2, Side::Bid, 100, 5, Tif::Fok));
    assert_eq!(events, vec![rejected(2, RejectReason::UnsupportedTif)]);
    assert!(changes.is_empty());
    assert_eq!(book.remaining(OrderId(1)), Some(Qty::from_raw(5)));
}

#[test]
fn zero_qty_and_bad_price_are_rejected() {
    let mut book = MatchingBook::new();
    let (events, _) = submit(&mut book, new(1, 1, Side::Bid, 100, 0, Tif::Gtc));
    assert_eq!(events, vec![rejected(1, RejectReason::ZeroQty)]);
    let (events, _) = submit(&mut book, new(2, 1, Side::Bid, 0, 1, Tif::Gtc));
    assert_eq!(events, vec![rejected(2, RejectReason::InvalidPrice)]);
    let (events, _) = submit(&mut book, new(3, 1, Side::Ask, -1, 1, Tif::Gtc));
    assert_eq!(events, vec![rejected(3, RejectReason::InvalidPrice)]);
    assert!(book.book().is_empty());
}

#[test]
fn post_only_with_ioc_is_rejected() {
    let mut book = MatchingBook::new();
    let (events, _) = submit(&mut book, post_only(new(1, 1, Side::Bid, 100, 1, Tif::Ioc)));
    assert_eq!(events, vec![rejected(1, RejectReason::PostOnlyNeedsGtc)]);
}

#[test]
fn post_only_that_would_cross_is_rejected_and_nothing_matches() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    let before = book.book().state_hash();
    let (events, changes) = submit(&mut book, post_only(new(2, 2, Side::Bid, 100, 1, Tif::Gtc)));
    assert_eq!(events, vec![rejected(2, RejectReason::PostOnlyWouldCross)]);
    assert!(changes.is_empty());
    assert_eq!(book.book().state_hash(), before);
}

#[test]
fn post_only_that_does_not_cross_rests() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    let (events, _) = submit(&mut book, post_only(new(2, 2, Side::Bid, 99, 1, Tif::Gtc)));
    assert_eq!(events, vec![rested(2, 1)]);
}

#[test]
fn duplicate_resting_id_is_rejected() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Bid, 100, 5, Tif::Gtc));
    let (events, changes) = submit(&mut book, new(1, 2, Side::Ask, 200, 5, Tif::Gtc));
    assert_eq!(events, vec![rejected(1, RejectReason::DuplicateId)]);
    assert!(changes.is_empty());
    assert_eq!(book.owner(OrderId(1)), Some(1));
}

#[test]
fn would_cross_compares_with_the_opposite_best() {
    let mut book = MatchingBook::new();
    assert!(!book.would_cross(Side::Bid, Price::from_raw(1_000)));
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    submit(&mut book, new(2, 1, Side::Bid, 90, 5, Tif::Gtc));
    assert!(book.would_cross(Side::Bid, Price::from_raw(100)));
    assert!(!book.would_cross(Side::Bid, Price::from_raw(99)));
    assert!(book.would_cross(Side::Ask, Price::from_raw(90)));
    assert!(!book.would_cross(Side::Ask, Price::from_raw(91)));
}

fn cancel_owned(
    book: &mut MatchingBook,
    id: u64,
    owner: u64,
    reason: CancelReason,
) -> (Result<(), CancelError>, Vec<MatchEvent>, Vec<BookChange>) {
    let mut events = Vec::new();
    let mut changes = Vec::new();
    let result = book.cancel_owned(OrderId(id), owner, reason, &mut events, &mut changes);
    (result, events, changes)
}

#[test]
fn cancel_owned_removes_a_resting_order_of_its_owner() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 4, Side::Bid, 100, 5, Tif::Gtc));
    let (result, events, changes) = cancel_owned(&mut book, 1, 4, CancelReason::GrantExpired);
    assert_eq!(result, Ok(()));
    assert_eq!(events, vec![cancelled(1, 5, CancelReason::GrantExpired)]);
    assert_eq!(changes, vec![BookChange::Removed(bid(1, 100, 5))]);
    assert_eq!(book.owner(OrderId(1)), None);
    assert!(book.orders_of(4).is_empty());
}

#[test]
fn cancel_owned_of_an_unknown_id_is_not_found() {
    let mut book = MatchingBook::new();
    let (result, events, changes) = cancel_owned(&mut book, 1, 4, CancelReason::Requested);
    assert_eq!(result, Err(CancelError::NotFound));
    assert!(events.is_empty());
    assert!(changes.is_empty());
}

// PROTOCOL 10.9 step 8: another owner's order is `order_not_found`, the answer an unknown id gets, so
// a caller learns nothing about orders that are not its own.
#[test]
fn cancel_owned_refuses_an_order_of_another_owner() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 4, Side::Bid, 100, 5, Tif::Gtc));
    let before = book.state_hash();
    let (result, events, changes) = cancel_owned(&mut book, 1, 5, CancelReason::Requested);
    assert_eq!(result, Err(CancelError::NotFound));
    assert!(events.is_empty());
    assert!(changes.is_empty());
    assert_eq!(book.state_hash(), before);
    assert_eq!(book.owner(OrderId(1)), Some(4));
    assert_eq!(book.remaining(OrderId(1)), Some(Qty::from_raw(5)));
}

// The check holds in every build, release included.
#[test]
fn cancel_owned_refuses_the_reasons_only_submit_gives() {
    for reason in [CancelReason::IocRemainder, CancelReason::SelfTrade] {
        let mut book = MatchingBook::new();
        submit(&mut book, new(1, 4, Side::Bid, 100, 5, Tif::Gtc));
        let before = book.state_hash();
        let (result, events, changes) = cancel_owned(&mut book, 1, 4, reason);
        assert_eq!(result, Err(CancelError::ReasonNotAllowed), "{reason:?}");
        assert!(events.is_empty());
        assert!(changes.is_empty());
        assert_eq!(book.state_hash(), before);
        // The reason is checked first, so an unknown id gets the same answer.
        let (result, _, _) = cancel_owned(&mut book, 2, 4, reason);
        assert_eq!(result, Err(CancelError::ReasonNotAllowed));
    }
}

#[test]
fn cancel_owned_accepts_every_caller_reason() {
    for reason in [
        CancelReason::Requested,
        CancelReason::OrderExpired,
        CancelReason::GrantExpired,
        CancelReason::GrantRevoked,
    ] {
        let mut book = MatchingBook::new();
        submit(&mut book, new(1, 4, Side::Ask, 100, 5, Tif::Gtc));
        let (result, events, _) = cancel_owned(&mut book, 1, 4, reason);
        assert_eq!(result, Ok(()), "{reason:?}");
        assert_eq!(events, vec![cancelled(1, 5, reason)]);
    }
}

#[test]
fn orders_of_lists_ascending_ids() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(5, 1, Side::Bid, 100, 1, Tif::Gtc));
    submit(&mut book, new(2, 1, Side::Ask, 200, 1, Tif::Gtc));
    submit(&mut book, new(9, 1, Side::Bid, 90, 1, Tif::Gtc));
    submit(&mut book, new(3, 2, Side::Bid, 90, 1, Tif::Gtc));
    assert_eq!(book.orders_of(1), vec![OrderId(2), OrderId(5), OrderId(9)]);
    assert_eq!(book.orders_of(2), vec![OrderId(3)]);
    assert!(book.orders_of(3).is_empty());
}

// `submit` reports the first failure in this order: ZeroQty, InvalidPrice, UnsupportedTif,
// PostOnlyNeedsGtc, DuplicateId, PostOnlyWouldCross. Each test below breaks two adjacent rules.

#[test]
fn zero_qty_wins_over_invalid_price() {
    let mut book = MatchingBook::new();
    let (events, changes) = submit(&mut book, new(1, 1, Side::Bid, 0, 0, Tif::Gtc));
    assert_eq!(events, vec![rejected(1, RejectReason::ZeroQty)]);
    assert!(changes.is_empty());
}

#[test]
fn invalid_price_wins_over_unsupported_tif() {
    let mut book = MatchingBook::new();
    let (events, changes) = submit(&mut book, new(1, 1, Side::Bid, 0, 1, Tif::Fok));
    assert_eq!(events, vec![rejected(1, RejectReason::InvalidPrice)]);
    assert!(changes.is_empty());
}

#[test]
fn unsupported_tif_wins_over_post_only_needs_gtc() {
    let mut book = MatchingBook::new();
    let (events, changes) = submit(&mut book, post_only(new(1, 1, Side::Bid, 100, 1, Tif::Fok)));
    assert_eq!(events, vec![rejected(1, RejectReason::UnsupportedTif)]);
    assert!(changes.is_empty());
}

#[test]
fn post_only_needs_gtc_wins_over_duplicate_id() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Bid, 90, 1, Tif::Gtc));
    let (events, changes) = submit(&mut book, post_only(new(1, 2, Side::Bid, 80, 1, Tif::Ioc)));
    assert_eq!(events, vec![rejected(1, RejectReason::PostOnlyNeedsGtc)]);
    assert!(changes.is_empty());
}

#[test]
fn duplicate_id_wins_over_post_only_would_cross() {
    let mut book = MatchingBook::new();
    submit(&mut book, new(1, 1, Side::Ask, 100, 5, Tif::Gtc));
    let (events, changes) = submit(&mut book, post_only(new(1, 2, Side::Bid, 100, 1, Tif::Gtc)));
    assert_eq!(events, vec![rejected(1, RejectReason::DuplicateId)]);
    assert!(changes.is_empty());
    assert_eq!(book.remaining(OrderId(1)), Some(Qty::from_raw(5)));
}

// The owner decides self-trade prevention, so the matching hash must see it.
#[test]
fn matching_state_hash_covers_the_owner() {
    let mut first = MatchingBook::new();
    let mut second = MatchingBook::new();
    submit(&mut first, new(1, 10, Side::Ask, 100, 5, Tif::Gtc));
    submit(&mut second, new(1, 11, Side::Ask, 100, 5, Tif::Gtc));
    assert_eq!(first.book().state_hash(), second.book().state_hash());
    assert_ne!(first.state_hash(), second.state_hash());

    let taker = new(2, 10, Side::Bid, 100, 5, Tif::Ioc);
    assert_ne!(submit(&mut first, taker).0, submit(&mut second, taker).0);
}

#[test]
fn matching_state_hash_covers_the_owner_in_queue_order() {
    let mut first = MatchingBook::new();
    let mut second = MatchingBook::new();
    submit(&mut first, new(1, 10, Side::Bid, 100, 1, Tif::Gtc));
    submit(&mut first, new(2, 11, Side::Bid, 100, 1, Tif::Gtc));
    submit(&mut second, new(1, 11, Side::Bid, 100, 1, Tif::Gtc));
    submit(&mut second, new(2, 10, Side::Bid, 100, 1, Tif::Gtc));
    assert_ne!(first.state_hash(), second.state_hash());
}

#[test]
fn equal_matching_books_have_equal_state_hashes() {
    let build = || {
        let mut book = MatchingBook::new();
        submit(&mut book, new(1, 10, Side::Bid, 100, 1, Tif::Gtc));
        submit(&mut book, new(2, 11, Side::Ask, 101, 3, Tif::Gtc));
        submit(&mut book, new(3, 12, Side::Bid, 101, 1, Tif::Ioc));
        book
    };
    let (first, second) = (build(), build());
    assert_eq!(first.state_hash(), second.state_hash());
    assert_ne!(first.state_hash(), MatchingBook::new().state_hash());
}

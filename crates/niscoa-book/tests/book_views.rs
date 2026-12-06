//! Views of the book: levels, queue positions, depth with and without grouping, checksum order.

mod common;

use common::{apply, ask, bid, set};
use niscoa_book::{Book, DepthLevel, LevelView, QueuePosition};
use niscoa_types::md::L3Order;
use niscoa_types::{Amount, OrderId, Price, Side};

fn book_of(orders: &[L3Order]) -> Book {
    let mut book = Book::new();
    book.apply_snapshot(orders).unwrap();
    book
}

fn view(price: i64, qty: u128, orders: u32) -> LevelView {
    LevelView {
        price: Price::from_raw(price),
        qty: Amount::from_raw(qty),
        orders,
    }
}

fn depth(price: i64, qty: u128, cumulative: u128, orders: u32) -> DepthLevel {
    DepthLevel {
        price: Price::from_raw(price),
        qty: Amount::from_raw(qty),
        cumulative: Amount::from_raw(cumulative),
        orders,
    }
}

fn sample() -> Book {
    book_of(&[
        bid(1, 100, 5),
        bid(2, 99, 3),
        bid(3, 100, 2),
        bid(4, 95, 1),
        ask(5, 101, 4),
        ask(6, 103, 6),
        ask(7, 101, 1),
        ask(8, 110, 2),
    ])
}

#[test]
fn best_and_worst_per_side() {
    let book = sample();
    assert_eq!(book.best(Side::Bid), Some(view(100, 7, 2)));
    assert_eq!(book.worst(Side::Bid), Some(view(95, 1, 1)));
    assert_eq!(book.best(Side::Ask), Some(view(101, 5, 2)));
    assert_eq!(book.worst(Side::Ask), Some(view(110, 2, 1)));
    assert_eq!(Book::new().worst(Side::Bid), None);
}

#[test]
fn levels_run_from_the_best_price() {
    let book = sample();
    let bids: Vec<i64> = book.levels(Side::Bid).map(|l| l.price.raw()).collect();
    let asks: Vec<i64> = book.levels(Side::Ask).map(|l| l.price.raw()).collect();
    assert_eq!(bids, vec![100, 99, 95]);
    assert_eq!(asks, vec![101, 103, 110]);
}

#[test]
fn orders_at_an_empty_price_is_empty() {
    let book = sample();
    assert_eq!(book.orders_at(Side::Bid, Price::from_raw(98)).count(), 0);
    assert_eq!(book.orders_at(Side::Ask, Price::from_raw(100)).count(), 0);
}

#[test]
fn queue_position_counts_orders_ahead() {
    let mut book = book_of(&[bid(1, 100, 5), bid(2, 100, 3), bid(3, 100, 2), bid(4, 99, 9)]);
    assert_eq!(
        book.queue_position(OrderId(1)),
        Some(QueuePosition {
            orders_ahead: 0,
            qty_ahead: Amount::ZERO
        })
    );
    assert_eq!(
        book.queue_position(OrderId(3)),
        Some(QueuePosition {
            orders_ahead: 2,
            qty_ahead: Amount::from_raw(8)
        })
    );
    assert_eq!(book.queue_position(OrderId(9)), None);
    // A reduce keeps the place but shrinks the quantity ahead.
    apply(&mut book, set(bid(1, 100, 1)));
    assert_eq!(
        book.queue_position(OrderId(3)),
        Some(QueuePosition {
            orders_ahead: 2,
            qty_ahead: Amount::from_raw(4)
        })
    );
}

#[test]
fn depth_without_grouping() {
    let book = sample();
    assert_eq!(
        book.depth(Side::Bid, 10, None),
        vec![depth(100, 7, 7, 2), depth(99, 3, 10, 1), depth(95, 1, 11, 1)]
    );
    assert_eq!(
        book.depth(Side::Ask, 2, None),
        vec![depth(101, 5, 5, 2), depth(103, 6, 11, 1)]
    );
    assert_eq!(book.depth(Side::Ask, 0, None), vec![]);
}

#[test]
fn grouped_bid_depth_rounds_down() {
    let book = sample();
    // Bids 100, 99, 95 with step 5: 100 -> 100, 99 -> 95, 95 -> 95.
    assert_eq!(
        book.depth(Side::Bid, 10, Some(Price::from_raw(5))),
        vec![depth(100, 7, 7, 2), depth(95, 4, 11, 2)]
    );
    assert_eq!(
        book.depth(Side::Bid, 1, Some(Price::from_raw(5))),
        vec![depth(100, 7, 7, 2)]
    );
}

#[test]
fn grouped_ask_depth_rounds_up() {
    let book = sample();
    // Asks 101, 103, 110 with step 5: 101 -> 105, 103 -> 105, 110 -> 110.
    assert_eq!(
        book.depth(Side::Ask, 10, Some(Price::from_raw(5))),
        vec![depth(105, 11, 11, 3), depth(110, 2, 13, 1)]
    );
    // The last group is complete even when it is the last one allowed.
    assert_eq!(
        book.depth(Side::Ask, 1, Some(Price::from_raw(5))),
        vec![depth(105, 11, 11, 3)]
    );
}

#[test]
fn grouped_ask_depth_near_the_price_limit_stays_in_range() {
    let book = book_of(&[ask(1, i64::MAX, 1), ask(2, i64::MAX - 1, 1)]);
    let grouped = book.depth(Side::Ask, 10, Some(Price::from_raw(10)));
    let total: u128 = grouped.iter().map(|l| l.qty.raw()).sum();
    assert_eq!(total, 2);
    assert!(grouped.iter().all(|l| l.price.raw() % 10 == 0));
}

#[test]
fn grouping_with_a_non_positive_step_is_no_grouping() {
    let book = sample();
    assert_eq!(
        book.depth(Side::Bid, 10, Some(Price::ZERO)),
        book.depth(Side::Bid, 10, None)
    );
    assert_eq!(
        book.depth(Side::Ask, 10, Some(Price::from_raw(-5))),
        book.depth(Side::Ask, 10, None)
    );
}

#[test]
fn top_by_price_then_id_differs_from_queue_order() {
    // At 100 the queue is 9, 2, 5. The checksum order is 2, 5, 9.
    let book = book_of(&[
        bid(9, 100, 1),
        bid(2, 100, 1),
        bid(5, 100, 1),
        bid(1, 98, 1),
        bid(7, 99, 1),
    ]);
    let queue: Vec<u64> = book
        .orders_at(Side::Bid, Price::from_raw(100))
        .map(|o| o.id.0)
        .collect();
    assert_eq!(queue, vec![9, 2, 5]);
    let top: Vec<u64> = book
        .top_by_price_then_id(Side::Bid, 4)
        .iter()
        .map(|o| o.id.0)
        .collect();
    assert_eq!(top, vec![2, 5, 9, 7]);
    // Fewer slots than the level holds: the lowest ids still win.
    for (n, want) in [(1, vec![2]), (2, vec![2, 5])] {
        let top: Vec<u64> = book
            .top_by_price_then_id(Side::Bid, n)
            .iter()
            .map(|o| o.id.0)
            .collect();
        assert_eq!(top, want);
    }
    assert_eq!(book.top_by_price_then_id(Side::Bid, 100).len(), 5);
    assert_eq!(book.top_by_price_then_id(Side::Ask, 3), vec![]);
}

#[test]
fn top_by_price_then_id_on_the_ask_side() {
    let book = book_of(&[ask(8, 101, 1), ask(3, 102, 1), ask(4, 101, 1)]);
    let top: Vec<u64> = book
        .top_by_price_then_id(Side::Ask, usize::MAX)
        .iter()
        .map(|o| o.id.0)
        .collect();
    assert_eq!(top, vec![4, 8, 3]);
}

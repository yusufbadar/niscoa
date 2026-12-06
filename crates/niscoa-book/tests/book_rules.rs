//! The `Set` and `Remove` rules of the book, its errors, batches and snapshots.

mod common;

use common::{all_orders, apply, ask, bid, remove, set};
use niscoa_book::{Book, BookChange, BookError};
use niscoa_types::{OrderId, Price, Qty, Side};

fn queue(book: &Book, side: Side, price: i64) -> Vec<u64> {
    book.orders_at(side, Price::from_raw(price))
        .map(|o| o.id.0)
        .collect()
}

#[test]
fn new_book_is_empty() {
    let book = Book::new();
    assert!(book.is_empty());
    assert_eq!(book.len(), 0);
    assert_eq!(book.order_count(Side::Bid), 0);
    assert_eq!(book.best(Side::Ask), None);
}

#[test]
fn set_of_unknown_id_is_added_at_the_tail() {
    let mut book = Book::new();
    assert_eq!(
        apply(&mut book, set(bid(1, 100, 5))),
        vec![BookChange::Added(bid(1, 100, 5))]
    );
    assert_eq!(
        apply(&mut book, set(bid(2, 100, 7))),
        vec![BookChange::Added(bid(2, 100, 7))]
    );
    assert_eq!(queue(&book, Side::Bid, 100), vec![1, 2]);
    assert_eq!(book.len(), 2);
    assert_eq!(book.order_count(Side::Bid), 2);
    assert_eq!(book.order_count(Side::Ask), 0);
    assert_eq!(book.order(OrderId(2)), Some(bid(2, 100, 7)));
}

#[test]
fn set_with_smaller_qty_is_reduced_and_keeps_its_place() {
    let mut book = Book::new();
    apply(&mut book, set(ask(1, 100, 5)));
    apply(&mut book, set(ask(2, 100, 5)));
    let changes = apply(&mut book, set(ask(1, 100, 3)));
    assert_eq!(
        changes,
        vec![BookChange::Reduced {
            order: ask(1, 100, 3),
            by: Qty::from_raw(2)
        }]
    );
    assert_eq!(queue(&book, Side::Ask, 100), vec![1, 2]);
    assert_eq!(book.level(Side::Ask, Price::from_raw(100)).unwrap().qty.raw(), 8);
}

#[test]
fn set_with_larger_qty_is_increased_and_keeps_its_place() {
    let mut book = Book::new();
    apply(&mut book, set(ask(1, 100, 5)));
    apply(&mut book, set(ask(2, 100, 5)));
    let changes = apply(&mut book, set(ask(1, 100, 9)));
    assert_eq!(
        changes,
        vec![BookChange::Increased {
            order: ask(1, 100, 9),
            by: Qty::from_raw(4)
        }]
    );
    assert_eq!(queue(&book, Side::Ask, 100), vec![1, 2]);
    assert_eq!(book.level(Side::Ask, Price::from_raw(100)).unwrap().qty.raw(), 14);
}

#[test]
fn set_with_equal_qty_changes_nothing() {
    let mut book = Book::new();
    apply(&mut book, set(ask(1, 100, 5)));
    let before = book.state_hash();
    assert_eq!(apply(&mut book, set(ask(1, 100, 5))), vec![]);
    assert_eq!(book.state_hash(), before);
}

#[test]
fn set_at_another_price_is_moved_to_the_tail() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    apply(&mut book, set(bid(2, 101, 5)));
    let changes = apply(&mut book, set(bid(1, 101, 4)));
    assert_eq!(
        changes,
        vec![BookChange::Moved {
            from: bid(1, 100, 5),
            to: bid(1, 101, 4)
        }]
    );
    assert_eq!(queue(&book, Side::Bid, 101), vec![2, 1]);
    assert_eq!(book.level(Side::Bid, Price::from_raw(100)), None);
    assert_eq!(book.levels(Side::Bid).count(), 1);
}

#[test]
fn moving_the_middle_order_keeps_the_rest_of_its_old_level() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    apply(&mut book, set(bid(2, 100, 6)));
    apply(&mut book, set(bid(3, 100, 7)));
    apply(&mut book, set(bid(4, 101, 1)));
    let changes = apply(&mut book, set(bid(2, 101, 6)));
    assert_eq!(
        changes,
        vec![BookChange::Moved {
            from: bid(2, 100, 6),
            to: bid(2, 101, 6)
        }]
    );
    assert_eq!(queue(&book, Side::Bid, 100), vec![1, 3]);
    let old = book.level(Side::Bid, Price::from_raw(100)).unwrap();
    assert_eq!((old.qty.raw(), old.orders), (12, 2));
    assert_eq!(queue(&book, Side::Bid, 101), vec![4, 2]);
    let new = book.level(Side::Bid, Price::from_raw(101)).unwrap();
    assert_eq!((new.qty.raw(), new.orders), (7, 2));
    assert_eq!(book.order_count(Side::Bid), 4);
}

#[test]
fn moving_the_head_order_promotes_the_next_one() {
    let mut book = Book::new();
    apply(&mut book, set(ask(1, 100, 5)));
    apply(&mut book, set(ask(2, 100, 6)));
    apply(&mut book, set(ask(3, 100, 7)));
    apply(&mut book, set(ask(1, 101, 5)));
    assert_eq!(queue(&book, Side::Ask, 100), vec![2, 3]);
    let old = book.level(Side::Ask, Price::from_raw(100)).unwrap();
    assert_eq!((old.qty.raw(), old.orders), (13, 2));
    assert_eq!(book.queue_position(OrderId(2)).unwrap().orders_ahead, 0);
    assert_eq!(queue(&book, Side::Ask, 101), vec![1]);
}

#[test]
fn set_on_another_side_is_moved() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    let changes = apply(&mut book, set(ask(1, 100, 5)));
    assert_eq!(
        changes,
        vec![BookChange::Moved {
            from: bid(1, 100, 5),
            to: ask(1, 100, 5)
        }]
    );
    assert_eq!(book.order_count(Side::Bid), 0);
    assert_eq!(book.order_count(Side::Ask), 1);
}

#[test]
fn remove_of_known_id_is_removed() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    apply(&mut book, set(bid(2, 100, 6)));
    assert_eq!(
        apply(&mut book, remove(1, Side::Bid)),
        vec![BookChange::Removed(bid(1, 100, 5))]
    );
    assert_eq!(queue(&book, Side::Bid, 100), vec![2]);
    assert_eq!(book.order(OrderId(1)), None);
}

#[test]
fn remove_of_last_order_drops_the_level() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    apply(&mut book, remove(1, Side::Bid));
    assert!(book.is_empty());
    assert_eq!(book.level(Side::Bid, Price::from_raw(100)), None);
    assert_eq!(book.best(Side::Bid), None);
}

#[test]
fn remove_of_unknown_id_changes_nothing() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    let before = book.state_hash();
    assert_eq!(apply(&mut book, remove(9, Side::Bid)), vec![]);
    assert_eq!(book.state_hash(), before);
}

#[test]
fn set_with_zero_qty_is_an_error() {
    let mut book = Book::new();
    let mut out = Vec::new();
    assert_eq!(
        book.apply_delta(&set(bid(1, 100, 0)), &mut out),
        Err(BookError::ZeroQty)
    );
    assert!(out.is_empty());
    assert!(book.is_empty());
}

#[test]
fn set_with_non_positive_price_is_an_error() {
    let mut book = Book::new();
    let mut out = Vec::new();
    assert_eq!(
        book.apply_delta(&set(bid(1, 0, 1)), &mut out),
        Err(BookError::InvalidPrice)
    );
    assert_eq!(
        book.apply_delta(&set(ask(1, -5, 1)), &mut out),
        Err(BookError::InvalidPrice)
    );
    assert!(out.is_empty());
    assert!(book.is_empty());
}

#[test]
fn errors_leave_a_known_order_untouched() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    let mut out = Vec::new();
    assert_eq!(
        book.apply_delta(&set(bid(1, 100, 0)), &mut out),
        Err(BookError::ZeroQty)
    );
    assert_eq!(book.order(OrderId(1)), Some(bid(1, 100, 5)));
}

#[test]
fn batch_applies_in_order() {
    let mut book = Book::new();
    let mut out = Vec::new();
    let deltas = [
        set(bid(1, 100, 5)),
        set(bid(2, 100, 5)),
        set(bid(1, 100, 2)),
        remove(2, Side::Bid),
    ];
    book.apply_batch(&deltas, &mut out).unwrap();
    assert_eq!(
        out,
        vec![
            BookChange::Added(bid(1, 100, 5)),
            BookChange::Added(bid(2, 100, 5)),
            BookChange::Reduced {
                order: bid(1, 100, 2),
                by: Qty::from_raw(3)
            },
            BookChange::Removed(bid(2, 100, 5)),
        ]
    );
    assert_eq!(all_orders(&book), vec![bid(1, 100, 2)]);
}

#[test]
fn batch_with_an_error_applies_nothing() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    let before = book.state_hash();
    let mut out = Vec::new();
    let deltas = [set(bid(2, 100, 5)), remove(1, Side::Bid), set(ask(3, 0, 1))];
    assert_eq!(book.apply_batch(&deltas, &mut out), Err(BookError::InvalidPrice));
    assert!(out.is_empty());
    assert_eq!(book.state_hash(), before);
    assert_eq!(all_orders(&book), vec![bid(1, 100, 5)]);
}

#[test]
fn snapshot_replaces_the_book_and_keeps_snapshot_order() {
    let mut book = Book::new();
    apply(&mut book, set(bid(9, 50, 1)));
    book.apply_snapshot(&[ask(3, 200, 1), ask(1, 200, 2), bid(2, 100, 4)])
        .unwrap();
    assert_eq!(book.order(OrderId(9)), None);
    assert_eq!(queue(&book, Side::Ask, 200), vec![3, 1]);
    assert_eq!(book.len(), 3);
}

#[test]
fn snapshot_with_an_error_leaves_the_book_unchanged() {
    let mut book = Book::new();
    apply(&mut book, set(bid(9, 50, 1)));
    assert_eq!(
        book.apply_snapshot(&[ask(3, 200, 1), ask(1, 200, 0)]),
        Err(BookError::ZeroQty)
    );
    assert_eq!(all_orders(&book), vec![bid(9, 50, 1)]);
}

#[test]
fn clear_empties_the_book() {
    let mut book = Book::new();
    apply(&mut book, set(bid(1, 100, 5)));
    apply(&mut book, set(ask(2, 101, 5)));
    book.clear();
    assert!(book.is_empty());
    assert_eq!(book.state_hash(), Book::new().state_hash());
    // Ids are free again after a clear.
    assert_eq!(
        apply(&mut book, set(bid(1, 90, 1))),
        vec![BookChange::Added(bid(1, 90, 1))]
    );
}

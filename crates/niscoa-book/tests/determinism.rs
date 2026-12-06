//! The same input sequence run twice gives identical events, changes and `state_hash`. Matching runs
//! also compare `MatchingBook::state_hash`, which covers owners.

mod common;

use common::runner::run;
use common::strategy::{delta, op};
use niscoa_book::Book;
use niscoa_types::md::L3Delta;
use proptest::prelude::*;

fn replay(deltas: &[L3Delta]) -> (Vec<String>, u64) {
    let mut book = Book::new();
    let mut log = Vec::new();
    for delta in deltas {
        let mut out = Vec::new();
        let result = book.apply_delta(delta, &mut out);
        log.push(format!("{result:?} {out:?} {}", book.state_hash()));
    }
    (log, book.state_hash())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn matching_runs_are_identical(ops in proptest::collection::vec(op(), 0..100)) {
        let (first_book, first) = run(&ops);
        let (second_book, second) = run(&ops);
        prop_assert_eq!(first, second);
        prop_assert_eq!(first_book.book().state_hash(), second_book.book().state_hash());
        prop_assert_eq!(first_book.state_hash(), second_book.state_hash());
    }

    #[test]
    fn delta_runs_are_identical(deltas in proptest::collection::vec(delta(), 0..100)) {
        prop_assert_eq!(replay(&deltas), replay(&deltas));
    }
}

/// Slots are reused after removals, so a book with a history equals a fresh one with the same orders.
#[test]
fn hash_ignores_slot_history() {
    let mut churned = Book::new();
    let mut out = Vec::new();
    for id in 0..50 {
        churned
            .apply_delta(&common::set(common::bid(id, 10 + (id as i64 % 3), 1)), &mut out)
            .unwrap();
    }
    for id in 0..48 {
        churned
            .apply_delta(&common::remove(id, niscoa_types::Side::Bid), &mut out)
            .unwrap();
    }
    let mut fresh = Book::new();
    fresh.apply_snapshot(&common::all_orders(&churned)).unwrap();
    assert_eq!(fresh.state_hash(), churned.state_hash());
}

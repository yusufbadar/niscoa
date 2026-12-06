//! Random delta sequences against a naive `Vec` model of the book.

mod common;

use common::strategy::{delta, side, valid_delta};
use common::{all_orders, order};
use niscoa_book::{Book, BookChange, BookError, DepthLevel, LevelView, QueuePosition};
use niscoa_types::md::{L3Delta, L3Order};
use niscoa_types::{Amount, Price, Qty, Side};
use proptest::prelude::*;

/// Every order in one vector. Within a level, queue order is vector order.
#[derive(Clone, Debug, Default)]
struct Model {
    orders: Vec<L3Order>,
}

impl Model {
    fn apply(&mut self, delta: &L3Delta) -> Result<Vec<BookChange>, BookError> {
        match *delta {
            L3Delta::Set(new) => {
                if new.qty.is_zero() {
                    return Err(BookError::ZeroQty);
                }
                if new.price.raw() <= 0 {
                    return Err(BookError::InvalidPrice);
                }
                let Some(i) = self.orders.iter().position(|o| o.id == new.id) else {
                    self.orders.push(new);
                    return Ok(vec![BookChange::Added(new)]);
                };
                let old = self.orders[i];
                if old.side != new.side || old.price != new.price {
                    self.orders.remove(i);
                    self.orders.push(new);
                    return Ok(vec![BookChange::Moved { from: old, to: new }]);
                }
                self.orders[i].qty = new.qty;
                let (o, n) = (old.qty.raw(), new.qty.raw());
                Ok(if n < o {
                    vec![BookChange::Reduced {
                        order: new,
                        by: Qty::from_raw(o - n),
                    }]
                } else if n > o {
                    vec![BookChange::Increased {
                        order: new,
                        by: Qty::from_raw(n - o),
                    }]
                } else {
                    vec![]
                })
            }
            L3Delta::Remove { id, .. } => match self.orders.iter().position(|o| o.id == id) {
                Some(i) => Ok(vec![BookChange::Removed(self.orders.remove(i))]),
                None => Ok(vec![]),
            },
        }
    }

    /// Distinct prices of `side`, best first.
    fn prices(&self, side: Side) -> Vec<i64> {
        let mut prices: Vec<i64> = self
            .orders
            .iter()
            .filter(|o| o.side == side)
            .map(|o| o.price.raw())
            .collect();
        prices.sort_unstable();
        prices.dedup();
        if side == Side::Bid {
            prices.reverse();
        }
        prices
    }

    fn queue(&self, side: Side, price: i64) -> Vec<L3Order> {
        self.orders
            .iter()
            .filter(|o| o.side == side && o.price.raw() == price)
            .copied()
            .collect()
    }

    fn levels(&self, side: Side) -> Vec<LevelView> {
        self.prices(side)
            .into_iter()
            .map(|price| {
                let queue = self.queue(side, price);
                LevelView {
                    price: Price::from_raw(price),
                    qty: Amount::from_raw(queue.iter().map(|o| u128::from(o.qty.raw())).sum()),
                    orders: queue.len() as u32,
                }
            })
            .collect()
    }

    fn depth(&self, side: Side, max_levels: usize, group: Option<i64>) -> Vec<DepthLevel> {
        let mut rows: Vec<DepthLevel> = Vec::new();
        let mut cumulative = 0u128;
        for level in self.levels(side) {
            let p = level.price.raw();
            let price = match (group, side) {
                (None, _) => p,
                (Some(step), Side::Bid) => p.div_euclid(step) * step,
                (Some(step), Side::Ask) => (p + step - 1).div_euclid(step) * step,
            };
            cumulative += level.qty.raw();
            match rows.last_mut() {
                Some(last) if last.price.raw() == price => {
                    last.qty = Amount::from_raw(last.qty.raw() + level.qty.raw());
                    last.cumulative = Amount::from_raw(cumulative);
                    last.orders += level.orders;
                }
                _ => rows.push(DepthLevel {
                    price: Price::from_raw(price),
                    qty: level.qty,
                    cumulative: Amount::from_raw(cumulative),
                    orders: level.orders,
                }),
            }
        }
        rows.truncate(max_levels);
        rows
    }

    fn queue_position(&self, target: &L3Order) -> QueuePosition {
        let ahead: Vec<L3Order> = self
            .queue(target.side, target.price.raw())
            .into_iter()
            .take_while(|o| o.id != target.id)
            .collect();
        QueuePosition {
            orders_ahead: ahead.len() as u32,
            qty_ahead: Amount::from_raw(ahead.iter().map(|o| u128::from(o.qty.raw())).sum()),
        }
    }

    fn top_by_price_then_id(&self, side: Side, n: usize) -> Vec<L3Order> {
        let mut orders: Vec<L3Order> = self.orders.iter().filter(|o| o.side == side).copied().collect();
        orders.sort_by_key(|o| {
            let price = if side == Side::Bid {
                -o.price.raw()
            } else {
                o.price.raw()
            };
            (price, o.id)
        });
        orders.truncate(n);
        orders
    }
}

fn assert_same(book: &Book, model: &Model) {
    assert_eq!(book.len(), model.orders.len());
    for side in [Side::Bid, Side::Ask] {
        let count = model.orders.iter().filter(|o| o.side == side).count();
        assert_eq!(book.order_count(side), count);
        let levels: Vec<LevelView> = book.levels(side).collect();
        assert_eq!(levels, model.levels(side));
        assert_eq!(book.best(side), model.levels(side).first().copied());
        assert_eq!(book.worst(side), model.levels(side).last().copied());
        for price in model.prices(side) {
            let queue: Vec<L3Order> = book.orders_at(side, Price::from_raw(price)).collect();
            assert_eq!(queue, model.queue(side, price));
            assert_eq!(
                book.level(side, Price::from_raw(price)),
                levels.iter().find(|l| l.price.raw() == price).copied()
            );
        }
        for max_levels in [0, 1, 2, 5] {
            assert_eq!(
                book.depth(side, max_levels, None),
                model.depth(side, max_levels, None)
            );
            for step in [1, 2, 3, 4] {
                assert_eq!(
                    book.depth(side, max_levels, Some(Price::from_raw(step))),
                    model.depth(side, max_levels, Some(step)),
                    "side {side:?} max {max_levels} step {step}"
                );
            }
        }
        for n in [0, 1, 3, 100] {
            assert_eq!(
                book.top_by_price_then_id(side, n),
                model.top_by_price_then_id(side, n)
            );
        }
    }
    for o in &model.orders {
        assert_eq!(book.order(o.id), Some(*o));
        assert_eq!(book.queue_position(o.id), Some(model.queue_position(o)));
    }
}

fn book_from(deltas: &[L3Delta]) -> Book {
    let mut book = Book::new();
    let mut out = Vec::new();
    for delta in deltas {
        let _ = book.apply_delta(delta, &mut out);
    }
    book
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn deltas_match_the_model(deltas in proptest::collection::vec(delta(), 0..80)) {
        let mut book = Book::new();
        let mut model = Model::default();
        for delta in &deltas {
            let mut out = Vec::new();
            let got = book.apply_delta(delta, &mut out).map(|()| out);
            prop_assert_eq!(got, model.apply(delta));
            assert_same(&book, &model);
        }
    }

    #[test]
    fn batch_equals_one_by_one(
        start in proptest::collection::vec(valid_delta(), 0..30),
        batch in proptest::collection::vec(valid_delta(), 0..30),
    ) {
        let mut whole = book_from(&start);
        let mut single = whole.clone();
        let mut batch_out = Vec::new();
        prop_assert_eq!(whole.apply_batch(&batch, &mut batch_out), Ok(()));
        let mut single_out = Vec::new();
        for delta in &batch {
            prop_assert_eq!(single.apply_delta(delta, &mut single_out), Ok(()));
        }
        prop_assert_eq!(batch_out, single_out);
        prop_assert_eq!(whole.state_hash(), single.state_hash());
        prop_assert_eq!(all_orders(&whole), all_orders(&single));
    }

    #[test]
    fn batch_with_an_invalid_delta_changes_nothing(
        start in proptest::collection::vec(valid_delta(), 0..30),
        mut batch in proptest::collection::vec(valid_delta(), 0..20),
        at in any::<proptest::sample::Index>(),
        zero_qty in any::<bool>(),
    ) {
        let mut book = book_from(&start);
        let before = all_orders(&book);
        let hash = book.state_hash();
        let (bad, error) = if zero_qty {
            (order(3, Side::Bid, 5, 0), BookError::ZeroQty)
        } else {
            (order(3, Side::Ask, 0, 1), BookError::InvalidPrice)
        };
        batch.insert(at.index(batch.len() + 1), L3Delta::Set(bad));
        let mut out = Vec::new();
        prop_assert_eq!(book.apply_batch(&batch, &mut out), Err(error));
        prop_assert!(out.is_empty());
        prop_assert_eq!(book.state_hash(), hash);
        prop_assert_eq!(all_orders(&book), before);
    }

    #[test]
    fn add_then_remove_restores_the_hash(
        start in proptest::collection::vec(valid_delta(), 0..40),
        side in side(),
        price in 1i64..9,
        qty in 1u64..6,
    ) {
        let mut book = book_from(&start);
        let before = all_orders(&book);
        let hash = book.state_hash();
        let mut out = Vec::new();
        // Generated ids stay below 16, so 1000 is new.
        book.apply_delta(&L3Delta::Set(order(1000, side, price, qty)), &mut out).unwrap();
        prop_assert_ne!(book.state_hash(), hash);
        book.apply_delta(&common::remove(1000, side), &mut out).unwrap();
        prop_assert_eq!(book.state_hash(), hash);
        prop_assert_eq!(all_orders(&book), before);
    }

    #[test]
    fn snapshot_of_the_orders_gives_the_same_hash(start in proptest::collection::vec(delta(), 0..60)) {
        let book = book_from(&start);
        let mut copy = Book::new();
        copy.apply_snapshot(&all_orders(&book)).unwrap();
        prop_assert_eq!(copy.state_hash(), book.state_hash());
        prop_assert_eq!(all_orders(&copy), all_orders(&book));
    }
}

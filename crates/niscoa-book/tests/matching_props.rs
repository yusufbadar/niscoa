//! Random order flow against a naive matching model, plus the invariants of PROTOCOL 10.7.

mod common;

use std::collections::HashMap;

use common::runner::{Call, calls, new_order, run};
use common::strategy::op;
use common::{all_orders, change_to_delta};
use niscoa_book::{Book, CancelReason, MatchEvent, MatchFill, NewOrder, RejectReason};
use niscoa_types::md::L3Order;
use niscoa_types::{OrderId, Price, Qty, Side, Tif};
use proptest::prelude::*;

/// Resting orders in arrival order, with owners. Matching scans the whole vector.
#[derive(Default)]
struct Model {
    resting: Vec<(L3Order, u64)>,
}

fn crosses(side: Side, limit: i64, resting: i64) -> bool {
    match side {
        Side::Bid => resting <= limit,
        Side::Ask => resting >= limit,
    }
}

impl Model {
    /// The index of the resting order an incoming order would meet next.
    fn next_maker(&self, side: Side, limit: i64) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (i, (o, _)) in self.resting.iter().enumerate() {
            if o.side == side || !crosses(side, limit, o.price.raw()) {
                continue;
            }
            let better = match best {
                None => true,
                Some(b) => {
                    let current = self.resting[b].0.price.raw();
                    match side {
                        Side::Bid => o.price.raw() < current,
                        Side::Ask => o.price.raw() > current,
                    }
                }
            };
            if better {
                best = Some(i);
            }
        }
        best
    }

    fn submit(&mut self, o: NewOrder) -> Vec<MatchEvent> {
        let reject = |reason| vec![MatchEvent::Rejected { id: o.id, reason }];
        if o.qty.is_zero() {
            return reject(RejectReason::ZeroQty);
        }
        if o.price.raw() <= 0 {
            return reject(RejectReason::InvalidPrice);
        }
        if o.tif == Tif::Fok {
            return reject(RejectReason::UnsupportedTif);
        }
        if o.post_only && o.tif != Tif::Gtc {
            return reject(RejectReason::PostOnlyNeedsGtc);
        }
        if self.resting.iter().any(|(r, _)| r.id == o.id) {
            return reject(RejectReason::DuplicateId);
        }
        if o.post_only && self.next_maker(o.side, o.price.raw()).is_some() {
            return reject(RejectReason::PostOnlyWouldCross);
        }
        let mut events = Vec::new();
        let mut remaining = o.qty.raw();
        while remaining > 0 {
            let Some(i) = self.next_maker(o.side, o.price.raw()) else {
                break;
            };
            let (maker, owner) = self.resting[i];
            if owner == o.owner {
                events.push(MatchEvent::Cancelled {
                    id: o.id,
                    remaining: Qty::from_raw(remaining),
                    reason: CancelReason::SelfTrade,
                });
                return events;
            }
            let qty = remaining.min(maker.qty.raw());
            remaining -= qty;
            let maker_remaining = maker.qty.raw() - qty;
            events.push(MatchEvent::Fill(MatchFill {
                maker_order: maker.id,
                taker_order: o.id,
                maker_owner: owner,
                taker_owner: o.owner,
                taker_side: o.side,
                price: maker.price,
                qty: Qty::from_raw(qty),
                maker_remaining: Qty::from_raw(maker_remaining),
                taker_remaining: Qty::from_raw(remaining),
            }));
            if maker_remaining == 0 {
                self.resting.remove(i);
            } else {
                self.resting[i].0.qty = Qty::from_raw(maker_remaining);
            }
        }
        if remaining > 0 {
            let remaining = Qty::from_raw(remaining);
            if o.tif == Tif::Gtc {
                let order = L3Order {
                    id: o.id,
                    side: o.side,
                    price: o.price,
                    qty: remaining,
                };
                self.resting.push((order, o.owner));
                events.push(MatchEvent::Rested { id: o.id, remaining });
            } else {
                events.push(MatchEvent::Cancelled {
                    id: o.id,
                    remaining,
                    reason: CancelReason::IocRemainder,
                });
            }
        }
        events
    }

    /// Cancels `id` when `owner` owns it.
    fn cancel(&mut self, id: OrderId, owner: u64, reason: CancelReason) -> Vec<MatchEvent> {
        match self.resting.iter().position(|(o, w)| o.id == id && *w == owner) {
            Some(i) => {
                let (o, _) = self.resting.remove(i);
                vec![MatchEvent::Cancelled {
                    id,
                    remaining: o.qty,
                    reason,
                }]
            }
            None => vec![],
        }
    }

    /// Resting orders, bids then asks, each side in price then arrival order.
    fn all_orders(&self) -> Vec<L3Order> {
        let mut out = Vec::new();
        for side in [Side::Bid, Side::Ask] {
            let mut orders: Vec<(usize, L3Order)> = self
                .resting
                .iter()
                .enumerate()
                .filter(|(_, (o, _))| o.side == side)
                .map(|(i, (o, _))| (i, *o))
                .collect();
            orders.sort_by_key(|(i, o)| {
                let price = if side == Side::Bid {
                    -o.price.raw()
                } else {
                    o.price.raw()
                };
                (price, *i)
            });
            out.extend(orders.into_iter().map(|(_, o)| o));
        }
        out
    }
}

/// The invariants that hold for each accepted submit, checked without the model.
fn check_submit(order: &NewOrder, events: &[MatchEvent], book: &Book, arrival: &HashMap<OrderId, usize>) {
    if let [MatchEvent::Rejected { .. }] = events {
        return;
    }
    if let (Some(bid), Some(ask)) = (book.best(Side::Bid), book.best(Side::Ask)) {
        assert!(bid.price < ask.price, "crossed: {bid:?} {ask:?}");
    }
    let fills: Vec<&MatchFill> = events
        .iter()
        .filter_map(|e| match e {
            MatchEvent::Fill(f) => Some(f),
            _ => None,
        })
        .collect();
    let finals: Vec<&MatchEvent> = events
        .iter()
        .filter(|e| !matches!(e, MatchEvent::Fill(_)))
        .collect();
    assert!(finals.len() <= 1);
    if let Some(last) = finals.first() {
        assert_eq!(Some(*last), events.last());
    }
    let mut total = fills.iter().map(|f| f.qty.raw()).sum::<u64>();
    for e in &finals {
        match e {
            MatchEvent::Rested { id, remaining } | MatchEvent::Cancelled { id, remaining, .. } => {
                assert_eq!(*id, order.id);
                total += remaining.raw();
            }
            other => panic!("unexpected final event {other:?}"),
        }
    }
    assert_eq!(total, order.qty.raw(), "filled plus rested plus cancelled");
    if order.post_only {
        assert!(fills.is_empty(), "post-only order took liquidity");
    }
    for f in &fills {
        assert_eq!(f.taker_order, order.id);
        assert_ne!(f.maker_owner, f.taker_owner);
        match order.side {
            Side::Bid => assert!(f.price <= order.price),
            Side::Ask => assert!(f.price >= order.price),
        }
    }
    for pair in fills.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        match order.side {
            Side::Bid => assert!(a.price <= b.price),
            Side::Ask => assert!(a.price >= b.price),
        }
        if a.price == b.price {
            assert!(arrival[&a.maker_order] < arrival[&b.maker_order], "time priority");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn matching_agrees_with_the_model(ops in proptest::collection::vec(op(), 0..80)) {
        let (book, steps) = run(&ops);
        let mut model = Model::default();
        let mut mirror = Book::new();
        let mut arrival: HashMap<OrderId, usize> = HashMap::new();
        let mut next_arrival = 0usize;
        let mut book_after = Book::new();
        for ((op, id), step) in calls(&ops).into_iter().zip(&steps) {
            let want = match (new_order(&op, id), &step.call) {
                (Some(order), _) => model.submit(order),
                (None, Call::Cancel { owner, reason, .. }) => model.cancel(id, *owner, *reason),
                (None, Call::Submit(_)) => unreachable!(),
            };
            prop_assert_eq!(&step.events, &want);
            if let Call::Cancel { found, .. } = step.call {
                prop_assert_eq!(found, !want.is_empty());
            }
            for change in &step.changes {
                mirror.apply_delta(&change_to_delta(change), &mut Vec::new()).unwrap();
            }
            prop_assert_eq!(mirror.state_hash(), step.state_hash);
            book_after.apply_snapshot(&model.all_orders()).unwrap();
            prop_assert_eq!(book_after.state_hash(), step.state_hash);
            if let Call::Submit(order) = step.call {
                check_submit(&order, &step.events, &book_after, &arrival);
                if step.events.iter().any(|e| matches!(e, MatchEvent::Rested { .. })) {
                    // A counter, not the map size: a reused id overwrites its old entry.
                    arrival.insert(order.id, next_arrival);
                    next_arrival += 1;
                }
            }
        }
        prop_assert_eq!(all_orders(book.book()), model.all_orders());
        for (o, owner) in &model.resting {
            prop_assert_eq!(book.owner(o.id), Some(*owner));
            prop_assert!(book.orders_of(*owner).contains(&o.id));
        }
        for owner in 0..3 {
            let mut ids: Vec<OrderId> =
                model.resting.iter().filter(|(_, w)| *w == owner).map(|(o, _)| o.id).collect();
            ids.sort();
            prop_assert_eq!(book.orders_of(owner), ids);
        }
    }

    #[test]
    fn would_cross_matches_the_model(ops in proptest::collection::vec(op(), 0..40), side in common::strategy::side(), price in 1i64..11) {
        let (book, steps) = run(&ops);
        let mut model = Model::default();
        for ((op, id), step) in calls(&ops).into_iter().zip(&steps) {
            match (new_order(&op, id), &step.call) {
                (Some(order), _) => { model.submit(order); }
                (None, Call::Cancel { owner, reason, .. }) => { model.cancel(id, *owner, *reason); }
                (None, Call::Submit(_)) => unreachable!(),
            }
        }
        prop_assert_eq!(book.would_cross(side, Price::from_raw(price)), model.next_maker(side, price).is_some());
    }
}

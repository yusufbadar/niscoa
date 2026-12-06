//! Helpers shared by the integration tests.
#![allow(dead_code)]

use niscoa_book::{Book, BookChange};
use niscoa_types::md::{L3Delta, L3Order};
use niscoa_types::{OrderId, Price, Qty, Side};

pub fn order(id: u64, side: Side, price: i64, qty: u64) -> L3Order {
    L3Order {
        id: OrderId(id),
        side,
        price: Price::from_raw(price),
        qty: Qty::from_raw(qty),
    }
}

pub fn bid(id: u64, price: i64, qty: u64) -> L3Order {
    order(id, Side::Bid, price, qty)
}

pub fn ask(id: u64, price: i64, qty: u64) -> L3Order {
    order(id, Side::Ask, price, qty)
}

pub fn set(o: L3Order) -> L3Delta {
    L3Delta::Set(o)
}

pub fn remove(id: u64, side: Side) -> L3Delta {
    L3Delta::Remove {
        id: OrderId(id),
        side,
    }
}

/// Applies one delta and returns the changes it emitted.
pub fn apply(book: &mut Book, delta: L3Delta) -> Vec<BookChange> {
    let mut out = Vec::new();
    book.apply_delta(&delta, &mut out).unwrap();
    out
}

/// Every resting order, bids then asks, each side in price then queue order.
pub fn all_orders(book: &Book) -> Vec<L3Order> {
    let mut out = Vec::new();
    for side in [Side::Bid, Side::Ask] {
        for level in book.levels(side) {
            out.extend(book.orders_at(side, level.price));
        }
    }
    out
}

/// The delta that replays one change on a mirror book.
pub fn change_to_delta(change: &BookChange) -> L3Delta {
    match *change {
        BookChange::Added(o) => L3Delta::Set(o),
        BookChange::Reduced { order, .. } | BookChange::Increased { order, .. } => L3Delta::Set(order),
        BookChange::Moved { to, .. } => L3Delta::Set(to),
        BookChange::Removed(o) => L3Delta::Remove {
            id: o.id,
            side: o.side,
        },
    }
}

pub mod strategy {
    use niscoa_book::CancelReason;
    use niscoa_types::md::L3Delta;
    use niscoa_types::{Side, Tif};
    use proptest::prelude::*;
    use proptest::sample::Index;

    use super::order;

    pub fn side() -> impl Strategy<Value = Side> {
        prop_oneof![Just(Side::Bid), Just(Side::Ask)]
    }

    /// A `Set` that the book accepts.
    pub fn valid_set() -> impl Strategy<Value = L3Delta> {
        (0u64..16, side(), 1i64..9, 1u64..6)
            .prop_map(|(id, side, price, qty)| L3Delta::Set(order(id, side, price, qty)))
    }

    /// Any delta, a few of them invalid.
    pub fn delta() -> impl Strategy<Value = L3Delta> {
        prop_oneof![
            6 => valid_set(),
            3 => (0u64..16, side()).prop_map(|(id, side)| super::remove(id, side)),
            1 => (0u64..16, side(), -2i64..9, 0u64..3)
                .prop_map(|(id, side, price, qty)| L3Delta::Set(order(id, side, price, qty))),
        ]
    }

    pub fn valid_delta() -> impl Strategy<Value = L3Delta> {
        prop_oneof![
            2 => valid_set(),
            1 => (0u64..16, side()).prop_map(|(id, side)| super::remove(id, side)),
        ]
    }

    /// One call on a matching book. Ids are assigned by the runner.
    #[derive(Clone, Debug)]
    pub enum Op {
        Submit {
            /// Reuse an id seen before instead of a fresh one.
            reuse: Option<Index>,
            owner: u64,
            side: Side,
            price: i64,
            qty: u64,
            tif: Tif,
            post_only: bool,
        },
        Cancel {
            pick: Index,
            /// The owner the caller claims. `None` claims the order's true owner.
            owner: Option<u64>,
            reason: CancelReason,
        },
    }

    fn tif() -> impl Strategy<Value = Tif> {
        prop_oneof![5 => Just(Tif::Gtc), 3 => Just(Tif::Ioc), 1 => Just(Tif::Fok)]
    }

    fn reason() -> impl Strategy<Value = CancelReason> {
        prop_oneof![
            Just(CancelReason::Requested),
            Just(CancelReason::OrderExpired),
            Just(CancelReason::GrantExpired),
            Just(CancelReason::GrantRevoked),
        ]
    }

    pub fn op() -> impl Strategy<Value = Op> {
        let submit = (
            proptest::option::weighted(0.1, any::<Index>()),
            0u64..3,
            side(),
            prop_oneof![20 => 1i64..11, 1 => -1i64..1],
            prop_oneof![20 => 1u64..9, 1 => Just(0u64)],
            tif(),
            proptest::bool::weighted(0.25),
        )
            .prop_map(|(reuse, owner, side, price, qty, tif, post_only)| Op::Submit {
                reuse,
                owner,
                side,
                price,
                qty,
                tif,
                post_only,
            });
        let claimed = prop_oneof![3 => Just(None), 1 => (0u64..3).prop_map(Some)];
        let cancel = (any::<Index>(), claimed, reason()).prop_map(|(pick, owner, reason)| Op::Cancel {
            pick,
            owner,
            reason,
        });
        prop_oneof![5 => submit, 1 => cancel]
    }
}

pub mod runner {
    use niscoa_book::{BookChange, CancelReason, MatchEvent, MatchingBook, NewOrder};
    use niscoa_types::{OrderId, Price, Qty};

    use super::strategy::Op;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Call {
        Submit(NewOrder),
        Cancel {
            id: OrderId,
            owner: u64,
            reason: CancelReason,
            found: bool,
        },
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Step {
        pub call: Call,
        pub events: Vec<MatchEvent>,
        pub changes: Vec<BookChange>,
        pub state_hash: u64,
        /// `MatchingBook::state_hash`, which also covers owners.
        pub matching_hash: u64,
    }

    /// Turns generated ops into calls with concrete ids. Fresh ids count up from 1.
    pub fn calls(ops: &[Op]) -> Vec<(Op, OrderId)> {
        let mut used: Vec<OrderId> = Vec::new();
        let mut next = 1u64;
        let mut out = Vec::new();
        for op in ops {
            let picked = |index: &proptest::sample::Index, used: &Vec<OrderId>| {
                (!used.is_empty()).then(|| used[index.index(used.len())])
            };
            let id = match op {
                Op::Submit { reuse, .. } => reuse.as_ref().and_then(|i| picked(i, &used)),
                Op::Cancel { pick, .. } => picked(pick, &used),
            };
            let id = id.unwrap_or_else(|| {
                let id = OrderId(next);
                next += 1;
                id
            });
            if !used.contains(&id) {
                used.push(id);
            }
            out.push((op.clone(), id));
        }
        out
    }

    pub fn new_order(op: &Op, id: OrderId) -> Option<NewOrder> {
        match *op {
            Op::Submit {
                owner,
                side,
                price,
                qty,
                tif,
                post_only,
                ..
            } => Some(NewOrder {
                id,
                owner,
                side,
                price: Price::from_raw(price),
                qty: Qty::from_raw(qty),
                tif,
                post_only,
            }),
            Op::Cancel { .. } => None,
        }
    }

    pub fn run(ops: &[Op]) -> (MatchingBook, Vec<Step>) {
        let mut book = MatchingBook::new();
        let mut steps = Vec::new();
        for (op, id) in calls(ops) {
            let mut events = Vec::new();
            let mut changes = Vec::new();
            let call = match (&op, new_order(&op, id)) {
                (_, Some(order)) => {
                    book.submit(order, &mut events, &mut changes);
                    Call::Submit(order)
                }
                (Op::Cancel { owner, reason, .. }, None) => {
                    let owner = owner.or_else(|| book.owner(id)).unwrap_or(0);
                    let found = book
                        .cancel_owned(id, owner, *reason, &mut events, &mut changes)
                        .is_ok();
                    Call::Cancel {
                        id,
                        owner,
                        reason: *reason,
                        found,
                    }
                }
                (Op::Submit { .. }, None) => unreachable!(),
            };
            steps.push(Step {
                call,
                events,
                changes,
                state_hash: book.book().state_hash(),
                matching_hash: book.state_hash(),
            });
        }
        (book, steps)
    }
}

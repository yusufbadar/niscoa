//! Property across crates: the events a session emits for a raw book, applied to a
//! `niscoa_book::Book`, give the book the venue's checksum covered.

mod common;

use std::collections::BTreeMap;

use common::*;
use niscoa_book::Book;
use niscoa_feed::{Channel, Output, raw_book_checksum};
use niscoa_types::md::{FeedState, L3Order, MarketEvent};
use niscoa_types::{OrderId, Price, Qty, SCALE, Side};
use proptest::prelude::*;

const CHAN: u64 = 7;
const DEPTH: usize = 25;

/// One resting order as the venue holds it, with the amount token it last wrote.
#[derive(Clone, Debug)]
struct Resting {
    side: Side,
    price: u64,
    qty: u64,
    token: String,
}

/// The venue's book: what the test sends and what each checksum covers.
#[derive(Default)]
struct Exchange {
    orders: BTreeMap<u64, Resting>,
}

impl Exchange {
    /// The best `DEPTH` orders of a side: price priority, then ascending id.
    fn top(&self, side: Side) -> Vec<(u64, &Resting)> {
        let mut v: Vec<(u64, &Resting)> = self
            .orders
            .iter()
            .filter(|(_, r)| r.side == side)
            .map(|(id, r)| (*id, r))
            .collect();
        v.sort_by(|a, b| {
            let by_price = match side {
                Side::Bid => b.1.price.cmp(&a.1.price),
                Side::Ask => a.1.price.cmp(&b.1.price),
            };
            by_price.then(a.0.cmp(&b.0))
        });
        v.truncate(DEPTH);
        v
    }

    fn checksum(&self) -> i32 {
        let bids: Vec<(OrderId, &str)> = self
            .top(Side::Bid)
            .into_iter()
            .map(|(id, r)| (OrderId(id), r.token.as_str()))
            .collect();
        let asks: Vec<(OrderId, &str)> = self
            .top(Side::Ask)
            .into_iter()
            .map(|(id, r)| (OrderId(id), r.token.as_str()))
            .collect();
        raw_book_checksum(&bids, &asks)
    }

    fn expected_top(&self, side: Side) -> Vec<L3Order> {
        self.top(side)
            .into_iter()
            .map(|(id, r)| L3Order {
                id: OrderId(id),
                side: r.side,
                price: Price::from_raw(i64::try_from(r.price).unwrap()),
                qty: Qty::from_raw(r.qty),
            })
            .collect()
    }
}

/// A plain decimal for a count of 10^-8.
fn decimal(raw: u64) -> String {
    let whole = raw / SCALE;
    let frac = raw % SCALE;
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{frac:08}").trim_end_matches('0').to_owned()
    }
}

/// An amount token in one of the forms the venue may write, signed by side.
fn amount_token(side: Side, qty: u64, form: u8) -> String {
    let body = match form % 4 {
        0 => decimal(qty),
        // Exponent form, as the venue writes small amounts.
        1 => format!("{qty}e-8"),
        // Trailing zeros: the checksum must use the token as written.
        2 if !qty.is_multiple_of(SCALE) => format!("{}.{:08}", qty / SCALE, qty % SCALE),
        _ => decimal(qty),
    };
    match side {
        Side::Bid => body,
        Side::Ask => format!("-{body}"),
    }
}

/// Prices in raw units: a few levels per side, so that many orders share a price.
fn price_of(side: Side, level: u8) -> u64 {
    let level = u64::from(level % 8);
    match side {
        Side::Bid => 100 * SCALE - level * (SCALE / 2),
        Side::Ask => 101 * SCALE + level * (SCALE / 2),
    }
}

fn side_of(bid: bool) -> Side {
    if bid { Side::Bid } else { Side::Ask }
}

/// One generated change. Selectors pick an existing order modulo the book size.
#[derive(Clone, Debug)]
enum Op {
    Add {
        id: u64,
        bid: bool,
        level: u8,
        qty: u64,
        form: u8,
    },
    Qty {
        pick: usize,
        qty: u64,
        form: u8,
    },
    Move {
        pick: usize,
        level: u8,
        flip: bool,
        form: u8,
    },
    Remove {
        pick: usize,
    },
    RemoveUnknown {
        id: u64,
    },
}

fn qty() -> impl Strategy<Value = u64> {
    prop_oneof![
        1u64..1_000,
        (1u64..50).prop_map(|n| n * SCALE / 4),
        1u64..(20 * SCALE)
    ]
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (1u64..120, any::<bool>(), any::<u8>(), qty(), any::<u8>())
            .prop_map(|(id, bid, level, qty, form)| Op::Add { id, bid, level, qty, form }),
        3 => (any::<usize>(), qty(), any::<u8>()).prop_map(|(pick, qty, form)| Op::Qty { pick, qty, form }),
        2 => (any::<usize>(), any::<u8>(), prop::bool::weighted(0.1), any::<u8>())
            .prop_map(|(pick, level, flip, form)| Op::Move { pick, level, flip, form }),
        3 => any::<usize>().prop_map(|pick| Op::Remove { pick }),
        1 => (1000u64..1010).prop_map(|id| Op::RemoveUnknown { id }),
    ]
}

#[derive(Clone, Debug)]
struct Step {
    ops: Vec<Op>,
    checksum: bool,
}

fn step() -> impl Strategy<Value = Step> {
    (prop::collection::vec(op(), 1..8), prop::bool::weighted(0.4))
        .prop_map(|(ops, checksum)| Step { ops, checksum })
}

fn snapshot() -> impl Strategy<Value = Vec<(u64, bool, u8, u64, u8)>> {
    prop::collection::vec((1u64..120, any::<bool>(), any::<u8>(), qty(), any::<u8>()), 0..90)
}

/// `[id,price,amount]` for a `Set`.
fn set_entry(id: u64, r: &Resting) -> String {
    format!("[{id},{},{}]", decimal(r.price), r.token)
}

/// Resolves one op against the venue's book. Returns the wire entry, if the op means one.
fn resolve(venue: &mut Exchange, op: &Op) -> Option<String> {
    let keys: Vec<u64> = venue.orders.keys().copied().collect();
    let pick = |p: usize| keys.get(p % keys.len().max(1)).copied();
    match *op {
        Op::Add {
            id,
            bid,
            level,
            qty,
            form,
        } => {
            let side = side_of(bid);
            let r = Resting {
                side,
                price: price_of(side, level),
                qty,
                token: amount_token(side, qty, form),
            };
            let entry = set_entry(id, &r);
            venue.orders.insert(id, r);
            Some(entry)
        }
        Op::Qty { pick: p, qty, form } => {
            let id = pick(p)?;
            let r = venue.orders.get_mut(&id)?;
            r.qty = qty;
            r.token = amount_token(r.side, qty, form);
            Some(set_entry(id, r))
        }
        Op::Move {
            pick: p,
            level,
            flip,
            form,
        } => {
            let id = pick(p)?;
            let r = venue.orders.get_mut(&id)?;
            if flip {
                r.side = r.side.opposite();
            }
            r.price = price_of(r.side, level);
            r.token = amount_token(r.side, r.qty, form);
            Some(set_entry(id, r))
        }
        Op::Remove { pick: p } => {
            let id = pick(p)?;
            let r = venue.orders.remove(&id)?;
            let sign = if r.side == Side::Bid { "1" } else { "-1" };
            Some(format!("[{id},0,{sign}]"))
        }
        Op::RemoveUnknown { id } => Some(format!("[{id},0,-1]")),
    }
}

/// Applies the book events of `out` to `book` and checks the statuses. Returns the `verified`
/// flag of each batch.
fn apply(book: &mut Book, out: &Output) -> Vec<Option<bool>> {
    let mut verified = Vec::new();
    for event in &out.events {
        match event {
            MarketEvent::BookSnapshot { orders, meta, .. } => {
                assert_eq!(meta.verified, Some(false));
                book.apply_snapshot(orders).expect("snapshot applies");
            }
            MarketEvent::BookBatch { deltas, meta, .. } => {
                let mut changes = Vec::new();
                book.apply_batch(deltas, &mut changes).expect("batch applies");
                verified.push(meta.verified);
            }
            MarketEvent::Status { state, reason, .. } => {
                assert_eq!(*state, FeedState::Live, "unexpected status, reason {reason:?}");
            }
            other => panic!("unexpected event {other:?}"),
        }
    }
    verified
}

fn assert_same(book: &Book, venue: &Exchange) {
    assert_eq!(book.len(), venue.orders.len());
    for side in [Side::Bid, Side::Ask] {
        assert_eq!(
            book.top_by_price_then_id(side, DEPTH),
            venue.expected_top(side),
            "{side:?}"
        );
    }
}

/// The checksum over the book's own best 25, with the tokens the venue wrote for those ids.
fn book_checksum(book: &Book, venue: &Exchange) -> i32 {
    let side = |s: Side| -> Vec<(OrderId, &str)> {
        book.top_by_price_then_id(s, DEPTH)
            .into_iter()
            .map(|o| (o.id, venue.orders.get(&o.id.0).map_or("", |r| r.token.as_str())))
            .collect()
    };
    raw_book_checksum(&side(Side::Bid), &side(Side::Ask))
}

fn run(snap: &[(u64, bool, u8, u64, u8)], steps: &[Step]) {
    let mut v = Venue::with_default();
    v.subscribe(sub("BTC-USD", "tBTCUSD", Channel::Book));
    v.connect();
    v.subscribed_book(CHAN, "tBTCUSD");

    let mut venue = Exchange::default();
    for &(id, bid, level, qty, form) in snap {
        let side = side_of(bid);
        venue.orders.insert(
            id,
            Resting {
                side,
                price: price_of(side, level),
                qty,
                token: amount_token(side, qty, form),
            },
        );
    }
    // The venue's snapshot order: bids best first, then asks best first, ties by ascending id.
    let entries: Vec<String> = [Side::Bid, Side::Ask]
        .into_iter()
        .flat_map(|side| {
            let mut v: Vec<(u64, &Resting)> = venue
                .orders
                .iter()
                .filter(|(_, r)| r.side == side)
                .map(|(id, r)| (*id, r))
                .collect();
            v.sort_by(|a, b| {
                let p = match side {
                    Side::Bid => b.1.price.cmp(&a.1.price),
                    Side::Ask => a.1.price.cmp(&b.1.price),
                };
                p.then(a.0.cmp(&b.0))
            });
            v.into_iter().map(|(id, r)| set_entry(id, r)).collect::<Vec<_>>()
        })
        .collect();

    let mut book = Book::new();
    let out = v.data(CHAN, &format!("[{}]", entries.join(",")));
    assert_eq!(kinds(&out), ["book_snapshot", "status:live"]);
    apply(&mut book, &out);
    assert_same(&book, &venue);

    let mut checked = false;
    for (i, step) in steps.iter().enumerate() {
        let wire: Vec<String> = step.ops.iter().filter_map(|op| resolve(&mut venue, op)).collect();
        if !wire.is_empty() {
            // One entry alone goes out flat, as the venue does.
            let body = match wire.as_slice() {
                [one] if i % 2 == 0 => one.clone(),
                _ => format!("[{}]", wire.join(",")),
            };
            let out = v.data(CHAN, &body);
            let verified = apply(&mut book, &out);
            assert_eq!(
                verified,
                [Some(checked)],
                "one batch per frame, verified after a match"
            );
            assert_same(&book, &venue);
        }
        if step.checksum {
            let cs = venue.checksum();
            assert_eq!(
                book_checksum(&book, &venue),
                cs,
                "the book's top 25 is what the checksum covers"
            );
            let out = v.cs(CHAN, cs);
            assert!(out.events.is_empty(), "checksum rejected: {:?}", kinds(&out));
            assert!(out.send.is_empty(), "checksum caused a resubscribe");
            checked = true;
        }
    }
    assert_eq!(v.session.state(&market("BTC-USD")), Some(FeedState::Live));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn emitted_events_rebuild_the_checksummed_book(snap in snapshot(), steps in prop::collection::vec(step(), 1..40)) {
        run(&snap, &steps);
    }
}

/// The comparison is not vacuous: a wrong checksum is refused.
#[test]
fn a_wrong_checksum_resyncs() {
    let mut v = live_book(CHAN, "[[1,100,1],[2,101,-1]]");
    let good = raw_book_checksum(&[(OrderId(1), "1")], &[(OrderId(2), "-1")]);
    let out = v.cs(CHAN, good.wrapping_add(1));
    assert_eq!(kinds(&out), ["status:resyncing"]);
}

/// Queue order and id order differ at one price, past the 25th order.
#[test]
fn ties_past_the_window_follow_ids() {
    let ops: Vec<Op> = (1..=30u64)
        .rev()
        .map(|id| Op::Add {
            id,
            bid: true,
            level: 0,
            qty: SCALE,
            form: 0,
        })
        .collect();
    run(&[], &[Step { ops, checksum: true }]);
}

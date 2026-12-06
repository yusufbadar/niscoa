//! Properties of ARCHITECTURE 3.7 over random synthetic books, trades and orders.

mod common;

use std::collections::BTreeMap;

use common::*;
use niscoa_book::{Book, BookChange};
use niscoa_paper::{
    Liquidity, PaperAccount, PaperCancelReason, PaperEvent, PaperOrder, PaperOrderRequest, PaperSnapshot,
};
use niscoa_types::md::{FeedState, L3Delta, L3Order, Trade};
use niscoa_types::{Amount, OrderId, OrderKind, Price, Qty, Side, Tif};
use proptest::prelude::*;

const MID: i64 = 1_000;

fn price(ticks: i64) -> Price {
    Price::from_raw((MID + ticks) * 100_000_000)
}

fn lot(n: u64) -> Qty {
    Qty::from_raw(n * 10_000_000)
}

#[derive(Clone, Debug)]
enum Op {
    Set {
        id: u64,
        side: Side,
        depth: i64,
        lots: u64,
    },
    Remove {
        id: u64,
    },
    Reset,
    /// A print at the price of an open paper order, taken by the other side. Nothing when none is open.
    TradeAtPaper {
        pick: usize,
        lots: u64,
    },
    Trade {
        ticks: i64,
        lots: u64,
        taker: Side,
    },
    Place {
        side: Side,
        ticks: Option<i64>,
        lots: u64,
        ioc: bool,
        post_only: bool,
    },
    Cancel {
        id: u64,
    },
    Time {
        ms: u64,
    },
    State {
        state: FeedState,
    },
}

fn side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Bid), Just(Side::Ask)]
}

/// Ticks from the mid, mostly within two of it, where queues are short and trades land.
fn near_touch(reach: i64) -> impl Strategy<Value = i64> {
    prop_oneof![3 => -2..3i64, 1 => -reach..reach + 1]
}

fn op(with_trades: bool) -> impl Strategy<Value = Op> {
    let trade_weight = if with_trades { 4 } else { 0 };
    prop_oneof![
        6 => (1..24u64, side(), 0..6i64, 1..30u64)
            .prop_map(|(id, side, depth, lots)| Op::Set { id, side, depth, lots }),
        3 => (1..24u64).prop_map(|id| Op::Remove { id }),
        1 => Just(Op::Reset),
        trade_weight => (any::<usize>(), 1..60u64).prop_map(|(pick, lots)| Op::TradeAtPaper { pick, lots }),
        trade_weight => (near_touch(7), 1..120u64, side()).prop_map(|(ticks, lots, taker)| Op::Trade { ticks, lots, taker }),
        4 => (side(), proptest::option::weighted(0.85, near_touch(6)), 1..20u64, any::<bool>(), any::<bool>())
            .prop_map(|(side, ticks, lots, ioc, post_only)| Op::Place { side, ticks, lots, ioc, post_only }),
        1 => (1..12u64).prop_map(|id| Op::Cancel { id }),
        2 => (0..700u64).prop_map(|ms| Op::Time { ms }),
        1 => prop_oneof![
            8 => Just(FeedState::Live),
            1 => Just(FeedState::Stale),
            1 => Just(FeedState::Resyncing),
        ]
        .prop_map(|state| Op::State { state }),
    ]
}

/// Venue bids rest below the mid and asks above it, so the venue book never crosses.
fn venue_order(id: u64, side: Side, depth: i64, lots: u64) -> L3Order {
    let p = match side {
        Side::Bid => price(-1 - depth),
        Side::Ask => price(1 + depth),
    };
    L3Order {
        id: OrderId(id),
        side,
        price: p,
        qty: lot(lots),
    }
}

/// What one step did, for the checks.
#[derive(Default)]
struct StepRecord {
    events: Vec<PaperEvent>,
    changes: Vec<BookChange>,
    trade: Option<Trade>,
}

struct World {
    book: Book,
    account: PaperAccount,
    state: FeedState,
    now: u64,
}

impl World {
    fn new() -> Self {
        let mut account = PaperAccount::new(Default::default(), T0);
        account.set_market(spec(8));
        let mut world = Self {
            book: Book::new(),
            account,
            state: FeedState::Live,
            now: T0,
        };
        let mut orders = Vec::new();
        for i in 0..10 {
            orders.push(venue_order(100 + i, Side::Bid, (i % 4) as i64, 5 + i));
            orders.push(venue_order(200 + i, Side::Ask, (i % 4) as i64, 5 + i));
        }
        world.book.apply_snapshot(&orders).unwrap();
        let mut out = Vec::new();
        world.account.on_book_reset(&btc(), &world.book, T0, &mut out);
        world
    }

    /// Runs one step. Panics if the account changed the book.
    fn step(&mut self, op: &Op) -> StepRecord {
        self.now += 7;
        let mut record = StepRecord::default();
        let market = btc();
        match op {
            Op::Set {
                id,
                side,
                depth,
                lots,
            } => {
                let delta = L3Delta::Set(venue_order(*id, *side, *depth, *lots));
                self.book.apply_delta(&delta, &mut record.changes).unwrap();
                let before = self.book.state_hash();
                self.account.on_book_changes(
                    &market,
                    &record.changes,
                    &self.book,
                    self.now,
                    &mut record.events,
                );
                assert_eq!(self.book.state_hash(), before);
            }
            Op::Remove { id } => {
                let delta = L3Delta::Remove {
                    id: OrderId(*id),
                    side: Side::Bid,
                };
                self.book.apply_delta(&delta, &mut record.changes).unwrap();
                let before = self.book.state_hash();
                self.account.on_book_changes(
                    &market,
                    &record.changes,
                    &self.book,
                    self.now,
                    &mut record.events,
                );
                assert_eq!(self.book.state_hash(), before);
            }
            Op::Reset => {
                let mut orders = Vec::new();
                for side in [Side::Bid, Side::Ask] {
                    for level in self.book.levels(side) {
                        orders.extend(self.book.orders_at(side, level.price));
                    }
                }
                // A snapshot sorts each level by id, as Bitfinex does.
                orders.sort_by_key(|o| (o.side, o.price, o.id));
                self.book.apply_snapshot(&orders).unwrap();
                let before = self.book.state_hash();
                self.account
                    .on_book_reset(&market, &self.book, self.now, &mut record.events);
                assert_eq!(self.book.state_hash(), before);
            }
            Op::Trade { .. } | Op::TradeAtPaper { .. } => {
                let (trade_price, taker) = match *op {
                    Op::Trade { ticks, taker, .. } => (price(ticks), taker),
                    Op::TradeAtPaper { pick, .. } => {
                        let open = self.account.orders();
                        let Some(order) = open.get(pick % open.len().max(1)) else {
                            return record;
                        };
                        (order.price.unwrap(), order.request.side.opposite())
                    }
                    _ => unreachable!(),
                };
                let (Op::Trade { lots, .. } | Op::TradeAtPaper { lots, .. }) = *op else {
                    unreachable!()
                };
                let trade = Trade {
                    id: self.now,
                    time_ms: self.now,
                    price: trade_price,
                    qty: lot(lots),
                    taker_side: taker,
                };
                let before = self.book.state_hash();
                self.account.on_trade(
                    &market,
                    &trade,
                    &self.book,
                    self.state,
                    self.now,
                    &mut record.events,
                );
                assert_eq!(self.book.state_hash(), before);
                record.trade = Some(trade);
            }
            Op::Place {
                side,
                ticks,
                lots,
                ioc,
                post_only,
            } => {
                let request = PaperOrderRequest {
                    market,
                    side: *side,
                    kind: ticks.map_or(OrderKind::Market, |t| OrderKind::Limit(price(t))),
                    qty: lot(*lots),
                    tif: if *ioc { Tif::Ioc } else { Tif::Gtc },
                    post_only: *post_only,
                };
                let before = self.book.state_hash();
                let _ = self
                    .account
                    .place(request, &self.book, self.state, self.now, &mut record.events);
                assert_eq!(self.book.state_hash(), before);
            }
            Op::Cancel { id } => {
                let _ = self.account.cancel(OrderId(*id), self.now, &mut record.events);
            }
            Op::Time { ms } => {
                self.now += ms;
                self.account.on_time(self.now, &mut record.events);
            }
            Op::State { state } => {
                self.state = *state;
                self.account
                    .on_state(&market, *state, self.now, &mut record.events);
            }
        }
        record
    }
}

fn open_orders(account: &PaperAccount) -> BTreeMap<OrderId, PaperOrder> {
    account.orders().into_iter().map(|o| (o.id, o)).collect()
}

fn ops(with_trades: bool) -> impl Strategy<Value = Vec<Op>> {
    proptest::collection::vec(op(with_trades), 1..120)
}

fn orders_in(events: &[PaperEvent]) -> Vec<&PaperOrder> {
    events
        .iter()
        .filter_map(|e| match e {
            PaperEvent::Accepted { order }
            | PaperEvent::Filled { order, .. }
            | PaperEvent::Cancelled { order, .. } => Some(order),
            PaperEvent::EstimatedChanged { .. } => None,
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn ahead_grows_only_by_an_increase_or_a_window_entry(ops in ops(true)) {
        let mut world = World::new();
        for op in &ops {
            let before = open_orders(&world.account);
            let record = world.step(op);
            for (id, after) in open_orders(&world.account) {
                let (Some(old), Some(new)) = (before.get(&id).and_then(|o| o.queue), after.queue) else {
                    continue;
                };
                if new.qty_ahead <= old.qty_ahead {
                    continue;
                }
                let price = after.price.unwrap();
                let increased = record.changes.iter().any(|c| matches!(c,
                    BookChange::Increased { order, .. } if order.side == after.request.side && order.price == price));
                let entered = record.events.iter().any(|e| matches!(e,
                    PaperEvent::EstimatedChanged { order_id, estimated: false } if *order_id == id));
                prop_assert!(increased || entered, "ahead of {id:?} grew on {op:?}");
            }
        }
    }

    #[test]
    fn cumulative_fill_never_exceeds_the_order_quantity(ops in ops(true)) {
        let mut world = World::new();
        let mut filled: BTreeMap<OrderId, Qty> = BTreeMap::new();
        let mut quantity: BTreeMap<OrderId, Qty> = BTreeMap::new();
        for op in &ops {
            let record = world.step(op);
            for order in orders_in(&record.events) {
                prop_assert_eq!(order.filled.checked_add(order.remaining), Some(order.request.qty));
                quantity.insert(order.id, order.request.qty);
            }
            for fill in fills(&record.events) {
                let total = filled.entry(fill.order_id).or_insert(Qty::ZERO);
                *total = total.checked_add(fill.qty).unwrap();
                prop_assert!(*total <= quantity[&fill.order_id]);
            }
        }
    }

    #[test]
    fn with_no_trades_and_no_crossing_there_is_no_fill(ops in ops(false)) {
        let mut world = World::new();
        for op in &ops {
            // Post-only orders never take, so nothing crosses.
            let op = match op {
                Op::Place { side, ticks: Some(t), lots, .. } => Op::Place {
                    side: *side, ticks: Some(*t), lots: *lots, ioc: false, post_only: true,
                },
                Op::Place { .. } => continue,
                other => other.clone(),
            };
            let record = world.step(&op);
            prop_assert!(fills(&record.events).is_empty(), "fill on {op:?}");
        }
    }

    #[test]
    fn maker_fills_at_a_price_never_exceed_the_trade_volume_there(ops in ops(true)) {
        // Checked per trade: the maker fills one print produces outside rule 8 sit at its price and
        // add up to no more than its quantity. Book changes, orders and time produce none.
        let mut world = World::new();
        for op in &ops {
            let record = world.step(op);
            let mut made = Amount::ZERO;
            for fill in fills(&record.events) {
                if fill.liquidity == Liquidity::Maker && !fill.trade_through {
                    let trade = record.trade.as_ref();
                    prop_assert_eq!(trade.map(|t| t.price), Some(fill.price), "on {:?}", op);
                    made = made.checked_add(Amount::from(fill.qty)).unwrap();
                }
            }
            if let Some(trade) = record.trade {
                prop_assert!(made <= Amount::from(trade.qty), "on {:?}", op);
            }
        }
    }

    #[test]
    fn cash_always_covers_the_reservations(ops in ops(true)) {
        let mut world = World::new();
        for op in &ops {
            world.step(op);
            prop_assert!(world.account.reserved_cash() <= world.account.cash(), "after {op:?}");
            for position in world.account.positions() {
                let selling = world.account.orders().iter()
                    .filter(|o| o.request.side == Side::Ask)
                    .fold(Qty::ZERO, |sum, o| sum.checked_add(o.remaining).unwrap());
                prop_assert!(selling <= position.qty);
            }
        }
    }

    #[test]
    fn snapshot_restore_snapshot_is_stable_apart_from_the_cancelled_orders(ops in ops(true)) {
        let mut world = World::new();
        for op in &ops {
            world.step(op);
        }
        let first = world.account.snapshot();
        let json = serde_json::to_string(&first).unwrap();
        let decoded = serde_json::from_str::<PaperSnapshot>(&json).unwrap();
        prop_assert_eq!(&decoded, &first);

        let mut out = Vec::new();
        let restored = PaperAccount::restore(decoded, world.now, &mut out).unwrap();
        let second = restored.snapshot();
        let json = serde_json::to_string(&second).unwrap();
        prop_assert_eq!(&serde_json::from_str::<PaperSnapshot>(&json).unwrap(), &second);

        let cancelled: Vec<_> = out.iter().map(|e| match e {
            PaperEvent::Cancelled { order, reason: PaperCancelReason::Restored } => order.id,
            other => panic!("restore emitted {other:?}"),
        }).collect();
        prop_assert_eq!(cancelled, first.orders.iter().map(|o| o.id).collect::<Vec<_>>());
        prop_assert!(second.orders.is_empty());
        prop_assert_eq!(&second.config, &first.config);
        prop_assert_eq!(second.cash, first.cash);
        prop_assert_eq!(&second.positions, &first.positions);
        prop_assert_eq!(second.next_order_id, first.next_order_id);
        prop_assert_eq!(&second.equity_curve, &first.equity_curve);
        prop_assert_eq!(second.equity_curve_dropped, first.equity_curve_dropped);
        prop_assert_eq!(&second.stats, &first.stats);
        prop_assert_eq!(&second.journal[..first.journal.len()], &first.journal[..]);
        prop_assert_eq!(second.journal.len(), first.journal.len() + first.orders.len());

        // With no open orders left, a second round trip changes nothing.
        let mut out = Vec::new();
        let third = PaperAccount::restore(second.clone(), world.now, &mut out).unwrap().snapshot();
        prop_assert!(out.is_empty());
        prop_assert_eq!(third, second);
    }
}

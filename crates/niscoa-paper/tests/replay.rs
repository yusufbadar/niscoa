//! Replay: a synthetic tape of market events with scripted orders, run twice, gives identical events
//! and `state_hash`. No recorded venue data is used.

mod common;

use common::*;
use niscoa_paper::{PaperEvent, PaperOrderRequest};
use niscoa_types::md::{BookMeta, FeedState, L3Delta, L3Order, MarketEvent, Trade};
use niscoa_types::{OrderId, OrderKind, Price, Qty, Side, Tif};

/// A small deterministic generator, so the tape is the same on every run and target.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

enum Step {
    Market(MarketEvent),
    Place(PaperOrderRequest),
    Cancel(OrderId),
    Time(u64),
}

const MID: i64 = 10_000;

fn price(ticks_from_mid: i64) -> Price {
    Price::from_raw((MID + ticks_from_mid) * 100_000_000)
}

fn lot(n: u64) -> Qty {
    Qty::from_raw(n * 1_000_000)
}

/// A tape around a mid of 10 000 with one-unit ticks: a snapshot, live status, then batches, trades,
/// trade snapshots, status changes, time, and paper orders and cancels.
fn tape(seed: u64, len: usize) -> Vec<Step> {
    let mut rng = Lcg(seed);
    let mut steps = Vec::new();
    let mut next_venue = 1_000u64;
    let mut live_ids: Vec<(u64, Side)> = Vec::new();
    let mut orders = Vec::new();
    for i in 0..30 {
        let side = if i % 2 == 0 { Side::Bid } else { Side::Ask };
        let ticks = 1 + (i / 2) as i64 % 8;
        let p = if side == Side::Bid {
            price(-ticks)
        } else {
            price(ticks)
        };
        orders.push(L3Order {
            id: OrderId(next_venue),
            side,
            price: p,
            qty: lot(1 + rng.below(50)),
        });
        live_ids.push((next_venue, side));
        next_venue += 1;
    }
    steps.push(Step::Market(MarketEvent::BookSnapshot {
        market: btc(),
        meta: BookMeta::default(),
        depth: Some(12),
        orders,
    }));
    steps.push(Step::Market(MarketEvent::Status {
        market: btc(),
        state: FeedState::Live,
        reason: None,
    }));
    let mut paper_ids = 0u64;
    for _ in 0..len {
        match rng.below(20) {
            0..=7 => {
                let mut deltas = Vec::new();
                for _ in 0..1 + rng.below(3) {
                    let side = if rng.below(2) == 0 { Side::Bid } else { Side::Ask };
                    let ticks = 1 + rng.below(8) as i64;
                    let p = if side == Side::Bid {
                        price(-ticks)
                    } else {
                        price(ticks)
                    };
                    match rng.below(4) {
                        0 if !live_ids.is_empty() => {
                            let (id, side) = live_ids.swap_remove(rng.below(live_ids.len() as u64) as usize);
                            deltas.push(L3Delta::Remove {
                                id: OrderId(id),
                                side,
                            });
                        }
                        1 if !live_ids.is_empty() => {
                            let (id, side) = live_ids[rng.below(live_ids.len() as u64) as usize];
                            let ticks = 1 + rng.below(8) as i64;
                            let p = if side == Side::Bid {
                                price(-ticks)
                            } else {
                                price(ticks)
                            };
                            deltas.push(L3Delta::Set(L3Order {
                                id: OrderId(id),
                                side,
                                price: p,
                                qty: lot(1 + rng.below(50)),
                            }));
                        }
                        _ => {
                            deltas.push(L3Delta::Set(L3Order {
                                id: OrderId(next_venue),
                                side,
                                price: p,
                                qty: lot(1 + rng.below(50)),
                            }));
                            live_ids.push((next_venue, side));
                            next_venue += 1;
                        }
                    }
                }
                steps.push(Step::Market(MarketEvent::BookBatch {
                    market: btc(),
                    meta: BookMeta::default(),
                    deltas,
                }));
            }
            8..=11 => {
                let taker = if rng.below(2) == 0 { Side::Bid } else { Side::Ask };
                let ticks = rng.below(10) as i64 - 5;
                steps.push(Step::Market(MarketEvent::Trade {
                    market: btc(),
                    trade: Trade {
                        id: rng.next(),
                        time_ms: 0,
                        price: price(ticks),
                        qty: lot(1 + rng.below(40)),
                        taker_side: taker,
                    },
                }));
            }
            12 => steps.push(Step::Market(MarketEvent::TradeSnapshot {
                market: btc(),
                trades: vec![Trade {
                    id: rng.next(),
                    time_ms: 0,
                    price: price(0),
                    qty: lot(1_000),
                    taker_side: Side::Ask,
                }],
            })),
            13 => {
                let state = match rng.below(6) {
                    0 => FeedState::Stale,
                    1 => FeedState::Resyncing,
                    _ => FeedState::Live,
                };
                steps.push(Step::Market(MarketEvent::Status {
                    market: btc(),
                    state,
                    reason: None,
                }));
            }
            14 | 15 => steps.push(Step::Time(1 + rng.below(800))),
            16..=18 => {
                let side = if rng.below(3) == 0 { Side::Ask } else { Side::Bid };
                let kind = if rng.below(5) == 0 {
                    OrderKind::Market
                } else {
                    let ticks = rng.below(9) as i64 - 4;
                    OrderKind::Limit(price(ticks))
                };
                let tif = if rng.below(4) == 0 { Tif::Ioc } else { Tif::Gtc };
                steps.push(Step::Place(PaperOrderRequest {
                    market: btc(),
                    side,
                    kind,
                    qty: lot(1 + rng.below(30)),
                    tif,
                    post_only: rng.below(6) == 0,
                }));
                paper_ids += 1;
            }
            _ => {
                if paper_ids > 0 {
                    steps.push(Step::Cancel(OrderId(1 + rng.below(paper_ids))));
                }
            }
        }
    }
    steps
}

fn run(steps: &[Step]) -> (Vec<PaperEvent>, Vec<u64>, Harness) {
    let mut h = Harness::new(12);
    let mut hashes = Vec::new();
    for step in steps {
        h.advance(1);
        match step {
            Step::Market(event) => h.feed(event),
            Step::Place(request) => {
                let _ = h.place(request.clone());
            }
            Step::Cancel(id) => {
                let _ = h.cancel(*id);
            }
            Step::Time(ms) => {
                h.advance(*ms);
                h.tick();
            }
        }
        hashes.push(h.account.state_hash());
    }
    let events = h.events.clone();
    (events, hashes, h)
}

#[test]
fn a_synthetic_tape_replays_identically() {
    for seed in [1, 7, 42, 2026] {
        let steps = tape(seed, 2_000);
        let (events_a, hashes_a, a) = run(&steps);
        let (events_b, hashes_b, b) = run(&steps);
        assert_eq!(events_a, events_b, "seed {seed}");
        assert_eq!(hashes_a, hashes_b, "seed {seed}");
        assert_eq!(a.account.state_hash(), b.account.state_hash());
        assert_eq!(
            serde_json::to_string(&a.account.snapshot()).unwrap(),
            serde_json::to_string(&b.account.snapshot()).unwrap()
        );
        // The tape exercises the engine: orders are accepted, filled and cancelled.
        assert!(
            events_a.iter().any(|e| matches!(e, PaperEvent::Filled { .. })),
            "seed {seed}"
        );
        assert!(
            events_a.iter().any(|e| matches!(e, PaperEvent::Cancelled { .. })),
            "seed {seed}"
        );
        // The state hash moves as the account changes.
        assert!(hashes_a.windows(2).any(|w| w[0] != w[1]));
    }
}

#[test]
fn different_histories_give_different_hashes() {
    let (_, _, a) = run(&tape(3, 500));
    let (_, _, b) = run(&tape(4, 500));
    assert_ne!(a.account.state_hash(), b.account.state_hash());
}

#[test]
fn a_scripted_tape_gives_the_expected_story() {
    let mut h = Harness::new(25);
    let tape = [
        MarketEvent::Status {
            market: btc(),
            state: FeedState::Subscribing,
            reason: None,
        },
        MarketEvent::BookSnapshot {
            market: btc(),
            meta: BookMeta::default(),
            depth: Some(25),
            orders: vec![bid(1, "99", "1"), bid(2, "99", "1"), ask(3, "100", "1")],
        },
        MarketEvent::Status {
            market: btc(),
            state: FeedState::Live,
            reason: None,
        },
    ];
    for event in &tape {
        h.feed(event);
    }
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    assert_eq!(h.ahead(id), Some(amt("2")));
    // id 1 is filled by a seller: the book change and the print arrive in one venue fill.
    h.feed(&MarketEvent::BookBatch {
        market: btc(),
        meta: BookMeta::default(),
        deltas: vec![L3Delta::Remove {
            id: OrderId(1),
            side: Side::Bid,
        }],
    });
    h.advance(20);
    h.feed(&MarketEvent::Trade {
        market: btc(),
        trade: Trade {
            id: 9,
            time_ms: h.now,
            price: px("99"),
            qty: qty("1"),
            taker_side: Side::Ask,
        },
    });
    assert_eq!(h.ahead(id), Some(amt("1")));
    assert!(h.fills().is_empty());
    h.advance(20);
    h.feed(&MarketEvent::Trade {
        market: btc(),
        trade: Trade {
            id: 10,
            time_ms: h.now,
            price: px("99"),
            qty: qty("1.5"),
            taker_side: Side::Ask,
        },
    });
    assert_eq!(filled_qty(&h.events, id), qty("0.5"));
}

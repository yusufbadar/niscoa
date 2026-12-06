//! Book and matching throughput on a book of 10,000 resting orders.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use niscoa_book::{Book, MatchingBook, NewOrder};
use niscoa_types::md::{L3Delta, L3Order};
use niscoa_types::{OrderId, Price, Qty, Side, Tif};

const RESTING: u64 = 10_000;

/// A fixed linear congruential sequence, so every run sees the same input.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        self.0 >> 33
    }
}

fn resting_order(rng: &mut Lcg, id: u64) -> L3Order {
    let side = if rng.next().is_multiple_of(2) {
        Side::Bid
    } else {
        Side::Ask
    };
    // Bids below 10,000 and asks above it, 500 levels per side.
    let offset = (rng.next() % 500) as i64 + 1;
    let price = match side {
        Side::Bid => 10_000 - offset,
        Side::Ask => 10_000 + offset,
    };
    L3Order {
        id: OrderId(id),
        side,
        price: Price::from_raw(price),
        qty: Qty::from_raw(rng.next() % 1_000 + 1),
    }
}

fn filled_book() -> (Book, Vec<L3Order>) {
    let mut rng = Lcg(7);
    let orders: Vec<L3Order> = (0..RESTING).map(|id| resting_order(&mut rng, id)).collect();
    let mut book = Book::new();
    book.apply_snapshot(&orders).unwrap();
    (book, orders)
}

fn deltas(c: &mut Criterion) {
    let (book, orders) = filled_book();
    let mut rng = Lcg(11);
    let mut tape = Vec::new();
    for _ in 0..1_000 {
        let pick = orders[(rng.next() % RESTING) as usize];
        let delta = match rng.next() % 3 {
            0 => L3Delta::Set(L3Order {
                qty: Qty::from_raw(rng.next() % 1_000 + 1),
                ..pick
            }),
            1 => L3Delta::Set(resting_order(&mut rng, pick.id.0)),
            _ => L3Delta::Remove {
                id: pick.id,
                side: pick.side,
            },
        };
        tape.push(delta);
    }
    c.bench_function("apply_batch 1000 deltas on 10k orders", |b| {
        let mut out = Vec::new();
        b.iter_batched_ref(
            || book.clone(),
            |book| {
                out.clear();
                book.apply_batch(black_box(&tape), &mut out).unwrap();
            },
            criterion::BatchSize::LargeInput,
        );
    });
    c.bench_function("depth 25 grouped on 10k orders", |b| {
        b.iter(|| black_box(book.depth(Side::Bid, 25, Some(Price::from_raw(10)))));
    });
    c.bench_function("top_by_price_then_id 25 on 10k orders", |b| {
        b.iter(|| black_box(book.top_by_price_then_id(Side::Ask, 25)));
    });
}

fn matching(c: &mut Criterion) {
    let (_, orders) = filled_book();
    let mut engine = MatchingBook::new();
    let (mut events, mut changes) = (Vec::new(), Vec::new());
    for (i, order) in orders.iter().enumerate() {
        let submit = NewOrder {
            id: order.id,
            owner: i as u64 % 16,
            side: order.side,
            price: order.price,
            qty: order.qty,
            tif: Tif::Gtc,
            post_only: false,
        };
        engine.submit(submit, &mut events, &mut changes);
    }
    let sweep = NewOrder {
        id: OrderId(u64::MAX),
        owner: 99,
        side: Side::Bid,
        price: Price::from_raw(10_020),
        qty: Qty::from_raw(5_000),
        tif: Tif::Ioc,
        post_only: false,
    };
    c.bench_function("ioc sweep of 20 levels on 10k orders", |b| {
        b.iter_batched_ref(
            || engine.clone(),
            |engine| {
                events.clear();
                changes.clear();
                engine.submit(black_box(sweep), &mut events, &mut changes);
            },
            criterion::BatchSize::LargeInput,
        );
    });
}

criterion_group!(benches, deltas, matching);
criterion_main!(benches);

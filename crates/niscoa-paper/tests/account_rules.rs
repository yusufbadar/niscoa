//! Account rules of ARCHITECTURE 3.7: refusals, rounding, reservations, fees, positions, P&L, equity,
//! drawdown, the journal and the equity curve. Money values are computed by hand in the comments.

mod common;

use common::*;
use niscoa_paper::{
    EQUITY_CURVE_CAPACITY, EQUITY_INTERVAL_MS, EquityPoint, JOURNAL_CAPACITY, PaperCancelReason, PaperConfig,
    PaperEvent, PaperMarket, PaperReject,
};
use niscoa_types::{Notional, OrderId, OrderKind, Side};

fn notional(text: &str) -> Notional {
    Notional::parse(text).unwrap()
}

// ---- refusals ----------------------------------------------------------------------------------

#[test]
fn unknown_market_and_foreign_quote_are_refused() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    let mut request = limit(Side::Bid, "99", "1");
    request.market = "ETH-USD".parse().unwrap();
    assert_eq!(h.place(request), Err(PaperReject::UnknownMarket));

    let eur: niscoa_types::MarketId = "BTC-EUR".parse().unwrap();
    h.account.set_market(PaperMarket {
        market: eur.clone(),
        ..spec(25)
    });
    let mut request = limit(Side::Bid, "99", "1");
    request.market = eur;
    assert_eq!(h.place(request), Err(PaperReject::QuoteNotSupported));
    assert!(h.events.is_empty());
    assert_eq!(h.account.stats().orders_placed, 0);
}

#[test]
fn quantities_below_the_minimum_and_bad_prices_are_refused() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    assert_eq!(
        h.place(limit(Side::Bid, "99", "0.00009")),
        Err(PaperReject::BelowMinQty)
    );
    assert_eq!(
        h.place(limit(Side::Bid, "99", "0")),
        Err(PaperReject::BelowMinQty)
    );
    assert_eq!(
        h.place(limit(Side::Bid, "0", "1")),
        Err(PaperReject::InvalidPrice)
    );
    assert_eq!(
        h.place(limit(Side::Bid, "-1", "1")),
        Err(PaperReject::InvalidPrice)
    );
    assert!(h.place(limit(Side::Bid, "99", "0.0001")).is_ok());
}

#[test]
fn a_zero_quantity_is_refused_even_with_no_minimum() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    h.account.set_market(PaperMarket {
        min_qty: qty("0"),
        ..spec(25)
    });
    assert_eq!(
        h.place(limit(Side::Bid, "99", "0")),
        Err(PaperReject::BelowMinQty)
    );
}

#[test]
fn a_buy_needs_free_cash_for_price_times_qty_plus_the_taker_fee() {
    // 1 at 100 reserves 100 + 0.2 (20 bps).
    let config = PaperConfig {
        starting_cash: amt("100.2"),
        ..PaperConfig::default()
    };
    let mut h = Harness::with_config(config.clone(), 25);
    h.snapshot(&[ask(1, "101", "1")]);
    let id = h.place(limit(Side::Bid, "100", "1")).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("100.2"));
    assert_eq!(h.account.cash(), amt("100.2"));
    assert_eq!(
        h.place(limit(Side::Bid, "1", "0.0001")),
        Err(PaperReject::InsufficientCash)
    );
    h.cancel(id).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("0"));

    let short = PaperConfig {
        starting_cash: amt("100.19999999"),
        ..config
    };
    let mut h = Harness::with_config(short, 25);
    h.snapshot(&[ask(1, "101", "1")]);
    assert_eq!(
        h.place(limit(Side::Bid, "100", "1")),
        Err(PaperReject::InsufficientCash)
    );
}

#[test]
fn a_market_buy_reserves_at_the_worst_price_it_would_take() {
    // Worst visible price for 2 is 101: 202 + 0.404 = 202.404.
    let config = PaperConfig {
        starting_cash: amt("202.40399999"),
        ..PaperConfig::default()
    };
    let mut h = Harness::with_config(config, 25);
    h.snapshot(&[ask(1, "100", "1"), ask(2, "101", "1")]);
    assert_eq!(
        h.place(market_order(Side::Bid, "2")),
        Err(PaperReject::InsufficientCash)
    );
    assert!(h.place(market_order(Side::Bid, "1.9")).is_ok());
}

#[test]
fn a_sell_needs_the_position_minus_open_sells() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    assert_eq!(
        h.place(limit(Side::Ask, "105", "1")),
        Err(PaperReject::InsufficientPosition)
    );
    h.place(market_order(Side::Bid, "2")).unwrap();
    h.place(limit(Side::Ask, "105", "1.5")).unwrap();
    assert_eq!(
        h.place(limit(Side::Ask, "106", "0.6")),
        Err(PaperReject::InsufficientPosition)
    );
    assert!(h.place(limit(Side::Ask, "106", "0.5")).is_ok());
    assert_eq!(
        h.place(market_order(Side::Ask, "0.0001")),
        Err(PaperReject::InsufficientPosition)
    );
}

#[test]
fn cancel_refuses_unknown_and_closed_orders() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    assert_eq!(h.cancel(OrderId(0)), Err(PaperReject::UnknownOrder));
    assert_eq!(h.cancel(OrderId(1)), Err(PaperReject::UnknownOrder));
    let filled = h.place(market_order(Side::Bid, "1")).unwrap();
    let open = h.place(limit(Side::Bid, "98", "1")).unwrap();
    assert_eq!(h.cancel(filled), Err(PaperReject::OrderNotOpen));
    h.take_events();
    assert_eq!(h.cancel(open), Ok(()));
    match h.events.as_slice() {
        [PaperEvent::Cancelled { order, reason }] => {
            assert_eq!(*reason, PaperCancelReason::Requested);
            assert_eq!(order.id, open);
            assert!(order.queue.is_none());
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(h.cancel(open), Err(PaperReject::OrderNotOpen));
    assert_eq!(h.cancel(OrderId(open.0 + 1)), Err(PaperReject::UnknownOrder));
}

#[test]
fn order_ids_count_up_from_one_and_refusals_use_none() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    assert_eq!(h.place(limit(Side::Bid, "98", "1")), Ok(OrderId(1)));
    assert!(h.place(limit(Side::Ask, "98", "1")).is_err());
    assert_eq!(h.place(limit(Side::Bid, "97", "1")), Ok(OrderId(2)));
    assert_eq!(h.account.stats().orders_placed, 2);
}

// ---- limit price rounding ----------------------------------------------------------------------

#[test]
fn limit_prices_round_to_the_venue_digits_toward_the_passive_side() {
    let mut h = Harness::live(25, &[bid(9, "1", "5"), ask(1, "50000", "5")]);
    h.account.set_market(PaperMarket {
        price_sig_digits: 5,
        ..spec(25)
    });
    let cases = [
        (Side::Bid, "43782.5", "43782"),
        (Side::Bid, "1.23456789", "1.2345"),
        (Side::Bid, "43782", "43782"),
        (Side::Bid, "0.00012345", "0.00012345"),
        (Side::Bid, "1.2", "1.2"),
    ];
    for (side, given, expected) in cases {
        let id = h.place(limit(side, given, "0.001")).unwrap();
        let order = h.order(id).unwrap();
        assert_eq!(order.price, Some(px(expected)), "{given}");
        assert_eq!(order.request.kind, OrderKind::Limit(px(given)));
    }
    h.place(market_order(Side::Bid, "1")).unwrap();
    for (given, expected) in [
        ("43782.5", "43783"),
        ("1.23456789", "1.2346"),
        ("99999.5", "100000"),
    ] {
        let id = h.place(limit(Side::Ask, given, "0.001")).unwrap();
        assert_eq!(h.order(id).unwrap().price, Some(px(expected)), "{given}");
    }
}

#[test]
fn rounding_happens_before_the_cross_check() {
    // A buy at 100.4 rounds down to 100 with three digits, and then does not reach the ask at 100.1.
    let mut h = Harness::live(25, &[ask(1, "100.1", "5")]);
    h.account.set_market(PaperMarket {
        price_sig_digits: 3,
        ..spec(25)
    });
    let mut request = limit(Side::Bid, "100.4", "1");
    request.post_only = true;
    let id = h.place(request).unwrap();
    assert_eq!(h.order(id).unwrap().price, Some(px("100")));
}

// ---- fees, positions, P&L, equity, drawdown ----------------------------------------------------

#[test]
fn fees_average_cost_realised_pnl_and_drawdown_against_hand_computed_values() {
    let mut h = Harness::live(25, &[bid(3, "99", "1"), ask(1, "100", "1"), ask(2, "101", "1")]);

    // Market buy 1.5: 1 at 100 and 0.5 at 101, taker 20 bps.
    // Fees 0.2 and 0.101. Cash 100000 - 100.2 - 50.601 = 99849.199.
    h.place(market_order(Side::Bid, "1.5")).unwrap();
    let fees: Vec<_> = h.fills().iter().map(|f| f.fee).collect();
    assert_eq!(fees, vec![amt("0.2"), amt("0.101")]);
    assert_eq!(h.account.cash(), amt("99849.199"));
    assert_eq!(h.account.reserved_cash(), amt("0"));

    // Average cost includes the buy fees. Cost basis 100 + 0.2 + 50.5 + 0.101 = 150.801.
    // 150.801 / 1.5 = 100.534 exactly, so the round-up changes nothing.
    let position = &h.account.positions()[0];
    assert_eq!(position.qty, qty("1.5"));
    assert_eq!(position.avg_cost, px("100.534"));
    assert_eq!(position.fees, amt("0.301"));
    assert_eq!(position.realized_pnl, notional("0"));

    // Mark is the middle of 99 and 100. Equity 99849.199 + 1.5 * 99.5 = 99998.449.
    assert_eq!(h.account.mark_price(&btc()), Some(px("99.5")));
    assert_eq!(h.account.equity(), amt("99998.449"));
    // Unrealised (99.5 - 100.534) * 1.5 = -1.034 * 1.5 = -1.551.
    assert_eq!(h.account.unrealized_pnl(&btc()), Some(notional("-1.551")));

    // Sell 1 at 102 rests and fills on a trade through 103 as maker, 10 bps: fee 0.102.
    // Cash 99849.199 + 102 - 0.102 = 99951.097.
    // Realised (102 - 100.534) * 1 - 0.102 = 1.466 - 0.102 = 1.364.
    h.place(limit(Side::Ask, "102", "1")).unwrap();
    h.trade("103", "0.5", Side::Bid);
    assert_eq!(h.account.cash(), amt("99951.097"));
    let position = &h.account.positions()[0];
    assert_eq!(position.qty, qty("0.5"));
    assert_eq!(position.avg_cost, px("100.534"));
    assert_eq!(position.realized_pnl, notional("1.364"));
    assert_eq!(position.fees, amt("0.403"));

    // Market sell 0.5 at 99, taker: proceeds 49.5, fee 0.099.
    // Realised (99 - 100.534) * 0.5 = -1.534 * 0.5 = -0.767, minus 0.099 = -0.866.
    // Position total 1.364 - 0.866 = 0.498: the cash gained over the round trip, every fee paid.
    h.place(market_order(Side::Ask, "0.5")).unwrap();
    assert_eq!(h.account.cash(), amt("100000.498"));
    let position = &h.account.positions()[0];
    assert_eq!(position.qty, qty("0"));
    assert_eq!(position.avg_cost, px("0"));
    assert_eq!(position.realized_pnl, notional("0.498"));
    assert_eq!(position.fees, amt("0.502"));

    let stats = h.account.stats();
    assert_eq!(stats.orders_placed, 3);
    assert_eq!(stats.fills, 4);
    assert_eq!(stats.volume_quote, amt("302"));
    assert_eq!(stats.fees_paid, amt("0.502"));
    assert_eq!(stats.realized_pnl, notional("0.498"));
    assert_eq!(stats.closing_fills, 2);
    // 1.364 wins. -0.866 does not.
    assert_eq!(stats.winning_fills, 1);

    // Equity after each fill: 99999.3, 99998.449, 100000.847, 100000.498. The deepest fall from the
    // starting 100000 is 1.551.
    let curve: Vec<_> = h.account.equity_curve().iter().map(|p| p.equity).collect();
    assert_eq!(
        curve,
        vec![
            amt("100000"),
            amt("99999.3"),
            amt("99998.449"),
            amt("100000.847"),
            amt("100000.498")
        ]
    );
    assert_eq!(stats.max_drawdown, amt("1.551"));
}

#[test]
fn buy_fees_enter_the_average_cost_rounded_up_once() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100.00000001", "3")]);

    // Market buy 3 at 100.00000001, taker 20 bps.
    // Notional 3 * 100.00000001 = 300.00000003. Fee ceil(300.00000003 * 20 / 10000)
    // = ceil(0.60000000006) = 0.60000001.
    h.place(market_order(Side::Bid, "3")).unwrap();
    assert_eq!(h.fills()[0].fee, amt("0.60000001"));

    // Cost basis 300.00000003 + 0.60000001 = 300.60000004.
    // 300.60000004 / 3 = 100.20000001333..., rounded up to 100.20000002.
    let position = &h.account.positions()[0];
    assert_eq!(position.qty, qty("3"));
    assert_eq!(position.avg_cost, px("100.20000002"));

    // Mark: the middle of 99 and 100.00000001 is 99.500000005, rounded down to 99.5.
    // Unrealised (99.5 - 100.20000002) * 3 = -0.70000002 * 3 = -2.10000006.
    assert_eq!(h.account.unrealized_pnl(&btc()), Some(notional("-2.10000006")));
}

#[test]
fn a_sell_above_the_price_paid_but_not_above_the_fees_loses() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "1")]);

    // Market buy 1 at 100, taker 20 bps: fee 0.2. Cost basis 100.2, average cost 100.2.
    // Cash 100000 - 100.2 = 99899.8.
    h.place(market_order(Side::Bid, "1")).unwrap();
    assert_eq!(h.account.positions()[0].avg_cost, px("100.2"));

    // Sell 1 at 100.25 rests and fills on a trade through 100.3 as maker, 10 bps.
    // Fee 100.25 * 10 / 10000 = 0.10025. Cash 99899.8 + 100.25 - 0.10025 = 99999.94975.
    // Realised (100.25 - 100.2) * 1 - 0.10025 = 0.05 - 0.10025 = -0.05025.
    // Fees excluded from the cost it would be (100.25 - 100) - 0.10025 = 0.14975, a win.
    h.place(limit(Side::Ask, "100.25", "1")).unwrap();
    h.trade("100.3", "1", Side::Bid);
    assert_eq!(h.fills()[1].fee, amt("0.10025"));
    assert_eq!(h.account.cash(), amt("99999.94975"));
    let position = &h.account.positions()[0];
    assert_eq!(position.qty, qty("0"));
    assert_eq!(position.realized_pnl, notional("-0.05025"));
    assert_eq!(position.fees, amt("0.30025"));

    // The realised loss is the cash lost: 99999.94975 - 100000 = -0.05025.
    let stats = h.account.stats();
    assert_eq!(stats.realized_pnl, notional("-0.05025"));
    assert_eq!(stats.closing_fills, 1);
    assert_eq!(stats.winning_fills, 0);
}

#[test]
fn a_maker_buy_fill_pays_the_maker_fee_and_releases_its_reservation() {
    // Reserve 100 + 0.2. A maker fill pays 100 + 0.1, and the rest of the reservation is released.
    let mut h = Harness::live(25, &[ask(1, "101", "1")]);
    let id = h.place(limit(Side::Bid, "100", "1")).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("100.2"));
    h.trade("100", "1", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("1"));
    assert_eq!(h.fills()[0].fee, amt("0.1"));
    assert_eq!(h.account.reserved_cash(), amt("0"));
    assert_eq!(h.account.cash(), amt("99899.9"));
}

#[test]
fn a_partial_fill_keeps_the_rest_of_the_reservation() {
    let mut h = Harness::live(25, &[ask(1, "101", "1")]);
    let id = h.place(limit(Side::Bid, "100", "2")).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("200.4"));
    h.trade("100", "0.5", Side::Ask);
    assert_eq!(filled_qty(&h.events, id), qty("0.5"));
    // Paid 50 + 0.05. Still held: 200.4 - 50.05.
    assert_eq!(h.account.reserved_cash(), amt("150.35"));
    assert_eq!(h.account.cash(), amt("99949.95"));
}

#[test]
fn without_a_book_or_a_trade_a_position_is_marked_at_cost() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    // Only an ask is left, and no trade has printed: the mark falls back to nothing, the value to cost.
    h.snapshot(&[]);
    // Bought 1 at 100, taker fee 0.2: cash 100000 - 100.2 = 99899.8. The average cost includes the
    // fee: 100.2. Equity 99899.8 + 1 * 100.2 = 100000.
    assert_eq!(h.account.mark_price(&btc()), None);
    assert_eq!(h.account.equity(), amt("100000"));
    // Equity 99899.8 + 1 * 90 = 99989.8.
    h.trade("90", "0.1", Side::Ask);
    assert_eq!(h.account.mark_price(&btc()), Some(px("90")));
    assert_eq!(h.account.equity(), amt("99989.8"));
}

// ---- journal and equity curve ------------------------------------------------------------------

#[test]
fn the_journal_numbers_every_event_from_one() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    let id = h.place(limit(Side::Bid, "99", "1")).unwrap();
    h.advance(10);
    h.cancel(id).unwrap();
    let journal = h.account.journal();
    assert_eq!(journal.len(), 2);
    assert_eq!((journal[0].seq, journal[0].time_ms), (1, T0));
    assert_eq!((journal[1].seq, journal[1].time_ms), (2, T0 + 10));
    assert_eq!(
        journal.iter().map(|e| e.event.clone()).collect::<Vec<_>>(),
        h.events
    );
}

#[test]
fn on_time_adds_an_equity_point_every_60_seconds() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    h.advance(EQUITY_INTERVAL_MS - 1);
    h.tick();
    assert_eq!(h.account.equity_curve().len(), 1);
    h.advance(1);
    h.tick();
    h.tick();
    assert_eq!(
        h.account.equity_curve(),
        &[
            EquityPoint {
                time_ms: T0,
                equity: amt("100000")
            },
            EquityPoint {
                time_ms: T0 + EQUITY_INTERVAL_MS,
                equity: amt("100000")
            }
        ]
    );
}

#[test]
fn journal_and_curve_keep_the_newest_10_000_and_count_the_dropped() {
    let mut h = Harness::live(25, &[ask(1, "100", "1")]);
    let extra = 37;
    let pairs = (JOURNAL_CAPACITY + extra) / 2;
    for _ in 0..pairs {
        let id = h.place(limit(Side::Bid, "99", "0.001")).unwrap();
        h.cancel(id).unwrap();
    }
    let total = pairs * 2;
    let journal = h.account.journal();
    assert_eq!(journal.len(), JOURNAL_CAPACITY);
    assert_eq!(journal.last().unwrap().seq, total as u64);
    assert_eq!(journal[0].seq, (total - JOURNAL_CAPACITY + 1) as u64);
    let snapshot = h.account.snapshot();
    assert_eq!(snapshot.journal_dropped, (total - JOURNAL_CAPACITY) as u64);
    assert_eq!(snapshot.journal.len(), JOURNAL_CAPACITY);

    for _ in 0..EQUITY_CURVE_CAPACITY + extra {
        h.advance(EQUITY_INTERVAL_MS);
        h.tick();
    }
    let curve = h.account.equity_curve();
    assert_eq!(curve.len(), EQUITY_CURVE_CAPACITY);
    assert_eq!(curve.last().unwrap().time_ms, h.now);
    let snapshot = h.account.snapshot();
    assert_eq!(snapshot.equity_curve_dropped, (extra + 1) as u64);
}

#[test]
fn events_go_to_the_output_in_the_order_they_happen() {
    let mut h = Harness::live(25, &[ask(1, "100", "1"), ask(2, "101", "1")]);
    let mut request = limit(Side::Bid, "100.5", "2");
    request.tif = niscoa_types::Tif::Ioc;
    let id = h.place(request).unwrap();
    let kinds: Vec<&str> = h
        .events
        .iter()
        .map(|e| match e {
            PaperEvent::Accepted { .. } => "accepted",
            PaperEvent::Filled { .. } => "filled",
            PaperEvent::Cancelled { .. } => "cancelled",
            PaperEvent::EstimatedChanged { .. } => "estimated",
        })
        .collect();
    assert_eq!(kinds, vec!["accepted", "filled", "cancelled"]);
    match &h.events[0] {
        PaperEvent::Accepted { order } => {
            assert_eq!(order.id, id);
            assert_eq!(order.filled, qty("0"));
            assert_eq!(order.created_at_ms, T0);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn many_small_fills_never_charge_more_than_the_reservation() {
    // 1 at 1.00000001 with both fees at 20 bps reserves 1.00000001 + 0.00200001 = 1.00200002, all
    // the cash there is. Ten maker fills of 0.1 each have a notional of 0.100000001: charged one by
    // one with their own ceilings they would cost 1.0000001 + 0.0020001, more than the reservation.
    // Cumulative charging keeps the total at the reservation.
    let config = PaperConfig {
        starting_cash: amt("1.00200002"),
        maker_fee_bps: 20,
        taker_fee_bps: 20,
        ..PaperConfig::default()
    };
    let mut h = Harness::with_config(config, 25);
    h.snapshot(&[ask(1, "2", "5")]);
    let id = h.place(limit(Side::Bid, "1.00000001", "1")).unwrap();
    assert_eq!(h.account.reserved_cash(), amt("1.00200002"));
    for _ in 0..10 {
        h.trade("1.00000001", "0.1", Side::Ask);
        assert!(h.account.reserved_cash() <= h.account.cash());
    }
    assert_eq!(filled_qty(&h.events, id), qty("1"));
    let fills = h.fills();
    // The first fill pays exactly ceil(notional * bps / 10 000).
    assert_eq!(fills[0].fee, amt("0.00020001"));
    let fees = fills
        .iter()
        .fold(amt("0"), |sum, f| sum.checked_add(f.fee).unwrap());
    assert_eq!(fees, amt("0.00200001"));
    assert_eq!(h.account.cash(), amt("0"));
    assert_eq!(h.account.reserved_cash(), amt("0"));
    assert_eq!(h.account.stats().volume_quote, amt("1.00000001"));
}

//! Snapshot versioning, consistency checks and `state_hash`.

mod common;

use common::*;
use niscoa_paper::{PaperAccount, PaperConfig, PaperError, PaperSnapshot, SNAPSHOT_VERSION};
use niscoa_types::{OrderId, Side};

fn busy() -> Harness {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.place(limit(Side::Ask, "105", "0.5")).unwrap();
    h
}

#[test]
fn a_new_account_snapshot_matches_the_api_example() {
    let account = PaperAccount::new(PaperConfig::default(), T0);
    let snapshot = account.snapshot();
    assert_eq!(snapshot.version, SNAPSHOT_VERSION);
    let json = serde_json::to_value(&snapshot).unwrap();
    let expected: serde_json::Value = serde_json::from_str(
        r#"{
          "version": 1,
          "config": { "quote": "USD", "startingCash": "100000", "makerFeeBps": 10, "takerFeeBps": 20 },
          "cash": "100000",
          "positions": [],
          "orders": [],
          "nextOrderId": "1",
          "journal": [],
          "journalDropped": 0,
          "equityCurve": [{ "timeMs": 1796472000000, "equity": "100000" }],
          "equityCurveDropped": 0,
          "stats": {
            "ordersPlaced": 0, "fills": 0, "volumeQuote": "0", "feesPaid": "0", "realizedPnl": "0",
            "closingFills": 0, "winningFills": 0, "maxDrawdown": "0"
          }
        }"#,
    )
    .unwrap();
    assert_eq!(json, expected);
}

#[test]
fn another_version_is_refused() {
    let mut snapshot = busy().account.snapshot();
    snapshot.version = 2;
    let mut out = Vec::new();
    assert_eq!(
        PaperAccount::restore(snapshot, T0, &mut out).err(),
        Some(PaperError::UnsupportedVersion)
    );
    assert!(out.is_empty());
}

#[test]
fn inconsistent_snapshots_are_refused() {
    let good = busy().account.snapshot();
    let mut out = Vec::new();
    assert!(PaperAccount::restore(good.clone(), T0, &mut out).is_ok());

    let mut cases: Vec<(&str, PaperSnapshot)> = Vec::new();
    let mut s = good.clone();
    s.next_order_id = OrderId(2);
    cases.push(("order id not below the next id", s));
    let mut s = good.clone();
    s.orders.reverse();
    cases.push(("orders not ascending", s));
    let mut s = good.clone();
    s.orders[0].remaining = qty("7");
    cases.push(("filled plus remaining is not the quantity", s));
    let mut s = good.clone();
    s.orders[0].status = niscoa_paper::PaperOrderStatus::Filled;
    cases.push(("an order that is not open", s));
    let mut s = good.clone();
    s.journal[1].seq = 9;
    cases.push(("journal seq gap", s));
    let mut s = good.clone();
    s.journal_dropped = 4;
    cases.push(("journal does not start after the dropped entries", s));
    let mut s = good.clone();
    s.positions.push(s.positions[0].clone());
    cases.push(("duplicate position", s));
    let mut s = good.clone();
    s.positions[0].market = "BTC-EUR".parse().unwrap();
    cases.push(("position in another quote", s));
    let mut s = good.clone();
    s.next_order_id = OrderId(0);
    s.orders.clear();
    cases.push(("next order id zero", s));
    let mut s = good;
    s.equity_curve = vec![s.equity_curve[0]; niscoa_paper::EQUITY_CURVE_CAPACITY + 1];
    cases.push(("curve over capacity", s));

    for (name, snapshot) in cases {
        let mut out = Vec::new();
        assert_eq!(
            PaperAccount::restore(snapshot, T0, &mut out).err(),
            Some(PaperError::Inconsistent),
            "{name}"
        );
        assert!(out.is_empty(), "{name}");
    }
}

#[test]
fn snapshot_json_round_trips() {
    let snapshot = busy().account.snapshot();
    let json = serde_json::to_string(&snapshot).unwrap();
    assert_eq!(serde_json::from_str::<PaperSnapshot>(&json).unwrap(), snapshot);
}

#[test]
fn equal_histories_give_equal_hashes_and_any_change_moves_it() {
    let a = busy();
    let b = busy();
    assert_eq!(a.account.state_hash(), b.account.state_hash());
    let mut c = busy();
    c.advance(100);
    let before = c.account.state_hash();
    c.place(limit(Side::Bid, "97", "1")).unwrap();
    assert_ne!(c.account.state_hash(), before);
    let mut d = busy();
    d.remove(9, Side::Bid);
    assert_ne!(d.account.state_hash(), a.account.state_hash());
}

#[test]
fn restore_keeps_counting_drawdown_from_the_curve_peak() {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    let stats = h.account.stats();
    let mut out = Vec::new();
    let mut restored = PaperAccount::restore(h.account.snapshot(), h.now, &mut out).unwrap();
    restored.set_market(spec(25));
    let mut out = Vec::new();
    restored.on_book_reset(&btc(), &h.book, h.now, &mut out);
    // Marked at 99.5 the equity is 99999.3, 0.7 below the starting peak.
    assert_eq!(restored.equity(), amt("99999.3"));
    assert_eq!(stats.max_drawdown, amt("0.7"));
    restored.on_time(h.now + 60_000, &mut out);
    assert_eq!(restored.stats().max_drawdown, amt("0.7"));
}

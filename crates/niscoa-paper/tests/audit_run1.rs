//! Regression tests for the paper findings of security audit run 1: counter headroom (lead 5), fee
//! and value bounds of a snapshot (note 5), bounded decoding of the journal and the curve, and a fill
//! that cannot apply.

mod common;

use common::*;
use niscoa_paper::{
    EQUITY_CURVE_CAPACITY, JOURNAL_CAPACITY, JournalEntry, PaperAccount, PaperConfig, PaperError, PaperEvent,
    PaperMarket, PaperSnapshot,
};
use niscoa_types::md::FeedState;
use niscoa_types::{Amount, Notional, OrderId, Price, Qty, Side};

const MAX_SAFE: u64 = (1 << 53) - 1;

/// The largest amount a snapshot may hold: every amount must also fit a `Notional`.
const MAX_MONEY: u128 = i128::MAX.unsigned_abs();

fn busy() -> Harness {
    let mut h = Harness::live(25, &[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.place(market_order(Side::Bid, "1")).unwrap();
    h.place(limit(Side::Bid, "98", "1")).unwrap();
    h.place(limit(Side::Ask, "105", "0.5")).unwrap();
    h
}

fn restore(snapshot: PaperSnapshot) -> Result<PaperAccount, PaperError> {
    PaperAccount::restore(snapshot, T0, &mut Vec::new())
}

/// A live harness around the account restored from `s`.
fn live_from(s: PaperSnapshot) -> Harness {
    let mut h = Harness::new(25);
    h.account = PaperAccount::restore(s, T0, &mut h.events).unwrap();
    h.account.set_market(spec(25));
    h.snapshot(&[bid(9, "99", "5"), ask(1, "101", "5")]);
    h.status(FeedState::Live);
    h
}

/// The account's snapshot encodes as JSON, decodes, and restores.
fn encodes_and_restores(account: &PaperAccount) {
    let json = serde_json::to_string(&account.snapshot()).expect("the snapshot encodes");
    let back: PaperSnapshot = serde_json::from_str(&json).expect("the JSON decodes");
    assert_eq!(back, account.snapshot());
    restore(back).expect("the decoded snapshot restores");
}

// ---- lead 5: counters never pass 2^53 - 1 ----------------------------------------------------

#[test]
fn restored_fill_counters_at_the_bound_still_encode() {
    let mut s = busy().account.snapshot();
    s.stats.fills = MAX_SAFE;
    s.stats.closing_fills = MAX_SAFE;
    s.stats.winning_fills = MAX_SAFE;
    let mut h = live_from(s);
    h.place(market_order(Side::Ask, "0.1")).unwrap();
    assert_eq!(h.fills().len(), 1);
    let stats = h.account.stats();
    assert_eq!(stats.fills, MAX_SAFE);
    assert_eq!(stats.closing_fills, MAX_SAFE);
    encodes_and_restores(&h.account);
}

#[test]
fn restored_winning_fills_at_the_bound_still_encode() {
    let mut s = busy().account.snapshot();
    s.stats.fills = MAX_SAFE;
    s.stats.closing_fills = MAX_SAFE;
    s.stats.winning_fills = MAX_SAFE;
    let mut h = live_from(s);
    h.snapshot(&[bid(9, "200", "5"), ask(1, "201", "5")]);
    h.place(market_order(Side::Ask, "0.1")).unwrap();
    assert_eq!(h.account.stats().winning_fills, MAX_SAFE);
    encodes_and_restores(&h.account);
}

#[test]
fn restored_curve_dropped_at_the_bound_still_encodes() {
    let mut s = PaperAccount::new(PaperConfig::default(), T0).snapshot();
    s.equity_curve = vec![s.equity_curve[0]; EQUITY_CURVE_CAPACITY];
    s.equity_curve_dropped = MAX_SAFE;
    let mut account = restore(s).unwrap();
    account.on_time(T0 + 60_000, &mut Vec::new());
    assert_eq!(account.snapshot().equity_curve_dropped, MAX_SAFE);
    encodes_and_restores(&account);
}

#[test]
fn restored_journal_dropped_at_the_bound_still_encodes() {
    let mut s = busy().account.snapshot();
    assert_eq!(s.orders.len(), 2);
    let template = s.journal[0].clone();
    s.journal = (0..JOURNAL_CAPACITY as u64)
        .map(|i| JournalEntry {
            seq: MAX_SAFE + 1 + i,
            ..template.clone()
        })
        .collect();
    s.journal_dropped = MAX_SAFE;
    // Restore cancels the two open orders, which pushes two entries past a full journal.
    let account = restore(s).unwrap();
    let after = account.snapshot();
    assert_eq!(after.journal_dropped, MAX_SAFE);
    assert_eq!(after.journal[0].seq, MAX_SAFE + 3);
    encodes_and_restores(&account);
}

/// A snapshot whose journal ends at `last`, with `journalDropped` at 2^53 - 1 and two open orders,
/// read from JSON.
fn journal_ending_at(last: u64) -> PaperSnapshot {
    let mut s = busy().account.snapshot();
    assert_eq!(s.orders.len(), 2);
    let len = s.journal.len() as u64;
    for (i, entry) in s.journal.iter_mut().enumerate() {
        entry.seq = last - (len - 1) + i as u64;
    }
    s.journal_dropped = MAX_SAFE;
    let json = serde_json::to_string(&s).expect("the crafted snapshot encodes");
    serde_json::from_str(&json).expect("the crafted snapshot decodes")
}

#[test]
fn a_journal_seq_near_the_end_of_u64_never_leads_to_a_snapshot_restore_refuses() {
    for last in [u64::MAX - 1, u64::MAX - 2, u64::MAX - 3, u64::MAX / 2 + 1] {
        let mut out = Vec::new();
        match PaperAccount::restore(journal_ending_at(last), T0, &mut out) {
            Err(e) => {
                assert_eq!(e, PaperError::Inconsistent, "last seq {last}");
                assert!(out.is_empty(), "last seq {last}");
            }
            Ok(account) => {
                let seqs: Vec<u64> = account.snapshot().journal.iter().map(|e| e.seq).collect();
                assert!(seqs.windows(2).all(|p| p[0] < p[1]), "last seq {last}: {seqs:?}");
                encodes_and_restores(&account);
            }
        }
    }
}

#[test]
fn a_journal_seq_with_room_left_restores_and_round_trips() {
    let account = restore(journal_ending_at(MAX_SAFE + 20_000)).expect("restores");
    assert_eq!(
        account.snapshot().journal.last().map(|e| e.seq),
        Some(MAX_SAFE + 20_002)
    );
    encodes_and_restores(&account);
}

#[test]
fn the_journal_stops_at_the_last_seq_and_never_repeats_one() {
    // 2^63 - 1, the highest seq a snapshot may hold. An account counting up from 1 needs about
    // 2^63 entries to get there.
    const MAX_SEQ: u64 = u64::MAX / 2;
    let mut out = Vec::new();
    let account = PaperAccount::restore(journal_ending_at(MAX_SEQ - 1), T0, &mut out).expect("restores");
    // Both open orders are cancelled. Only the first still gets a seq.
    assert_eq!(out.len(), 2);
    let seqs: Vec<u64> = account.snapshot().journal.iter().map(|e| e.seq).collect();
    assert_eq!(seqs.last(), Some(&MAX_SEQ));
    assert!(seqs.windows(2).all(|p| p[0] + 1 == p[1]), "{seqs:?}");
    encodes_and_restores(&account);
    assert_eq!(
        restore(journal_ending_at(MAX_SEQ + 1)).err(),
        Some(PaperError::Inconsistent)
    );
}

#[test]
fn orders_placed_beyond_the_ids_given_out_is_refused() {
    let mut s = PaperAccount::new(PaperConfig::default(), T0).snapshot();
    s.stats.orders_placed = MAX_SAFE;
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
    let mut s = busy().account.snapshot();
    s.stats.orders_placed = s.next_order_id.0;
    assert_eq!(restore(s).err(), Some(PaperError::Inconsistent));
}

#[test]
fn the_last_order_id_keeps_orders_placed_encodable() {
    let mut s = PaperAccount::new(PaperConfig::default(), T0).snapshot();
    s.next_order_id = OrderId(MAX_SAFE - 1);
    s.stats.orders_placed = MAX_SAFE - 2;
    let mut h = live_from(s);
    h.place(limit(Side::Bid, "98", "1")).unwrap();
    assert_eq!(h.account.stats().orders_placed, MAX_SAFE - 1);
    encodes_and_restores(&h.account);
}

#[test]
fn counters_and_times_a_json_snapshot_cannot_hold_are_refused() {
    // A snapshot built in memory, or read from a format that is not human-readable, skips the 2^53
    // check of the JSON reader. Restore must refuse it, or the next JSON snapshot fails to encode.
    let good = busy().account.snapshot();
    assert!(restore(good.clone()).is_ok());
    let mut cases: Vec<(&str, PaperSnapshot)> = Vec::new();
    let mut s = good.clone();
    s.stats.fills = MAX_SAFE + 1;
    s.stats.closing_fills = 0;
    s.stats.winning_fills = 0;
    cases.push(("fills", s));
    let mut s = good.clone();
    s.journal.clear();
    s.journal_dropped = MAX_SAFE + 1;
    cases.push(("journal dropped", s));
    let mut s = good.clone();
    s.equity_curve_dropped = MAX_SAFE + 1;
    cases.push(("curve dropped", s));
    let mut s = good.clone();
    s.equity_curve[0].time_ms = MAX_SAFE + 1;
    cases.push(("curve time", s));
    let mut s = good.clone();
    s.journal[0].time_ms = MAX_SAFE + 1;
    cases.push(("journal time", s));
    let mut s = good.clone();
    s.orders[0].created_at_ms = MAX_SAFE + 1;
    cases.push(("order time", s));
    let mut s = good.clone();
    for entry in &mut s.journal {
        match &mut entry.event {
            PaperEvent::Filled { fill, .. } => fill.time_ms = MAX_SAFE + 1,
            PaperEvent::Accepted { order } => order.created_at_ms = MAX_SAFE + 1,
            _ => {}
        }
    }
    cases.push(("event times", s));
    let mut s = good;
    let len = s.journal.len() as u64;
    for (i, entry) in s.journal.iter_mut().enumerate() {
        entry.seq = u64::MAX - (len - 1) + i as u64;
    }
    s.journal_dropped = MAX_SAFE;
    cases.push(("journal seq at the end of u64", s));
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

// ---- note 5: fee rates and money values have sane ranges ------------------------------------

#[test]
fn a_fee_rate_above_10000_bps_is_refused_on_read() {
    let json = r#"{"quote":"USD","startingCash":"100000","makerFeeBps":10,"takerFeeBps":10001}"#;
    assert!(serde_json::from_str::<PaperConfig>(json).is_err());
    let json = r#"{"quote":"USD","startingCash":"100000","makerFeeBps":10001,"takerFeeBps":20}"#;
    assert!(serde_json::from_str::<PaperConfig>(json).is_err());
    let json = r#"{"quote":"USD","startingCash":"100000","makerFeeBps":10000,"takerFeeBps":10000}"#;
    assert!(serde_json::from_str::<PaperConfig>(json).is_ok());
}

#[test]
fn a_new_account_holds_fee_rates_at_10000_bps_at_most() {
    let config = PaperConfig {
        maker_fee_bps: 50_000,
        taker_fee_bps: u32::MAX,
        ..PaperConfig::default()
    };
    let account = PaperAccount::new(config, T0);
    let config = account.snapshot().config;
    assert_eq!(config.maker_fee_bps, 10_000);
    assert_eq!(config.taker_fee_bps, 10_000);
    encodes_and_restores(&account);
}

#[test]
fn a_new_account_holds_starting_cash_a_snapshot_accepts() {
    let config = PaperConfig {
        starting_cash: Amount::MAX,
        ..PaperConfig::default()
    };
    let account = PaperAccount::new(config, T0);
    assert_eq!(account.cash(), Amount::from_raw(MAX_MONEY));
    assert_eq!(
        account.snapshot().config.starting_cash,
        Amount::from_raw(MAX_MONEY)
    );
    encodes_and_restores(&account);
}

#[test]
fn at_10000_bps_a_sell_fee_takes_the_proceeds_and_no_more() {
    let config = PaperConfig {
        maker_fee_bps: 10_000,
        taker_fee_bps: 10_000,
        ..PaperConfig::default()
    };
    let mut h = Harness::with_config(config, 25);
    h.snapshot(&[bid(9, "99", "5"), ask(1, "100", "5")]);
    h.status(FeedState::Live);
    h.place(market_order(Side::Bid, "1")).unwrap();
    assert_eq!(h.account.cash(), amt("99800"));
    h.place(market_order(Side::Ask, "1")).unwrap();
    assert_eq!(h.account.cash(), amt("99800"));
    let stats = h.account.stats();
    assert!(stats.fees_paid <= stats.volume_quote);
    encodes_and_restores(&h.account);
}

#[test]
fn snapshots_with_values_out_of_range_are_refused() {
    let good = busy().account.snapshot();
    assert!(restore(good.clone()).is_ok());
    let too_much = Amount::from_raw(MAX_MONEY + 1);
    let mut cases: Vec<(&str, PaperSnapshot)> = Vec::new();
    let mut s = good.clone();
    s.config.maker_fee_bps = 10_001;
    cases.push(("maker fee", s));
    let mut s = good.clone();
    s.config.taker_fee_bps = u32::MAX;
    cases.push(("taker fee", s));
    let mut s = good.clone();
    s.config.starting_cash = too_much;
    cases.push(("starting cash", s));
    let mut s = good.clone();
    s.cash = too_much;
    cases.push(("cash", s));
    let mut s = good.clone();
    s.equity_curve[0].equity = Amount::MAX;
    cases.push(("curve equity", s));
    let mut s = good.clone();
    s.stats.volume_quote = too_much;
    cases.push(("volume", s));
    let mut s = good.clone();
    s.stats.max_drawdown = too_much;
    cases.push(("drawdown", s));
    let mut s = good.clone();
    s.stats.fees_paid = s.stats.volume_quote.checked_add(Amount::from_raw(1)).unwrap();
    cases.push(("fees above volume", s));
    let mut s = good.clone();
    s.stats.realized_pnl = Notional::MIN;
    cases.push(("stats realised P&L", s));
    let mut s = good.clone();
    s.positions[0].realized_pnl = Notional::MIN;
    cases.push(("position realised P&L", s));
    let mut s = good.clone();
    s.positions[0].fees = s.stats.fees_paid.checked_add(Amount::from_raw(1)).unwrap();
    cases.push(("position fees above the total", s));
    let mut s = good.clone();
    s.positions[0].fees = Amount::MAX;
    s.stats.fees_paid = Amount::MAX;
    s.stats.volume_quote = Amount::MAX;
    cases.push(("fees", s));
    let mut s = good.clone();
    s.stats.closing_fills = s.stats.fills + 1;
    cases.push(("closing above fills", s));
    let mut s = good;
    s.stats.winning_fills = s.stats.closing_fills + 1;
    s.stats.fills = s.stats.closing_fills + 1;
    cases.push(("winning above closing", s));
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

// ---- note 5: the journal and the curve are bounded while they are read ------------------------

fn snapshot_json_with(field: &str, len: usize) -> String {
    let s = busy().account.snapshot();
    let mut value = serde_json::to_value(&s).unwrap();
    let items = value[field].as_array().unwrap();
    let first = items[0].clone();
    value[field] = serde_json::Value::Array(vec![first; len]);
    serde_json::to_string(&value).unwrap()
}

#[test]
fn a_curve_over_capacity_is_refused_while_it_is_read() {
    let err =
        serde_json::from_str::<PaperSnapshot>(&snapshot_json_with("equityCurve", EQUITY_CURVE_CAPACITY + 1))
            .unwrap_err()
            .to_string();
    assert!(err.contains("at most 10000"), "{err}");
    assert!(
        serde_json::from_str::<PaperSnapshot>(&snapshot_json_with("equityCurve", EQUITY_CURVE_CAPACITY))
            .is_ok()
    );
}

#[test]
fn a_journal_over_capacity_is_refused_while_it_is_read() {
    let err = serde_json::from_str::<PaperSnapshot>(&snapshot_json_with("journal", JOURNAL_CAPACITY + 1))
        .unwrap_err()
        .to_string();
    assert!(err.contains("at most 10000"), "{err}");
    assert!(serde_json::from_str::<PaperSnapshot>(&snapshot_json_with("journal", JOURNAL_CAPACITY)).is_ok());
}

#[test]
fn a_long_curve_is_refused_at_the_cap_before_the_rest_is_read() {
    // The element after the cap is malformed. A reader that collects everything and checks the
    // length afterwards reports that element; a bounded reader stops at the cap.
    let s = busy().account.snapshot();
    let mut value = serde_json::to_value(&s).unwrap();
    let first = value["equityCurve"][0].clone();
    let mut items = vec![first; EQUITY_CURVE_CAPACITY + 1];
    items.push(serde_json::Value::String("not a point".to_string()));
    value["equityCurve"] = serde_json::Value::Array(items);
    let json = serde_json::to_string(&value).unwrap();
    let err = serde_json::from_str::<PaperSnapshot>(&json)
        .unwrap_err()
        .to_string();
    assert!(err.contains("at most 10000"), "{err}");
}

// ---- a fill that cannot apply leaves no trace --------------------------------------------------

#[test]
fn a_buy_fill_that_cannot_apply_creates_no_position() {
    let config = PaperConfig {
        starting_cash: amt("1000000000"),
        ..PaperConfig::default()
    };
    let mut h = Harness::with_config(config, 25);
    h.account.set_market(PaperMarket {
        min_qty: Qty::from_raw(1),
        ..spec(25)
    });
    let top = Price::from_raw(i64::MAX);
    h.snapshot(&[bid(9, "99", "5"), venue(1, Side::Ask, &top.to_string(), "0.0001")]);
    h.status(FeedState::Live);
    let mut request = limit(Side::Bid, "1", "0.0001");
    request.kind = niscoa_types::OrderKind::Limit(top);
    // The fee pushes the average cost past the largest price, so the fill cannot apply.
    let _ = h.place(request);
    assert!(h.fills().is_empty());
    assert!(h.account.positions().is_empty(), "{:?}", h.account.positions());
    encodes_and_restores(&h.account);
}

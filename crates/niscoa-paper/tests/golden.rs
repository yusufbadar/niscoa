//! JSON golden files for the types `docs/API.md` takes from this crate. Each file is the API example.

mod common;

use std::fmt::Debug;
use std::path::PathBuf;

use common::*;
use niscoa_book::QueuePosition;
use niscoa_paper::{
    EquityPoint, JournalEntry, Liquidity, PaperAccount, PaperCancelReason, PaperConfig, PaperEvent,
    PaperFill, PaperOrder, PaperOrderRequest, PaperOrderStatus, PaperReject, PaperStats, Position,
};
use niscoa_types::{Notional, OrderId, OrderKind, Side, Tif};
use serde::Serialize;
use serde::de::DeserializeOwned;

fn golden<T: Serialize + DeserializeOwned + PartialEq + Debug>(name: &str, value: &T) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let written: serde_json::Value = serde_json::to_value(value).unwrap();
    let file: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(written, file, "{name}");
    assert_eq!(&serde_json::from_str::<T>(&text).unwrap(), value, "{name}");
}

fn request() -> PaperOrderRequest {
    PaperOrderRequest {
        market: btc(),
        side: Side::Bid,
        kind: OrderKind::Limit(px("43782.5")),
        qty: qty("0.01"),
        tif: Tif::Gtc,
        post_only: false,
    }
}

fn open_order() -> PaperOrder {
    PaperOrder {
        id: OrderId(3),
        request: request(),
        price: Some(px("43782")),
        filled: qty("0"),
        remaining: qty("0.01"),
        status: PaperOrderStatus::Open,
        estimated: false,
        queue: Some(QueuePosition {
            orders_ahead: 3,
            qty_ahead: amt("1.25"),
        }),
        created_at_ms: 1_796_472_100_000,
    }
}

fn fill() -> PaperFill {
    PaperFill {
        order_id: OrderId(3),
        market: btc(),
        side: Side::Bid,
        price: px("43782"),
        qty: qty("0.01"),
        fee: amt("0.43782"),
        liquidity: Liquidity::Maker,
        trade_through: false,
        estimated: false,
        time_ms: 1_796_472_130_000,
    }
}

#[test]
fn paper_config() {
    golden("PaperConfig", &PaperConfig::default());
}

#[test]
fn paper_order_request() {
    golden("PaperOrderRequest", &request());
}

#[test]
fn paper_order() {
    golden("PaperOrder", &open_order());
}

#[test]
fn paper_fill() {
    golden("PaperFill", &fill());
}

#[test]
fn paper_cancel_reason() {
    golden("PaperCancelReason", &PaperCancelReason::IocRemainder);
}

#[test]
fn paper_events() {
    golden(
        "PaperEvent.accepted",
        &PaperEvent::Accepted { order: open_order() },
    );
    let mut filled = open_order();
    filled.filled = qty("0.01");
    filled.remaining = qty("0");
    filled.status = PaperOrderStatus::Filled;
    filled.queue = None;
    golden(
        "PaperEvent.filled",
        &PaperEvent::Filled {
            fill: fill(),
            order: filled,
        },
    );
    golden(
        "PaperEvent.cancelled",
        &PaperEvent::Cancelled {
            order: PaperOrder {
                id: OrderId(4),
                request: PaperOrderRequest {
                    side: Side::Ask,
                    kind: OrderKind::Market,
                    tif: Tif::Ioc,
                    ..request()
                },
                price: None,
                filled: qty("0.004"),
                remaining: qty("0.006"),
                status: PaperOrderStatus::Cancelled,
                estimated: false,
                queue: None,
                created_at_ms: 1_796_472_200_000,
            },
            reason: PaperCancelReason::InsufficientVisibleDepth,
        },
    );
    golden(
        "PaperEvent.estimated_changed",
        &PaperEvent::EstimatedChanged {
            order_id: OrderId(3),
            estimated: true,
        },
    );
}

/// The position after the API example fill. The average cost includes the buy fee:
/// cost basis 0.01 * 43782 + 0.43782 = 437.82 + 0.43782 = 438.25782, and 438.25782 / 0.01 = 43825.782.
fn position_example() -> Position {
    Position {
        market: btc(),
        qty: qty("0.01"),
        avg_cost: px("43825.782"),
        realized_pnl: Notional::ZERO,
        fees: amt("0.43782"),
    }
}

#[test]
fn position() {
    golden("Position", &position_example());
}

#[test]
fn paper_stats() {
    golden(
        "PaperStats",
        &PaperStats {
            orders_placed: 1,
            fills: 1,
            volume_quote: amt("437.82"),
            fees_paid: amt("0.43782"),
            realized_pnl: Notional::ZERO,
            closing_fills: 0,
            winning_fills: 0,
            max_drawdown: amt("0.43782"),
        },
    );
}

#[test]
fn equity_point() {
    golden(
        "EquityPoint",
        &EquityPoint {
            time_ms: 1_796_472_130_000,
            equity: amt("99999.56218"),
        },
    );
}

#[test]
fn journal_entry() {
    golden(
        "JournalEntry",
        &JournalEntry {
            seq: 5,
            time_ms: 1_796_472_300_000,
            event: PaperEvent::EstimatedChanged {
                order_id: OrderId(3),
                estimated: true,
            },
        },
    );
}

#[test]
fn paper_snapshot() {
    golden(
        "PaperSnapshot",
        &PaperAccount::new(PaperConfig::default(), T0).snapshot(),
    );
}

#[test]
fn the_api_example_fill_is_what_the_engine_produces() {
    // Buy 0.01 at 43782.5, rounded to 43782 at five digits, then a trade through fills it as maker.
    let mut h = Harness::live(25, &[bid(1, "43700", "1"), ask(2, "43900", "1")]);
    h.account.set_market(niscoa_paper::PaperMarket {
        price_sig_digits: 5,
        ..spec(25)
    });
    h.place(request()).unwrap();
    h.trade("43781", "0.5", Side::Ask);
    let fills = h.fills();
    assert_eq!(fills.len(), 1);
    assert_eq!(fills[0].fee, amt("0.43782"));
    assert_eq!(fills[0].price, px("43782"));
    let stats = h.account.stats();
    assert_eq!(stats.volume_quote, amt("437.82"));
    assert_eq!(stats.fees_paid, amt("0.43782"));
    assert_eq!(h.account.positions(), vec![position_example()]);
}

#[test]
fn refusals_are_snake_case() {
    let all = [
        (PaperReject::UnknownMarket, "unknown_market"),
        (PaperReject::QuoteNotSupported, "quote_not_supported"),
        (PaperReject::UnsupportedTif, "unsupported_tif"),
        (PaperReject::PostOnlyNeedsGtc, "post_only_needs_gtc"),
        (PaperReject::PostOnlyWouldCross, "post_only_would_cross"),
        (PaperReject::BelowMinQty, "below_min_qty"),
        (PaperReject::InvalidPrice, "invalid_price"),
        (PaperReject::InsufficientCash, "insufficient_cash"),
        (PaperReject::InsufficientPosition, "insufficient_position"),
        (PaperReject::MarketNotLive, "market_not_live"),
        (PaperReject::UnknownOrder, "unknown_order"),
        (PaperReject::OrderNotOpen, "order_not_open"),
    ];
    for (reject, text) in all {
        assert_eq!(serde_json::to_string(&reject).unwrap(), format!("\"{text}\""));
    }
}

#[test]
fn counts_and_times_above_2_pow_53_are_encoding_errors() {
    let point = EquityPoint {
        time_ms: 1 << 53,
        equity: amt("1"),
    };
    assert!(serde_json::to_string(&point).is_err());
    assert!(serde_json::from_str::<EquityPoint>(r#"{"timeMs":9007199254740992,"equity":"1"}"#).is_err());
    assert!(serde_json::from_str::<EquityPoint>(r#"{"timeMs":9007199254740991,"equity":"1"}"#).is_ok());
    assert!(
        serde_json::from_str::<JournalEntry>(
            r#"{"seq":"05","timeMs":1,"event":{"type":"estimated_changed","orderId":"3","estimated":true}}"#
        )
        .is_err()
    );
}

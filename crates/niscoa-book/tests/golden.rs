//! JSON golden files for the types `docs/API.md` takes from this crate.

use std::fmt::Debug;
use std::path::PathBuf;

use niscoa_book::{CancelReason, QueuePosition};
use niscoa_types::Amount;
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

#[test]
fn queue_position() {
    golden(
        "QueuePosition",
        &QueuePosition {
            orders_ahead: 3,
            qty_ahead: Amount::parse("1.25").unwrap(),
        },
    );
}

#[test]
fn cancel_reason() {
    golden("CancelReason", &CancelReason::IocRemainder);
}

#[test]
fn every_cancel_reason_is_snake_case() {
    let all = [
        (CancelReason::Requested, "requested"),
        (CancelReason::IocRemainder, "ioc_remainder"),
        (CancelReason::SelfTrade, "self_trade"),
        (CancelReason::OrderExpired, "order_expired"),
        (CancelReason::GrantExpired, "grant_expired"),
        (CancelReason::GrantRevoked, "grant_revoked"),
    ];
    for (reason, text) in all {
        assert_eq!(serde_json::to_string(&reason).unwrap(), format!("\"{text}\""));
    }
}

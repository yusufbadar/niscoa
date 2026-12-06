//! Compile-time contract: which standard traits every public type provides. Downstream crates derive
//! `Ord`, `Hash` and friends on structs that contain these types, so losing one here breaks them.

use std::error::Error;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::str::FromStr;

use niscoa_types::{
    Amount, AssetId, AssetIdError, FixedError, MarketId, MarketIdError, Notional, OrderId, OrderKind,
    ParseEnumError, ParseU64Error, Price, Qty, Rounding, Side, Tif, Timeframe, TsNanos,
};
use serde::{Serialize, de::DeserializeOwned};

fn value<
    T: Clone
        + Debug
        + PartialEq
        + Eq
        + Hash
        + PartialOrd
        + Ord
        + Send
        + Sync
        + Serialize
        + DeserializeOwned
        + 'static,
>() {
}
fn copy<T: Copy>() {}
fn text<T: Display + FromStr>() {}
fn error<T: Error + Copy + Eq + Hash + Send + Sync + 'static>() {}

#[test]
fn public_types_provide_the_expected_traits() {
    value::<Price>();
    value::<Qty>();
    value::<Notional>();
    value::<Amount>();
    value::<OrderId>();
    value::<TsNanos>();
    value::<AssetId>();
    value::<MarketId>();
    value::<Side>();
    value::<Tif>();
    value::<OrderKind>();
    value::<Timeframe>();
    value::<Rounding>();

    copy::<Price>();
    copy::<Qty>();
    copy::<Notional>();
    copy::<Amount>();
    copy::<OrderId>();
    copy::<TsNanos>();
    copy::<Side>();
    copy::<Tif>();
    copy::<OrderKind>();
    copy::<Timeframe>();
    copy::<Rounding>();

    text::<Price>();
    text::<Qty>();
    text::<Notional>();
    text::<Amount>();
    text::<OrderId>();
    text::<TsNanos>();
    text::<AssetId>();
    text::<MarketId>();
    text::<Side>();
    text::<Tif>();
    text::<Timeframe>();

    error::<FixedError>();
    error::<AssetIdError>();
    error::<MarketIdError>();
    error::<ParseEnumError>();
    error::<ParseU64Error>();
}

#[test]
fn debug_output_names_the_type() {
    assert_eq!(format!("{:?}", Price::from_raw(5)), "Price(5)");
    assert_eq!(format!("{:?}", OrderId(5)), "OrderId(5)");
    assert_eq!(
        format!("{:?}", "BTC".parse::<AssetId>().unwrap()),
        "AssetId(\"BTC\")"
    );
    assert_eq!(format!("{:?}", Side::Bid), "Bid");
}

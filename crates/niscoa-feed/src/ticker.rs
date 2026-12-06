//! Ticker channel.

use niscoa_types::md::Ticker;
use niscoa_types::{Amount, Rounding, parse_fixed_rounded};
use serde_json::value::RawValue;

use crate::wire;

/// `[BID, BID_SIZE, ASK, ASK_SIZE, DAILY_CHANGE, DAILY_CHANGE_RELATIVE, LAST_PRICE, VOLUME, HIGH,
/// LOW, FIRST_TRADE_MTS]`. `None` when the body is not an array.
pub(crate) fn parse_ticker(body: &RawValue) -> Option<Ticker> {
    let fields = wire::array(body)?;
    let field = |i: usize| fields.get(i).copied();
    let change_24h = wire::optional_price(field(4));
    let change_24h_bps = change_24h.and(field(5)).and_then(|raw| {
        let bps = parse_fixed_rounded(wire::number_text(raw), 4, Rounding::HalfEven)?;
        Some(i32::try_from(bps).unwrap_or(if bps < 0 { i32::MIN } else { i32::MAX }))
    });
    Some(Ticker {
        bid: wire::optional_price(field(0)),
        ask: wire::optional_price(field(2)),
        last: wire::optional_price(field(6)),
        volume_24h: wire::rounded_volume(field(7)).unwrap_or(Amount::ZERO),
        high_24h: wire::optional_price(field(8)),
        low_24h: wire::optional_price(field(9)),
        change_24h,
        change_24h_bps,
    })
}

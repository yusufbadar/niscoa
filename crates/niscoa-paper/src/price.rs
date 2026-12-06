//! Limit prices at the venue's precision.

use niscoa_types::{Price, Side};

/// Rounds a positive price to `digits` significant digits toward the passive side: down for a buy,
/// up for a sell. A price with no more digits than that, a non-positive price and `digits == 0` are
/// returned as they are. `None` when rounding up passes `Price::MAX`.
pub(crate) fn round_to_sig_digits(price: Price, digits: u32, side: Side) -> Option<Price> {
    let raw = price.raw();
    if raw <= 0 || digits == 0 {
        return Some(price);
    }
    // Significant digits of the decimal value are those of the raw integer: the scale only moves
    // the point.
    let len = raw.checked_ilog10()?.checked_add(1)?;
    let Some(drop) = len.checked_sub(digits).filter(|drop| *drop > 0) else {
        return Some(price);
    };
    let unit = 10_i64.checked_pow(drop)?;
    let rem = raw.checked_rem(unit)?;
    if rem == 0 {
        return Some(price);
    }
    let down = raw.checked_sub(rem)?;
    let rounded = match side {
        Side::Bid => down,
        Side::Ask => down.checked_add(unit)?,
    };
    Some(Price::from_raw(rounded))
}

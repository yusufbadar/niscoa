//! Exact quote arithmetic: notionals, fees and buy reservations. Each function states how it rounds.

use niscoa_types::{Amount, Notional, Price, Qty, Rounding, SCALE, notional};

const SCALE_WIDE: u128 = SCALE as u128;

/// The largest amount the account holds: `i128::MAX` raw units, so that every amount is also a
/// [`Notional`]. Sums stop here instead of at [`Amount::MAX`], and a snapshot with a larger amount is
/// refused.
pub(crate) const MAX_MONEY: Amount = Amount::from_raw(i128::MAX.unsigned_abs());
const BPS_DIVISOR: u128 = 10_000;
/// Turns `price raw * qty raw * bps` into raw quote units.
const FEE_DIVISOR: u128 = SCALE_WIDE * BPS_DIVISOR;

/// `a * b / d`, rounded up, without an intermediate overflow while `b * d` fits a `u128`.
/// `None` for `d == 0` or a result that does not fit.
pub(crate) fn mul_div_ceil(a: u128, b: u128, d: u128) -> Option<u128> {
    let whole = a.checked_div(d)?.checked_mul(b)?;
    let part = a.checked_rem(d)?.checked_mul(b)?;
    let part_ceil = part
        .checked_div(d)?
        .checked_add(u128::from(part.checked_rem(d)? != 0))?;
    whole.checked_add(part_ceil)
}

/// `price raw * qty raw`: the exact value in units of 10^-16 quote. `None` for a negative price.
pub(crate) fn exact_product(price: Price, qty: Qty) -> Option<u128> {
    u128::try_from(price.raw())
        .ok()?
        .checked_mul(u128::from(qty.raw()))
}

/// The quote value of `qty` at `price` through [`notional`], rounded as given. `None` for a negative
/// result.
pub(crate) fn quote_amount(price: Price, qty: Qty, rounding: Rounding) -> Option<Amount> {
    Amount::try_from(notional(price, qty, rounding)).ok()
}

/// The fee on an exact product: `ceil(product * bps / 10^12)`, which is `ceil(notional * bps / 10 000)`
/// on the unrounded notional.
pub(crate) fn fee_on_product(product: u128, bps: u32) -> Option<Amount> {
    mul_div_ceil(product, u128::from(bps), FEE_DIVISOR).map(Amount::from_raw)
}

/// A buy's reservation: `n = ceil(price * qty / 10^8)` plus `ceil(n * bps / 10 000)`.
/// `None` when the amount does not fit.
pub(crate) fn reservation(price: Price, qty: Qty, bps: u32) -> Option<Amount> {
    let cost = quote_amount(price, qty, Rounding::Up)?;
    let fee = mul_div_ceil(cost.raw(), u128::from(bps), BPS_DIVISOR)?;
    cost.checked_add(Amount::from_raw(fee))
}

/// `a - b`, or zero when `b > a`.
pub(crate) fn sub_or_zero(a: Amount, b: Amount) -> Amount {
    a.checked_sub(b).unwrap_or(Amount::ZERO)
}

/// `a + b`, held at [`MAX_MONEY`].
pub(crate) fn add_or_max(a: Amount, b: Amount) -> Amount {
    a.checked_add(b).unwrap_or(Amount::MAX).min(MAX_MONEY)
}

/// Whether a P&L lies in `-i128::MAX..=i128::MAX`, the range whose negation never overflows.
pub(crate) fn pnl_in_range(value: Notional) -> bool {
    value != Notional::MIN
}

/// An amount as a notional. `None` above `i128::MAX`.
pub(crate) fn to_notional(amount: Amount) -> Option<Notional> {
    i128::try_from(amount.raw()).ok().map(Notional::from_raw)
}

/// What a buy order has been charged so far, against what it reserved.
///
/// Charges are cumulative so that the total never passes the reservation: after each fill the order
/// has paid `ceil(sum(price * qty) / 10^8)` and `ceil(sum(price * qty * bps) / 10^12)` in fees. Each
/// fill pays the rise of those two totals. The first fill of an order therefore pays exactly
/// `ceil(notional / 10^8)` and `ceil(notional * bps / 10 000)`; a later one may pay one raw unit less.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct BuyCharges {
    reserved: Amount,
    cost_exact: u128,
    fee_exact: u128,
    charged_cost: Amount,
    charged_fee: Amount,
}

impl BuyCharges {
    pub(crate) fn new(reserved: Amount) -> Self {
        Self {
            reserved,
            ..Self::default()
        }
    }

    /// The part of the reservation still held: the reservation minus what was charged.
    pub(crate) fn held(&self) -> Amount {
        let charged = add_or_max(self.charged_cost, self.charged_fee);
        sub_or_zero(self.reserved, charged)
    }

    /// Records a fill and returns `(cost, fee)` to debit. `None` when a total does not fit, which
    /// cannot happen for an order whose reservation was computed at placement.
    pub(crate) fn charge(&mut self, price: Price, qty: Qty, bps: u32) -> Option<(Amount, Amount)> {
        let product = exact_product(price, qty)?;
        let cost_exact = self.cost_exact.checked_add(product)?;
        let fee_exact = self
            .fee_exact
            .checked_add(product.checked_mul(u128::from(bps))?)?;
        let total_cost = Amount::from_raw(mul_div_ceil(cost_exact, 1, SCALE_WIDE)?);
        let total_fee = Amount::from_raw(mul_div_ceil(fee_exact, 1, FEE_DIVISOR)?);
        let cost = total_cost.checked_sub(self.charged_cost)?;
        let fee = total_fee.checked_sub(self.charged_fee)?;
        self.cost_exact = cost_exact;
        self.fee_exact = fee_exact;
        self.charged_cost = total_cost;
        self.charged_fee = total_fee;
        Some((cost, fee))
    }
}

/// Whether the fees of every fill of `qty` at prices up to `price` can be totalled without overflow.
pub(crate) fn fee_total_fits(price: Price, qty: Qty, bps: u32) -> bool {
    exact_product(price, qty)
        .and_then(|product| product.checked_mul(u128::from(bps)))
        .is_some()
}

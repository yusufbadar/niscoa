//! Long-only positions: average cost and realised P&L, both after every fee.

use niscoa_types::{Amount, MarketId, Notional, Price, Qty, Rounding, SCALE, notional};
use serde::{Deserialize, Serialize};

use crate::money::{add_or_max, mul_div_ceil, pnl_in_range, to_notional};

/// The holding of one market. A market stays listed after its quantity returns to zero.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    /// The market.
    pub market: MarketId,
    /// The quantity held. Never negative: positions are long only.
    pub qty: Qty,
    /// The average cost of `qty`, buy fees included. Zero when `qty` is zero.
    pub avg_cost: Price,
    /// Profit of the sells so far, after every fee: buy fees through `avg_cost`, and the sell fees.
    pub realized_pnl: Notional,
    /// Every fee paid in the market.
    pub fees: Amount,
}

impl Position {
    pub(crate) fn new(market: MarketId) -> Self {
        Self {
            market,
            qty: Qty::ZERO,
            avg_cost: Price::ZERO,
            realized_pnl: Notional::ZERO,
            fees: Amount::ZERO,
        }
    }

    /// The exact cost basis of the quantity held, in units of 10^-16 quote, as far as `avg_cost` can
    /// tell: `avg_cost * qty`. Used for positions that come from a snapshot.
    pub(crate) fn basis_from_avg(&self) -> Option<u128> {
        u128::try_from(self.avg_cost.raw())
            .ok()?
            .checked_mul(u128::from(self.qty.raw()))
    }

    /// Adds a buy fill to the position and to `basis`, the exact cost basis of the quantity held in
    /// units of 10^-16 quote: the sum of `price raw * qty raw + fee raw * 10^8`, so the fee paid is
    /// part of the cost. The new average cost is `basis / qty` rounded up once, so the rounding does
    /// not build up over many buys. Returns the new basis. `None` on overflow. The position is then
    /// unchanged.
    pub(crate) fn buy(&mut self, basis: u128, price: Price, qty: Qty, fee: Amount) -> Option<u128> {
        let new_qty = self.qty.checked_add(qty)?;
        let product = u128::from(qty.raw()).checked_mul(u128::try_from(price.raw()).ok()?)?;
        let fee_wide = fee.raw().checked_mul(u128::from(SCALE))?;
        let added = product.checked_add(fee_wide)?;
        let total = basis.checked_add(added)?;
        let avg = if new_qty.is_zero() {
            0
        } else {
            mul_div_ceil(total, 1, u128::from(new_qty.raw()))?
        };
        self.avg_cost = Price::from_raw(i64::try_from(avg).ok()?);
        self.qty = new_qty;
        self.fees = add_or_max(self.fees, fee);
        Some(total)
    }

    /// Removes a sell fill and returns its realised P&L, `(price - avg_cost) * qty / 10^8` rounded
    /// toward negative infinity minus `fee`, and the new basis: the old one scaled to the quantity
    /// left, rounded up. The average cost does not change. `None` when the position is smaller than
    /// `qty`, on overflow, or when the position's realised P&L would reach `i128::MIN`; the position
    /// is then unchanged.
    pub(crate) fn sell(
        &mut self,
        basis: u128,
        price: Price,
        qty: Qty,
        fee: Amount,
    ) -> Option<(Notional, u128)> {
        let new_qty = self.qty.checked_sub(qty)?;
        let realized = pnl(price, self.avg_cost, qty)?.checked_sub(to_notional(fee)?)?;
        let new_basis = if new_qty.is_zero() {
            0
        } else {
            mul_div_ceil(basis, u128::from(new_qty.raw()), u128::from(self.qty.raw()))?
        };
        self.realized_pnl = self
            .realized_pnl
            .checked_add(realized)
            .filter(|total| pnl_in_range(*total))?;
        self.qty = new_qty;
        if new_qty.is_zero() {
            self.avg_cost = Price::ZERO;
        }
        self.fees = add_or_max(self.fees, fee);
        Some((realized, new_basis))
    }

    /// Value at `mark`: `mark * qty / 10^8` rounded down. `None` for a negative mark.
    pub(crate) fn value_at(&self, mark: Price) -> Option<Amount> {
        Amount::try_from(notional(mark, self.qty, Rounding::Down)).ok()
    }
}

/// `(price - cost) * qty / 10^8`, rounded toward negative infinity.
pub(crate) fn pnl(price: Price, cost: Price, qty: Qty) -> Option<Notional> {
    let diff = price.checked_sub(cost)?;
    // `notional` rounds the magnitude: down for a gain and up for a loss is the floor.
    let rounding = if diff.raw() < 0 {
        Rounding::Up
    } else {
        Rounding::Down
    };
    Some(notional(diff, qty, rounding))
}

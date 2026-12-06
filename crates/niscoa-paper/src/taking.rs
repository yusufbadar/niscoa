//! Fill rule 1: what an incoming paper order would take from the visible book.

use niscoa_book::Book;
use niscoa_types::md::L3Order;
use niscoa_types::{Price, Qty, Side};

use crate::market::MarketState;

/// Liquidity taken at one price, and the venue orders it came from in queue order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TakeLevel {
    pub(crate) price: Price,
    pub(crate) qty: Qty,
    pub(crate) from: Vec<(L3Order, Qty)>,
}

/// The walk of an incoming order over the opposite side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TakePlan {
    pub(crate) levels: Vec<TakeLevel>,
}

impl TakePlan {
    /// The worst price the order would take at.
    pub(crate) fn worst(&self) -> Option<Price> {
        self.levels.last().map(|level| level.price)
    }

    pub(crate) fn takes(&self) -> bool {
        !self.levels.is_empty()
    }
}

/// Walks the side opposite to `side` from its best price in queue order, taking what paper orders
/// have not already taken, until `qty` is covered or the next price is beyond `limit`.
pub(crate) fn plan(
    book: &Book,
    market: &MarketState,
    side: Side,
    limit: Option<Price>,
    qty: Qty,
) -> TakePlan {
    let mut plan = TakePlan::default();
    let mut left = qty;
    for level in book.levels(side.opposite()) {
        if left.is_zero() {
            break;
        }
        let crosses = match (side, limit) {
            (_, None) => true,
            (Side::Bid, Some(limit)) => level.price <= limit,
            (Side::Ask, Some(limit)) => level.price >= limit,
        };
        if !crosses {
            break;
        }
        let mut taken = TakeLevel {
            price: level.price,
            qty: Qty::ZERO,
            from: Vec::new(),
        };
        for order in book.orders_at(side.opposite(), level.price) {
            if left.is_zero() {
                break;
            }
            let take = market.available(&order).min(left);
            if take.is_zero() {
                continue;
            }
            left = left.checked_sub(take).unwrap_or(Qty::ZERO);
            taken.qty = taken.qty.checked_add(take).unwrap_or(Qty::MAX);
            taken.from.push((order, take));
        }
        if !taken.qty.is_zero() {
            plan.levels.push(taken);
        }
    }
    plan
}

/// Whether a limit order on `side` at `limit` crosses the best visible price of the other side,
/// liquidity that paper orders already took included.
pub(crate) fn crosses_visible(book: &Book, side: Side, limit: Price) -> bool {
    match (side, book.best(side.opposite())) {
        (_, None) => false,
        (Side::Bid, Some(best)) => best.price <= limit,
        (Side::Ask, Some(best)) => best.price >= limit,
    }
}

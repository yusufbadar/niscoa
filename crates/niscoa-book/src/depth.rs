//! Aggregated depth, optionally grouped into price buckets.

use niscoa_types::{Amount, Price, Side};
use serde::{Deserialize, Serialize};

use crate::book::Book;

/// One row of aggregated depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DepthLevel {
    /// The level price, or the bucket price when grouped.
    pub price: Price,
    /// The quantity in this row.
    pub qty: Amount,
    /// The quantity of this row and every row nearer the best price.
    pub cumulative: Amount,
    /// The number of orders in this row.
    pub orders: u32,
}

/// The bucket of `price`: a bid rounds down and an ask up to a multiple of `step`.
///
/// An ask whose rounded price would pass `Price::MAX` goes to the largest multiple below it, which
/// keeps the mapping monotone.
fn bucket(side: Side, price: i64, step: i64) -> Option<i64> {
    let floor = price.checked_div(step)?.checked_mul(step)?;
    match side {
        Side::Bid => Some(floor),
        Side::Ask if floor == price => Some(floor),
        Side::Ask => Some(floor.checked_add(step).unwrap_or(floor)),
    }
}

fn add(a: Amount, b: Amount) -> Amount {
    a.checked_add(b).unwrap_or(Amount::MAX)
}

impl Book {
    /// Up to `max_levels` rows of `side` from the best price outward.
    ///
    /// With `group = Some(step)` levels are merged into buckets: a bid price rounds down and an ask
    /// price up to a multiple of `step`. A step that is not positive means no grouping. Grouping keeps
    /// the total quantity, and the last row returned is always complete.
    #[must_use]
    pub fn depth(&self, side: Side, max_levels: usize, group: Option<Price>) -> Vec<DepthLevel> {
        let step = group.filter(|step| step.is_positive()).map(Price::raw);
        let mut out: Vec<DepthLevel> = Vec::new();
        let mut cumulative = Amount::ZERO;
        for level in self.levels(side) {
            let price = match step {
                Some(step) => bucket(side, level.price.raw(), step).map_or(level.price, Price::from_raw),
                None => level.price,
            };
            cumulative = add(cumulative, level.qty);
            if let Some(last) = out.last_mut()
                && last.price == price
            {
                last.qty = add(last.qty, level.qty);
                last.cumulative = cumulative;
                last.orders = last.orders.saturating_add(level.orders);
                continue;
            }
            if out.len() >= max_levels {
                break;
            }
            out.push(DepthLevel {
                price,
                qty: level.qty,
                cumulative,
                orders: level.orders,
            });
        }
        out
    }
}

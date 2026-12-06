//! Per-order views: queue position and the order of the Bitfinex checksum.

use niscoa_types::md::L3Order;
use niscoa_types::{Amount, OrderId, Side};
use serde::{Deserialize, Serialize};

use crate::book::Book;

/// What rests ahead of an order in its level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueuePosition {
    /// The number of orders ahead.
    pub orders_ahead: u32,
    /// Their total quantity.
    pub qty_ahead: Amount,
}

impl Book {
    /// The orders ahead of `id` in its level and their total quantity. Walks the level from its head.
    #[must_use]
    pub fn queue_position(&self, id: OrderId) -> Option<QueuePosition> {
        let target = self.order(id)?;
        let mut position = QueuePosition {
            orders_ahead: 0,
            qty_ahead: Amount::ZERO,
        };
        for order in self.orders_at(target.side, target.price) {
            if order.id == id {
                return Some(position);
            }
            position.orders_ahead = position.orders_ahead.saturating_add(1);
            position.qty_ahead = position
                .qty_ahead
                .checked_add(Amount::from(order.qty))
                .unwrap_or(Amount::MAX);
        }
        None
    }

    /// The best `n` orders of `side` by price, best first, and by ascending id at one price.
    ///
    /// This is the order of the Bitfinex book checksum. It differs from queue order.
    #[must_use]
    pub fn top_by_price_then_id(&self, side: Side, n: usize) -> Vec<L3Order> {
        let mut out = Vec::with_capacity(n.min(self.order_count(side)));
        let mut scratch: Vec<L3Order> = Vec::new();
        for level in self.levels(side) {
            let room = n.saturating_sub(out.len());
            let Some(last) = room.checked_sub(1) else {
                break;
            };
            scratch.clear();
            scratch.extend(self.orders_at(side, level.price));
            // Only the `room` lowest ids are needed, so partition them out before sorting.
            if last < scratch.len() {
                scratch.select_nth_unstable_by_key(last, |order| order.id);
                scratch.truncate(room);
            }
            scratch.sort_unstable_by_key(|order| order.id);
            out.append(&mut scratch);
        }
        out
    }
}

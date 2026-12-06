//! The modelled queue ahead of a resting paper order: fill rules 4, 5, 6, 7 and 11.

use std::collections::BTreeMap;

use niscoa_book::{Book, BookChange, QueuePosition};
use niscoa_types::{Amount, OrderId, Price, Qty, Side};

use crate::credits::PriceCredits;
use crate::money::{add_or_max, sub_or_zero};
use crate::orders::OpenOrder;

/// Venue quantity ahead of one paper order and the venue orders it was counted from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Queue {
    ahead: Amount,
    /// Venue orders that were ahead when the paper order joined, with the quantity counted for each.
    ids: BTreeMap<OrderId, Qty>,
}

impl Queue {
    /// Rule 4: everything visible at `price` on `side` is ahead, minus `trade_credit`, the quantity
    /// a trade already consumed there whose book change has not arrived. That change nets against
    /// the credit and does not move the queue, so the quantity must not count as ahead. Later
    /// arrivals are not tracked.
    pub(crate) fn join(book: &Book, side: Side, price: Price, trade_credit: Amount) -> Self {
        let mut queue = Self::default();
        for order in book.orders_at(side, price) {
            queue.ahead = add_or_max(queue.ahead, Amount::from(order.qty));
            queue.ids.insert(order.id, order.qty);
        }
        queue.ahead = sub_or_zero(queue.ahead, trade_credit);
        queue
    }

    pub(crate) fn ahead(&self) -> Amount {
        self.ahead
    }

    pub(crate) fn tracks(&self, id: OrderId) -> bool {
        self.ids.contains_key(&id)
    }

    /// The tracked venue orders with quantity left, and `ahead`.
    pub(crate) fn position(&self) -> QueuePosition {
        let orders = self.ids.values().filter(|qty| !qty.is_zero()).count();
        QueuePosition {
            orders_ahead: u32::try_from(orders).unwrap_or(u32::MAX),
            qty_ahead: self.ahead,
        }
    }

    /// Rule 6, `Increased`: the tracked order grew by `by` and stays ahead.
    fn grow(&mut self, id: OrderId, by: Qty) {
        if let Some(tracked) = self.ids.get_mut(&id) {
            *tracked = tracked.checked_add(by).unwrap_or(Qty::MAX);
            self.ahead = add_or_max(self.ahead, Amount::from(by));
        }
    }

    /// Rule 6, `Removed`, `Reduced` and `Moved`: the tracked order now counts for at most `left`.
    /// Returns the tracked quantity that went.
    fn shrink(&mut self, id: OrderId, left: Qty) -> Amount {
        let Some(tracked) = self.ids.get_mut(&id) else {
            return Amount::ZERO;
        };
        let kept = (*tracked).min(left);
        let gone = tracked.checked_sub(kept).unwrap_or(Qty::ZERO);
        *tracked = kept;
        if kept.is_zero() {
            self.ids.remove(&id);
        }
        Amount::from(gone)
    }

    /// Moves the order forward by `by`, never past the front.
    fn advance(&mut self, by: Amount) {
        self.ahead = sub_or_zero(self.ahead, by);
    }

    /// Rule 11: after a new snapshot keeps each tracked order still at the price, at the smaller of
    /// its old and new quantity. `ahead` never grows here.
    pub(crate) fn rebase(&mut self, book: &Book, side: Side, price: Price) {
        let mut kept = BTreeMap::new();
        let mut total = Amount::ZERO;
        for order in book.orders_at(side, price) {
            if let Some(old) = self.ids.get(&order.id) {
                let qty = (*old).min(order.qty);
                total = add_or_max(total, Amount::from(qty));
                kept.insert(order.id, qty);
            }
        }
        self.ids = kept;
        self.ahead = self.ahead.min(total);
    }
}

/// Rule 5: a price is inside the window when its side holds fewer than `book_len` orders or the price
/// is strictly better than the worst visible one.
pub(crate) fn in_window(book: &Book, side: Side, price: Price, book_len: u32) -> bool {
    let len = usize::try_from(book_len).unwrap_or(usize::MAX);
    if book.order_count(side) < len {
        return true;
    }
    match book.worst(side) {
        None => true,
        Some(worst) => match side {
            Side::Bid => price > worst.price,
            Side::Ask => price < worst.price,
        },
    }
}

/// A book change that rule 6 acts on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub(crate) side: Side,
    pub(crate) price: Price,
    pub(crate) id: OrderId,
    kind: TouchKind,
}

#[derive(Clone, Copy, Debug)]
enum TouchKind {
    /// The order left the price, or shrank. `q` is the venue's change, `left` what remains at the price.
    Shrink {
        q: Qty,
        left: Qty,
    },
    Grow {
        by: Qty,
    },
}

impl Touch {
    /// What `change` does to the order it names at its old side and price. `None` for `Added`.
    pub(crate) fn of(change: &BookChange) -> Option<Self> {
        let (order, kind) = match *change {
            BookChange::Added(_) => return None,
            BookChange::Removed(order) => (
                order,
                TouchKind::Shrink {
                    q: order.qty,
                    left: Qty::ZERO,
                },
            ),
            // A move away from the price is a removal of the whole order.
            BookChange::Moved { from, .. } => (
                from,
                TouchKind::Shrink {
                    q: from.qty,
                    left: Qty::ZERO,
                },
            ),
            BookChange::Reduced { order, by } => (
                order,
                TouchKind::Shrink {
                    q: by,
                    left: order.qty,
                },
            ),
            BookChange::Increased { order, by } => (order, TouchKind::Grow { by }),
        };
        Some(Self {
            side: order.side,
            price: order.price,
            id: order.id,
            kind,
        })
    }

    /// Rule 6 for the paper orders at the touch's side and price that track its id.
    ///
    /// A shrink of `q` nets against the trade credit once for the price: `r = q - min(q, trade)`, and
    /// `r` joins the removal credit. Each tracker then moves forward by the smaller of `r` and the
    /// quantity it had counted for the order. A growth adds to `ahead`.
    pub(crate) fn apply(&self, credits: &mut PriceCredits, trackers: &mut [&mut OpenOrder], now_ms: u64) {
        match self.kind {
            TouchKind::Grow { by } => {
                for order in trackers.iter_mut() {
                    if let Some(queue) = order.queue.as_mut() {
                        queue.grow(self.id, by);
                    }
                }
            }
            TouchKind::Shrink { q, left } => {
                let rest = credits.net_removal(Amount::from(q), now_ms);
                for order in trackers.iter_mut() {
                    if let Some(queue) = order.queue.as_mut() {
                        let gone = queue.shrink(self.id, left);
                        queue.advance(gone.min(rest));
                    }
                }
            }
        }
    }
}

/// Rule 7: a trade of `qty` at the bucket's price, taken by the opposite side.
///
/// The trade nets against the removal credit first. What is left walks the queue in join order: it
/// consumes venue quantity ahead of each paper order, then fills that order up to its remaining
/// quantity. The venue quantity consumed joins the trade credit. Returns `(order, fill)` pairs.
///
/// Quantity that fills one paper order is spent: it does not also consume venue quantity ahead of a
/// later paper order. On the venue that quantity hit real orders, so a later order may end up with
/// more ahead than the venue has. The error is on the late side.
pub(crate) fn trade_at_price(
    qty: Qty,
    credits: &mut PriceCredits,
    bucket: &mut [&mut OpenOrder],
    now_ms: u64,
) -> Vec<(OrderId, Qty)> {
    let mut left = credits.net_trade(Amount::from(qty));
    let mut consumed = Amount::ZERO;
    let mut fills = Vec::new();
    for order in bucket.iter_mut() {
        let remaining = Amount::from(order.remaining());
        let Some(queue) = order.queue.as_mut() else {
            continue;
        };
        let still_ahead = sub_or_zero(queue.ahead(), consumed);
        let eaten = left.min(still_ahead);
        consumed = add_or_max(consumed, eaten);
        left = sub_or_zero(left, eaten);
        queue.advance(consumed);
        let fill = left.min(remaining);
        left = sub_or_zero(left, fill);
        if let Ok(fill) = Qty::try_from(fill)
            && !fill.is_zero()
        {
            fills.push((order.id(), fill));
        }
    }
    credits.add_trade(consumed, now_ms);
    fills
}

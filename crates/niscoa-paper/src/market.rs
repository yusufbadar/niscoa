//! What the account remembers about one market between calls.

use std::collections::BTreeMap;

use niscoa_book::{Book, BookChange};
use niscoa_types::md::{FeedState, L3Order};
use niscoa_types::{OrderId, Price, Qty, Side};

use crate::config::PaperMarket;
use crate::credits::Credits;

/// Quantity paper orders took from one venue order (fill rule 2), and the order as it was then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Consumed {
    pub(crate) seen: L3Order,
    pub(crate) qty: Qty,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct MarketState {
    pub(crate) spec: PaperMarket,
    pub(crate) feed: FeedState,
    best_bid: Option<Price>,
    best_ask: Option<Price>,
    last_trade: Option<Price>,
    pub(crate) consumed: BTreeMap<OrderId, Consumed>,
    pub(crate) credits: Credits,
}

impl MarketState {
    /// A market starts `Connecting`: not `Live` until told.
    pub(crate) fn new(spec: PaperMarket) -> Self {
        Self {
            spec,
            feed: FeedState::Connecting,
            best_bid: None,
            best_ask: None,
            last_trade: None,
            consumed: BTreeMap::new(),
            credits: Credits::default(),
        }
    }

    pub(crate) fn is_live(&self) -> bool {
        self.feed == FeedState::Live
    }

    /// Remembers the best prices of `book` for the mark.
    pub(crate) fn observe_book(&mut self, book: &Book) {
        self.best_bid = book.best(Side::Bid).map(|level| level.price);
        self.best_ask = book.best(Side::Ask).map(|level| level.price);
    }

    pub(crate) fn observe_trade(&mut self, price: Price) {
        self.last_trade = Some(price);
    }

    /// The middle of best bid and best ask, rounded down, when both exist. Otherwise the last trade
    /// price.
    pub(crate) fn mark(&self) -> Option<Price> {
        match (self.best_bid, self.best_ask) {
            (Some(bid), Some(ask)) => i128::from(bid.raw())
                .checked_add(i128::from(ask.raw()))
                .and_then(|sum| sum.checked_div_euclid(2))
                .and_then(|mid| i64::try_from(mid).ok())
                .map(Price::from_raw),
            _ => self.last_trade,
        }
    }

    /// Venue quantity of `order` that paper orders have not taken.
    pub(crate) fn available(&self, order: &L3Order) -> Qty {
        match self.consumed.get(&order.id) {
            Some(consumed) if consumed.seen == *order => {
                order.qty.checked_sub(consumed.qty).unwrap_or(Qty::ZERO)
            }
            _ => order.qty,
        }
    }

    /// Rule 2: remembers that a paper order took `qty` from `order`.
    pub(crate) fn consume(&mut self, order: L3Order, qty: Qty) {
        let entry = self.consumed.entry(order.id).or_insert(Consumed {
            seen: order,
            qty: Qty::ZERO,
        });
        if entry.seen != order {
            *entry = Consumed {
                seen: order,
                qty: Qty::ZERO,
            };
        }
        entry.qty = entry.qty.checked_add(qty).unwrap_or(order.qty).min(order.qty);
    }

    /// Rule 2: the memory for an id goes when the venue changes or removes it.
    pub(crate) fn forget_consumed(&mut self, change: &BookChange) {
        let id = match change {
            BookChange::Added(order) | BookChange::Removed(order) => order.id,
            BookChange::Reduced { order, .. } | BookChange::Increased { order, .. } => order.id,
            BookChange::Moved { from, .. } => from.id,
        };
        self.consumed.remove(&id);
    }

    /// After a snapshot keeps only the memory of venue orders that are exactly as they were.
    pub(crate) fn rebase_consumed(&mut self, book: &Book) {
        self.consumed
            .retain(|id, consumed| book.order(*id) == Some(consumed.seen));
    }
}

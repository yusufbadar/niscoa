//! An open paper order with its modelled queue and its charges.

use niscoa_book::Book;
use niscoa_types::{Amount, MarketId, OrderId, Price, Qty, Side};

use crate::events::{PaperOrder, PaperOrderRequest, PaperOrderStatus};
use crate::money::BuyCharges;
use crate::queue::{Queue, in_window};

/// An order that is open. Market and `Ioc` orders are open only while `place` runs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct OpenOrder {
    /// The public view, kept current.
    pub(crate) order: PaperOrder,
    /// The rounded limit price, or `None` for a market order.
    pub(crate) price: Option<Price>,
    /// The modelled queue while the order rests inside the window.
    pub(crate) queue: Option<Queue>,
    /// Reservation and charges of a buy. Empty for a sell.
    pub(crate) charges: BuyCharges,
    /// Placed while the market was not live and not yet checked against a usable book. Such an order
    /// neither takes nor fills until it joins.
    pub(crate) deferred: bool,
}

impl OpenOrder {
    pub(crate) fn new(
        id: OrderId,
        request: PaperOrderRequest,
        price: Option<Price>,
        charges: BuyCharges,
        now_ms: u64,
    ) -> Self {
        let qty = request.qty;
        Self {
            order: PaperOrder {
                id,
                request,
                price,
                filled: Qty::ZERO,
                remaining: qty,
                status: PaperOrderStatus::Open,
                estimated: false,
                queue: None,
                created_at_ms: now_ms,
            },
            price,
            queue: None,
            charges,
            deferred: false,
        }
    }

    pub(crate) fn id(&self) -> OrderId {
        self.order.id
    }

    pub(crate) fn side(&self) -> Side {
        self.order.request.side
    }

    pub(crate) fn market(&self) -> &MarketId {
        &self.order.request.market
    }

    pub(crate) fn remaining(&self) -> Qty {
        self.order.remaining
    }

    /// The resting price and side of a limit order in `market`.
    pub(crate) fn rests_at(&self, market: &MarketId) -> Option<(Side, Price)> {
        if self.market() == market {
            self.price.map(|price| (self.side(), price))
        } else {
            None
        }
    }

    /// Rule 4 and 5: starts resting. Inside the window the queue is everything visible at the price
    /// minus `trade_credit` (see [`Queue::join`]); outside it the order is estimated.
    pub(crate) fn join(&mut self, book: &Book, book_len: u32, trade_credit: Amount) {
        let Some(price) = self.price else {
            return;
        };
        self.deferred = false;
        if in_window(book, self.side(), price, book_len) {
            self.queue = Some(Queue::join(book, self.side(), price, trade_credit));
            self.order.estimated = false;
        } else {
            self.queue = None;
            self.order.estimated = true;
        }
        self.refresh_view();
    }

    /// Starts resting without a queue while the market is not live: the book may be empty or void.
    /// See `PaperAccount::activate` for when it joins.
    pub(crate) fn defer(&mut self) {
        self.deferred = true;
        self.queue = None;
        self.order.estimated = true;
        self.refresh_view();
    }

    /// Copies the queue into the public view.
    pub(crate) fn refresh_view(&mut self) {
        self.order.queue = match (&self.queue, self.order.status, self.order.estimated) {
            (Some(queue), PaperOrderStatus::Open, false) => Some(queue.position()),
            _ => None,
        };
    }
}

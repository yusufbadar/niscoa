//! Helpers shared by the integration tests. Books and tapes are synthetic.
#![allow(dead_code)]

use niscoa_book::{Book, BookChange};
use niscoa_paper::{
    PaperAccount, PaperConfig, PaperEvent, PaperFill, PaperMarket, PaperOrder, PaperOrderRequest, PaperReject,
};
use niscoa_types::md::{FeedState, L3Delta, L3Order, MarketEvent, Trade};
use niscoa_types::{Amount, MarketId, OrderId, OrderKind, Price, Qty, Side, Tif};

pub const T0: u64 = 1_796_472_000_000;

pub fn btc() -> MarketId {
    "BTC-USD".parse().unwrap()
}

/// A price in decimal text.
pub fn px(text: &str) -> Price {
    Price::parse(text).unwrap()
}

/// A quantity in decimal text.
pub fn qty(text: &str) -> Qty {
    Qty::parse(text).unwrap()
}

/// An amount in decimal text.
pub fn amt(text: &str) -> Amount {
    Amount::parse(text).unwrap()
}

pub fn venue(id: u64, side: Side, price: &str, q: &str) -> L3Order {
    L3Order {
        id: OrderId(id),
        side,
        price: px(price),
        qty: qty(q),
    }
}

pub fn bid(id: u64, price: &str, q: &str) -> L3Order {
    venue(id, Side::Bid, price, q)
}

pub fn ask(id: u64, price: &str, q: &str) -> L3Order {
    venue(id, Side::Ask, price, q)
}

pub fn spec(book_len: u32) -> PaperMarket {
    PaperMarket {
        market: btc(),
        min_qty: qty("0.0001"),
        price_sig_digits: 0,
        book_len,
    }
}

pub fn limit(side: Side, price: &str, q: &str) -> PaperOrderRequest {
    PaperOrderRequest {
        market: btc(),
        side,
        kind: OrderKind::Limit(px(price)),
        qty: qty(q),
        tif: Tif::Gtc,
        post_only: false,
    }
}

pub fn market_order(side: Side, q: &str) -> PaperOrderRequest {
    PaperOrderRequest {
        market: btc(),
        side,
        kind: OrderKind::Market,
        qty: qty(q),
        tif: Tif::Ioc,
        post_only: false,
    }
}

/// One account, one market, one book. Every call appends to `events`.
pub struct Harness {
    pub book: Book,
    pub account: PaperAccount,
    pub state: FeedState,
    pub now: u64,
    pub events: Vec<PaperEvent>,
    pub changes: Vec<BookChange>,
}

impl Harness {
    pub fn new(book_len: u32) -> Self {
        Self::with_config(PaperConfig::default(), book_len)
    }

    pub fn with_config(config: PaperConfig, book_len: u32) -> Self {
        let mut account = PaperAccount::new(config, T0);
        account.set_market(spec(book_len));
        Self {
            book: Book::new(),
            account,
            state: FeedState::Live,
            now: T0,
            events: Vec::new(),
            changes: Vec::new(),
        }
    }

    /// A live market with this book.
    pub fn live(book_len: u32, orders: &[L3Order]) -> Self {
        let mut h = Self::new(book_len);
        h.snapshot(orders);
        h.status(FeedState::Live);
        h
    }

    pub fn advance(&mut self, ms: u64) {
        self.now += ms;
    }

    pub fn snapshot(&mut self, orders: &[L3Order]) {
        self.book.apply_snapshot(orders).unwrap();
        self.account
            .on_book_reset(&btc(), &self.book, self.now, &mut self.events);
    }

    pub fn batch(&mut self, deltas: &[L3Delta]) -> Vec<BookChange> {
        let mut changes = Vec::new();
        self.book.apply_batch(deltas, &mut changes).unwrap();
        self.account
            .on_book_changes(&btc(), &changes, &self.book, self.now, &mut self.events);
        self.changes.extend(changes.iter().copied());
        changes
    }

    pub fn set(&mut self, order: L3Order) -> Vec<BookChange> {
        self.batch(&[L3Delta::Set(order)])
    }

    pub fn remove(&mut self, id: u64, side: Side) -> Vec<BookChange> {
        self.batch(&[L3Delta::Remove {
            id: OrderId(id),
            side,
        }])
    }

    pub fn trade(&mut self, price: &str, q: &str, taker: Side) {
        let trade = Trade {
            id: self.now,
            time_ms: self.now,
            price: px(price),
            qty: qty(q),
            taker_side: taker,
        };
        self.account
            .on_trade(&btc(), &trade, &self.book, self.state, self.now, &mut self.events);
    }

    pub fn status(&mut self, state: FeedState) {
        self.state = state;
        self.account.on_state(&btc(), state, self.now, &mut self.events);
    }

    pub fn tick(&mut self) {
        self.account.on_time(self.now, &mut self.events);
    }

    pub fn place(&mut self, request: PaperOrderRequest) -> Result<OrderId, PaperReject> {
        self.account
            .place(request, &self.book, self.state, self.now, &mut self.events)
    }

    pub fn cancel(&mut self, id: OrderId) -> Result<(), PaperReject> {
        self.account.cancel(id, self.now, &mut self.events)
    }

    /// Feeds one market event the way a terminal does. `TradeSnapshot` is ignored (rule 12).
    pub fn feed(&mut self, event: &MarketEvent) {
        match event {
            MarketEvent::BookSnapshot { orders, .. } => self.snapshot(orders),
            MarketEvent::BookBatch { deltas, .. } => {
                self.batch(deltas);
            }
            MarketEvent::Trade { trade, .. } => {
                self.account
                    .on_trade(&btc(), trade, &self.book, self.state, self.now, &mut self.events)
            }
            MarketEvent::Status { state, .. } => self.status(*state),
            MarketEvent::TradeSnapshot { .. }
            | MarketEvent::Ticker { .. }
            | MarketEvent::Candle { .. }
            | MarketEvent::CandleSnapshot { .. } => {}
        }
    }

    pub fn fills(&self) -> Vec<PaperFill> {
        fills(&self.events)
    }

    pub fn order(&self, id: OrderId) -> Option<PaperOrder> {
        self.account.orders().into_iter().find(|o| o.id == id)
    }

    /// `qty_ahead` of an open order.
    pub fn ahead(&self, id: OrderId) -> Option<Amount> {
        self.order(id)?.queue.map(|q| q.qty_ahead)
    }

    pub fn take_events(&mut self) -> Vec<PaperEvent> {
        std::mem::take(&mut self.events)
    }
}

pub fn fills(events: &[PaperEvent]) -> Vec<PaperFill> {
    events
        .iter()
        .filter_map(|event| match event {
            PaperEvent::Filled { fill, .. } => Some(fill.clone()),
            _ => None,
        })
        .collect()
}

pub fn filled_qty(events: &[PaperEvent], id: OrderId) -> Qty {
    fills(events)
        .iter()
        .filter(|f| f.order_id == id)
        .fold(Qty::ZERO, |sum, f| sum.checked_add(f.qty).unwrap())
}

//! The paper account: order handling, the fill model, fees, positions, P&L, journal and snapshot.

use std::collections::BTreeMap;
use std::hash::Hash;

use niscoa_book::{Book, BookChange};
use niscoa_types::md::{FeedState, Trade};
use niscoa_types::{Amount, MarketId, Notional, OrderId, OrderKind, Price, Qty, Rounding, Side, Tif};

use crate::config::{PaperConfig, PaperMarket};
use crate::events::{
    Liquidity, PaperCancelReason, PaperEvent, PaperFill, PaperOrder, PaperOrderRequest, PaperOrderStatus,
    PaperReject,
};
use crate::hash::Fnv;
use crate::journal::{BoundedLog, JOURNAL_CAPACITY, JournalEntry, MAX_SEQ};
use crate::market::MarketState;
use crate::money::{
    BuyCharges, add_or_max, exact_product, fee_on_product, fee_total_fits, pnl_in_range, quote_amount,
    reservation, sub_or_zero,
};
use crate::orders::OpenOrder;
use crate::positions::{Position, pnl};
use crate::price::round_to_sig_digits;
use crate::queue::{Touch, in_window, trade_at_price};
use crate::snapshot::{PaperError, PaperSnapshot, SNAPSHOT_VERSION};
use crate::stats::{EQUITY_CURVE_CAPACITY, EQUITY_INTERVAL_MS, EquityPoint, PaperStats};
use crate::taking::{TakeLevel, TakePlan, crosses_visible, plan};
use crate::wire::{MAX_SAFE, count_up};

/// The state of one paper account.
///
/// The account knows the markets given to [`set_market`](Self::set_market). Calls for any other market
/// are ignored, and `place` refuses them. Finished orders leave [`orders`](Self::orders); their history
/// is in the journal.
///
/// Every `now_ms` above 2^53 - 1 is taken as 2^53 - 1, and every count stops at 2^53 - 1, so that the
/// snapshot stays valid JSON.
#[derive(Clone, Debug)]
pub struct PaperAccount {
    config: PaperConfig,
    /// Cash in the quote asset, reservations of open orders included.
    cash: Amount,
    markets: BTreeMap<MarketId, MarketState>,
    positions: BTreeMap<MarketId, Position>,
    /// The exact cost basis of each position in units of 10^-16 quote: sum of
    /// `price raw * qty raw + fee raw * 10^8` of the buys, scaled down by each sell.
    basis: BTreeMap<MarketId, u128>,
    /// Open orders. Their key order is also the order in which they joined a price.
    orders: BTreeMap<OrderId, OpenOrder>,
    next_order_id: u64,
    journal: BoundedLog<JournalEntry>,
    next_seq: u64,
    curve: BoundedLog<EquityPoint>,
    /// The highest equity on the curve, for the drawdown.
    peak: Amount,
    /// When `on_time` last added an equity point.
    last_tick_ms: u64,
    stats: PaperStats,
}

/// An order that passed every check of `place`.
struct Admitted {
    request: PaperOrderRequest,
    /// The rounded limit price, `None` for a market order.
    price: Option<Price>,
    /// `Ioc` for a market order.
    tif: Tif,
    charges: BuyCharges,
    take: TakePlan,
    /// Whether the market was `Live` at placement.
    live: bool,
}

/// A fill decided by the model, applied afterwards.
struct PendingFill {
    id: OrderId,
    price: Price,
    qty: Qty,
    trade_through: bool,
}

impl PaperAccount {
    /// A new account with the configured starting cash and one equity point at `now_ms`.
    ///
    /// A fee rate above [`PaperConfig::MAX_FEE_BPS`] is taken as that rate, and a starting cash above
    /// `i128::MAX` raw units as that amount, the ranges a snapshot accepts.
    #[must_use]
    pub fn new(config: PaperConfig, now_ms: u64) -> Self {
        let config = config.bounded();
        let now_ms = clamp_time(now_ms);
        let mut curve = BoundedLog::new(EQUITY_CURVE_CAPACITY);
        curve.push(EquityPoint {
            time_ms: now_ms,
            equity: config.starting_cash,
        });
        Self {
            cash: config.starting_cash,
            peak: config.starting_cash,
            config,
            markets: BTreeMap::new(),
            positions: BTreeMap::new(),
            basis: BTreeMap::new(),
            orders: BTreeMap::new(),
            next_order_id: 1,
            journal: BoundedLog::new(JOURNAL_CAPACITY),
            next_seq: 1,
            curve,
            last_tick_ms: now_ms,
            stats: PaperStats::default(),
        }
    }

    /// Adds a market, or replaces the settings of a known one and keeps its state.
    pub fn set_market(&mut self, market: PaperMarket) {
        match self.markets.get_mut(&market.market) {
            Some(state) => state.spec = market,
            None => {
                self.markets
                    .insert(market.market.clone(), MarketState::new(market));
            }
        }
    }

    /// Places an order against `book`, the caller's current book of the market, in feed state `state`.
    ///
    /// `state` is recorded as by [`on_state`](Self::on_state) first, so `Closed` cancels the market's
    /// open orders, and deferred orders of a `Live` market join first. Then emits `Accepted`, a
    /// `Filled` for each price the order takes at (rule 1), and a `Cancelled` for a market or `Ioc`
    /// remainder. A `Gtc` limit remainder rests. While the market is not `Live` it rests deferred:
    /// estimated, without a queue, and never filled. It joins at the next book reset if it does not
    /// cross that book, or else at the first call that finds the market `Live`, taking first what it
    /// crosses. A refused order emits nothing of its own and uses no id.
    ///
    /// # Errors
    ///
    /// The [`PaperReject`] of the first rule the request breaks, checked in this order: unknown market,
    /// quote, time in force, post-only with `Ioc`, price, quantity, market not live (a market order,
    /// a post-only order, any order in a `Closed` market, or a limit order that would take), post-only
    /// cross, position (sell) or cash (buy). `UnknownOrder` when the id counter has reached 2^53 - 1.
    pub fn place(
        &mut self,
        request: PaperOrderRequest,
        book: &Book,
        state: FeedState,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) -> Result<OrderId, PaperReject> {
        let now_ms = clamp_time(now_ms);
        if !self.markets.contains_key(&request.market) {
            return Err(PaperReject::UnknownMarket);
        }
        self.on_state(&request.market, state, now_ms, out);
        if let Some(market) = self.markets.get_mut(&request.market) {
            market.observe_book(book);
            market.credits.expire(now_ms);
        }
        // Orders placed earlier keep their priority over this one.
        self.activate(&request.market, book, false, now_ms, out);
        let market = self
            .markets
            .get(&request.market)
            .ok_or(PaperReject::UnknownMarket)?;
        let spec = market.spec.clone();
        if request.market.quote() != self.config.quote.as_str() {
            return Err(PaperReject::QuoteNotSupported);
        }
        if request.tif == Tif::Fok {
            return Err(PaperReject::UnsupportedTif);
        }
        let tif = match request.kind {
            OrderKind::Market => Tif::Ioc,
            OrderKind::Limit(_) => request.tif,
        };
        if request.post_only && tif != Tif::Gtc {
            return Err(PaperReject::PostOnlyNeedsGtc);
        }
        let price = match request.kind {
            OrderKind::Market => None,
            OrderKind::Limit(limit) => {
                if !limit.is_positive() {
                    return Err(PaperReject::InvalidPrice);
                }
                let rounded = round_to_sig_digits(limit, spec.price_sig_digits, request.side)
                    .ok_or(PaperReject::InvalidPrice)?;
                Some(rounded)
            }
        };
        if request.qty.is_zero() || request.qty < spec.min_qty {
            return Err(PaperReject::BelowMinQty);
        }
        let live = state == FeedState::Live;
        // Without a live book a post-only order cannot be checked for a cross.
        if ((price.is_none() || request.post_only) && !live) || state == FeedState::Closed {
            return Err(PaperReject::MarketNotLive);
        }
        let take = plan(book, market, request.side, price, request.qty);
        if take.takes() && !live {
            return Err(PaperReject::MarketNotLive);
        }
        // Rule 3 against the visible book: a venue would refuse a post-only order that crosses
        // liquidity a paper order took.
        if request.post_only && price.is_some_and(|limit| crosses_visible(book, request.side, limit)) {
            return Err(PaperReject::PostOnlyWouldCross);
        }
        let charges = match request.side {
            Side::Ask => {
                if request.qty > self.free_position(&request.market) {
                    return Err(PaperReject::InsufficientPosition);
                }
                BuyCharges::default()
            }
            Side::Bid => {
                let reserved = match price.or_else(|| take.worst()) {
                    Some(at) => self
                        .reservation(at, request.qty)
                        .ok_or(PaperReject::InsufficientCash)?,
                    None => Amount::ZERO,
                };
                if reserved > self.free_cash() {
                    return Err(PaperReject::InsufficientCash);
                }
                BuyCharges::new(reserved)
            }
        };
        // Ids are never reused, and the counter never passes 2^53 - 1, the most a snapshot holds.
        if self.next_order_id >= MAX_SAFE {
            return Err(PaperReject::UnknownOrder);
        }
        let admitted = Admitted {
            request,
            price,
            tif,
            charges,
            take,
            live,
        };
        Ok(self.accept(admitted, book, spec.book_len, now_ms, out))
    }

    /// Cancels an open order with the reason `Requested`.
    ///
    /// # Errors
    ///
    /// [`PaperReject::UnknownOrder`] for an id never given out, [`PaperReject::OrderNotOpen`] for an
    /// order that has filled or was cancelled.
    pub fn cancel(&mut self, id: OrderId, now_ms: u64, out: &mut Vec<PaperEvent>) -> Result<(), PaperReject> {
        let now_ms = clamp_time(now_ms);
        if id.0 == 0 || id.0 >= self.next_order_id {
            return Err(PaperReject::UnknownOrder);
        }
        if !self.orders.contains_key(&id) {
            return Err(PaperReject::OrderNotOpen);
        }
        self.close(id, PaperCancelReason::Requested, now_ms, out);
        Ok(())
    }

    /// Applies the changes one book update made to `book` (rules 2, 5 and 6). `book` is the state after
    /// all of them. In a `Live` market deferred orders then join.
    pub fn on_book_changes(
        &mut self,
        market: &MarketId,
        changes: &[BookChange],
        book: &Book,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) {
        let now_ms = clamp_time(now_ms);
        let Some(state) = self.markets.get_mut(market) else {
            return;
        };
        state.observe_book(book);
        state.credits.expire(now_ms);
        let live = state.is_live();
        for change in changes {
            state.forget_consumed(change);
            if !live {
                continue;
            }
            let Some(touch) = Touch::of(change) else {
                continue;
            };
            let mut trackers: Vec<&mut OpenOrder> = self
                .orders
                .values_mut()
                .filter(|order| {
                    order.rests_at(market) == Some((touch.side, touch.price))
                        && order.queue.as_ref().is_some_and(|queue| queue.tracks(touch.id))
                })
                .collect();
            if trackers.is_empty() {
                continue;
            }
            touch.apply(state.credits.at(touch.side, touch.price), &mut trackers, now_ms);
        }
        self.activate(market, book, false, now_ms, out);
        self.check_window(market, book, now_ms, out);
    }

    /// Applies a new snapshot of `book` (rule 11): rebases each queue, clears the market's credits, joins
    /// the deferred orders that do not cross the book (or all of them in a `Live` market) and checks the
    /// window.
    pub fn on_book_reset(&mut self, market: &MarketId, book: &Book, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let now_ms = clamp_time(now_ms);
        let Some(state) = self.markets.get_mut(market) else {
            return;
        };
        state.observe_book(book);
        state.credits.clear();
        state.rebase_consumed(book);
        for order in self.orders.values_mut() {
            if let (Some((side, price)), Some(queue)) = (order.rests_at(market), order.queue.as_mut()) {
                queue.rebase(book, side, price);
            }
        }
        self.activate(market, book, true, now_ms, out);
        self.check_window(market, book, now_ms, out);
    }

    /// Acts on one new trade (rules 7 and 8). Never call it for the trades of a `TradeSnapshot`
    /// (rule 12). `state` is recorded as by [`on_state`](Self::on_state) first, and deferred orders of a
    /// `Live` market join before the trade acts. An order still deferred is not filled.
    pub fn on_trade(
        &mut self,
        market: &MarketId,
        trade: &Trade,
        book: &Book,
        state: FeedState,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) {
        let now_ms = clamp_time(now_ms);
        self.on_state(market, state, now_ms, out);
        let Some(market_state) = self.markets.get_mut(market) else {
            return;
        };
        market_state.observe_book(book);
        market_state.observe_trade(trade.price);
        market_state.credits.expire(now_ms);
        self.activate(market, book, false, now_ms, out);
        let Some(market_state) = self.markets.get_mut(market) else {
            return;
        };

        // Rule 8: a trade strictly beyond a resting price fills the whole remainder. Only a taker on
        // the other side counts: a print by our own side beyond our price means our order rests
        // through liquidity a paper order took, and no one traded against it.
        let mut fills: Vec<PendingFill> = self
            .orders
            .values()
            .filter(|order| !order.deferred)
            .filter_map(|order| {
                let (side, price) = order.rests_at(market)?;
                let beyond = trade.taker_side == side.opposite()
                    && match side {
                        Side::Bid => trade.price < price,
                        Side::Ask => trade.price > price,
                    };
                beyond.then_some(PendingFill {
                    id: order.id(),
                    price,
                    qty: order.remaining(),
                    trade_through: true,
                })
            })
            .collect();

        // Rule 7, suspended while the market is not live (rule 10).
        if market_state.is_live() {
            let side = trade.taker_side.opposite();
            let mut bucket: Vec<&mut OpenOrder> = self
                .orders
                .values_mut()
                .filter(|order| order.rests_at(market) == Some((side, trade.price)) && order.queue.is_some())
                .collect();
            if !bucket.is_empty() {
                let credits = market_state.credits.at(side, trade.price);
                for (id, qty) in trade_at_price(trade.qty, credits, &mut bucket, now_ms) {
                    fills.push(PendingFill {
                        id,
                        price: trade.price,
                        qty,
                        trade_through: false,
                    });
                }
                for order in bucket {
                    order.refresh_view();
                }
            }
        }

        for fill in fills {
            self.fill(&fill, Liquidity::Maker, now_ms, out);
        }
    }

    /// Records the feed state of a market (rule 10). `Closed` cancels every open order of the market
    /// with `MarketClosed`.
    pub fn on_state(&mut self, market: &MarketId, state: FeedState, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let now_ms = clamp_time(now_ms);
        let Some(market_state) = self.markets.get_mut(market) else {
            return;
        };
        market_state.feed = state;
        if state == FeedState::Closed {
            let ids: Vec<OrderId> = self
                .orders
                .values()
                .filter(|order| order.market() == market)
                .map(OpenOrder::id)
                .collect();
            for id in ids {
                self.close(id, PaperCancelReason::MarketClosed, now_ms, out);
            }
        }
    }

    /// Drops expired credits (rule 9) and adds an equity point when `EQUITY_INTERVAL_MS` has passed
    /// since the last one this function added.
    pub fn on_time(&mut self, now_ms: u64, out: &mut Vec<PaperEvent>) {
        // Nothing here emits an event. `out` keeps the shape of the other handlers.
        let _ = out;
        let now_ms = clamp_time(now_ms);
        for market in self.markets.values_mut() {
            market.credits.expire(now_ms);
        }
        if now_ms.saturating_sub(self.last_tick_ms) >= EQUITY_INTERVAL_MS {
            self.last_tick_ms = now_ms;
            self.record_equity(now_ms);
        }
    }

    /// Cash in the quote asset, reservations of open buys included.
    #[must_use]
    pub fn cash(&self) -> Amount {
        self.cash
    }

    /// The part of cash held for open buys.
    #[must_use]
    pub fn reserved_cash(&self) -> Amount {
        self.orders
            .values()
            .fold(Amount::ZERO, |sum, order| add_or_max(sum, order.charges.held()))
    }

    /// Every position in market order, including those whose quantity is back to zero.
    #[must_use]
    pub fn positions(&self) -> Vec<Position> {
        self.positions.values().cloned().collect()
    }

    /// The open orders by ascending id.
    #[must_use]
    pub fn orders(&self) -> Vec<PaperOrder> {
        self.orders.values().map(|order| order.order.clone()).collect()
    }

    /// Cash plus the value of every position at its mark price, each rounded down. A position whose
    /// market has no mark is valued at its average cost, buy fees included.
    #[must_use]
    pub fn equity(&self) -> Amount {
        self.positions.values().fold(self.cash, |sum, position| {
            let mark = self.mark_price(&position.market).unwrap_or(position.avg_cost);
            add_or_max(sum, position.value_at(mark).unwrap_or(Amount::ZERO))
        })
    }

    /// The mark price of a market: the middle of best bid and best ask of the last book seen, rounded
    /// down, when both exist. Otherwise the last trade price. `None` when neither is known.
    #[must_use]
    pub fn mark_price(&self, market: &MarketId) -> Option<Price> {
        self.markets.get(market)?.mark()
    }

    /// Unrealised P&L of a position: `(mark - avg_cost) * qty / 10^8` rounded toward negative
    /// infinity. The buy fees are in `avg_cost`. `None` without a position or a mark.
    #[must_use]
    pub fn unrealized_pnl(&self, market: &MarketId) -> Option<Notional> {
        let position = self.positions.get(market)?;
        pnl(self.mark_price(market)?, position.avg_cost, position.qty)
    }

    /// The totals of the account.
    #[must_use]
    pub fn stats(&self) -> PaperStats {
        self.stats.clone()
    }

    /// The newest equity points, oldest first; at most `EQUITY_CURVE_CAPACITY`.
    #[must_use]
    pub fn equity_curve(&self) -> &[EquityPoint] {
        self.curve.visible()
    }

    /// The newest journal entries, oldest first; at most `JOURNAL_CAPACITY`.
    #[must_use]
    pub fn journal(&self) -> &[JournalEntry] {
        self.journal.visible()
    }

    /// The whole account as a version 1 snapshot. Market settings, books, queues and credits are not
    /// part of it.
    #[must_use]
    pub fn snapshot(&self) -> PaperSnapshot {
        PaperSnapshot {
            version: SNAPSHOT_VERSION,
            config: self.config.clone(),
            cash: self.cash,
            positions: self.positions(),
            orders: self.orders(),
            next_order_id: OrderId(self.next_order_id),
            journal: self.journal.visible().to_vec(),
            journal_dropped: self.journal.dropped(),
            equity_curve: self.curve.visible().to_vec(),
            equity_curve_dropped: self.curve.dropped(),
            stats: self.stats.clone(),
        }
    }

    /// An account from a snapshot (rule 13). Every open order of the snapshot is cancelled with
    /// `Restored`. Cash, positions, journal, statistics, the equity curve and the order id counter are
    /// kept. Markets must be set again; they start `Connecting`.
    ///
    /// The snapshot has no drawdown peak. The peak after a restore is the highest point of the
    /// retained curve, so a fall from an older, dropped peak no longer counts in `max_drawdown`.
    ///
    /// # Errors
    ///
    /// [`PaperError::UnsupportedVersion`] when `version` is not 1, [`PaperError::Inconsistent`] when
    /// the parts contradict each other. Nothing is emitted then.
    pub fn restore(
        snapshot: PaperSnapshot,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) -> Result<Self, PaperError> {
        let now_ms = clamp_time(now_ms);
        snapshot.validate()?;
        let next_seq = match snapshot.journal.last() {
            Some(entry) => entry.seq.saturating_add(1),
            None => snapshot.journal_dropped.saturating_add(1),
        };
        let peak = snapshot.equity_curve.iter().map(|point| point.equity).max();
        let mut account = Self {
            config: snapshot.config,
            cash: snapshot.cash,
            markets: BTreeMap::new(),
            basis: snapshot
                .positions
                .iter()
                .map(|position| {
                    let basis = position.basis_from_avg().unwrap_or(0);
                    (position.market.clone(), basis)
                })
                .collect(),
            positions: snapshot
                .positions
                .into_iter()
                .map(|position| (position.market.clone(), position))
                .collect(),
            orders: BTreeMap::new(),
            next_order_id: snapshot.next_order_id.0,
            journal: BoundedLog::from_parts(snapshot.journal, snapshot.journal_dropped, JOURNAL_CAPACITY),
            next_seq,
            curve: BoundedLog::from_parts(
                snapshot.equity_curve,
                snapshot.equity_curve_dropped,
                EQUITY_CURVE_CAPACITY,
            ),
            peak: Amount::ZERO,
            last_tick_ms: now_ms,
            stats: snapshot.stats,
        };
        account.peak = peak.unwrap_or_else(|| account.equity());
        for mut order in snapshot.orders {
            order.status = PaperOrderStatus::Cancelled;
            order.queue = None;
            account.emit(
                PaperEvent::Cancelled {
                    order,
                    reason: PaperCancelReason::Restored,
                },
                now_ms,
                out,
            );
        }
        Ok(account)
    }

    /// A hash of the whole state, queues and credits included. Equal histories give equal hashes on
    /// every target. A test aid: the value is not stable across versions.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = Fnv::new();
        self.config.hash(&mut hasher);
        self.cash.hash(&mut hasher);
        self.markets.hash(&mut hasher);
        self.positions.hash(&mut hasher);
        self.basis.hash(&mut hasher);
        self.orders.hash(&mut hasher);
        self.next_order_id.hash(&mut hasher);
        self.journal.digest().hash(&mut hasher);
        self.journal.dropped().hash(&mut hasher);
        self.next_seq.hash(&mut hasher);
        self.curve.digest().hash(&mut hasher);
        self.curve.dropped().hash(&mut hasher);
        self.peak.hash(&mut hasher);
        self.last_tick_ms.hash(&mut hasher);
        self.stats.hash(&mut hasher);
        core::hash::Hasher::finish(&hasher)
    }

    // ---- placing -------------------------------------------------------------------------------

    /// Takes an order that passed every check: emits `Accepted`, takes, then rests or cancels.
    fn accept(
        &mut self,
        admitted: Admitted,
        book: &Book,
        book_len: u32,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) -> OrderId {
        let Admitted {
            request,
            price,
            tif,
            charges,
            take,
            live,
        } = admitted;
        let id = OrderId(self.next_order_id);
        self.next_order_id = self.next_order_id.saturating_add(1);
        self.stats.orders_placed = count_up(self.stats.orders_placed);
        let is_market = price.is_none();
        let market = request.market.clone();
        let mut open = OpenOrder::new(id, request, price, charges, now_ms);
        let rests_at_once = !take.takes() && !is_market && tif == Tif::Gtc;
        if rests_at_once {
            self.start_resting(&mut open, book, book_len, live);
        }
        let accepted = open.order.clone();
        self.orders.insert(id, open);
        self.emit(PaperEvent::Accepted { order: accepted }, now_ms, out);

        self.take(id, &market, take.levels, now_ms, out);

        if self.orders.contains_key(&id) {
            if is_market {
                self.close(id, PaperCancelReason::InsufficientVisibleDepth, now_ms, out);
            } else if tif == Tif::Ioc {
                self.close(id, PaperCancelReason::IocRemainder, now_ms, out);
            } else if !rests_at_once && let Some(mut open) = self.orders.remove(&id) {
                self.start_resting(&mut open, book, book_len, live);
                self.orders.insert(id, open);
            }
        }
        id
    }

    /// Rules 1 and 2: fills order `id` as taker at each level and remembers what it took.
    fn take(
        &mut self,
        id: OrderId,
        market: &MarketId,
        levels: Vec<TakeLevel>,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) {
        for level in levels {
            if let Some(state) = self.markets.get_mut(market) {
                for (venue, qty) in &level.from {
                    state.consume(*venue, *qty);
                }
            }
            let fill = PendingFill {
                id,
                price: level.price,
                qty: level.qty,
                trade_through: false,
            };
            self.fill(&fill, Liquidity::Taker, now_ms, out);
        }
    }

    /// Joins the deferred orders of `market` once `book` can be trusted: at a book reset (`reset`),
    /// or on any call while the market is live. An order that crosses the book takes first by rule
    /// 1, which needs a live market, so until then it stays deferred. Orders join in id order.
    fn activate(
        &mut self,
        market: &MarketId,
        book: &Book,
        reset: bool,
        now_ms: u64,
        out: &mut Vec<PaperEvent>,
    ) {
        let Some((live, book_len)) = self
            .markets
            .get(market)
            .map(|state| (state.is_live(), state.spec.book_len))
        else {
            return;
        };
        if !live && !reset {
            return;
        }
        let deferred: Vec<(OrderId, Side, Price, Qty)> = self
            .orders
            .values()
            .filter(|order| order.deferred)
            .filter_map(|order| {
                let (side, price) = order.rests_at(market)?;
                Some((order.id(), side, price, order.remaining()))
            })
            .collect();
        for (id, side, price, remaining) in deferred {
            let Some(state) = self.markets.get(market) else {
                return;
            };
            let take = plan(book, state, side, Some(price), remaining);
            if take.takes() {
                if !live {
                    continue;
                }
                // A taker fill is not an estimate.
                self.set_estimated(id, false, now_ms, out);
                self.take(id, market, take.levels, now_ms, out);
            }
            if let Some(mut open) = self.orders.remove(&id) {
                let before = open.order.estimated;
                self.start_resting(&mut open, book, book_len, true);
                let after = open.order.estimated;
                self.orders.insert(id, open);
                if before != after {
                    self.emit(
                        PaperEvent::EstimatedChanged {
                            order_id: id,
                            estimated: after,
                        },
                        now_ms,
                        out,
                    );
                }
            }
        }
    }

    /// Sets `estimated` of an open order and emits `EstimatedChanged` when it changes.
    fn set_estimated(&mut self, id: OrderId, estimated: bool, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let Some(open) = self.orders.get_mut(&id) else {
            return;
        };
        if open.order.estimated == estimated {
            return;
        }
        open.order.estimated = estimated;
        open.refresh_view();
        self.emit(
            PaperEvent::EstimatedChanged {
                order_id: id,
                estimated,
            },
            now_ms,
            out,
        );
    }

    /// Rules 4 and 5 for an order that starts to rest, or a deferred join when the market is not
    /// live.
    fn start_resting(&self, open: &mut OpenOrder, book: &Book, book_len: u32, live: bool) {
        if !live {
            open.defer();
            return;
        }
        let credit = match (open.price, self.markets.get(open.market())) {
            (Some(price), Some(state)) => state.credits.trade_at(open.side(), price),
            _ => Amount::ZERO,
        };
        open.join(book, book_len, credit);
    }

    /// A buy's reservation at the larger of the two fee rates, so that any mix of maker and taker
    /// fills stays inside it. `None` when the amounts do not fit.
    fn reservation(&self, price: Price, qty: Qty) -> Option<Amount> {
        let bps = self.config.taker_fee_bps.max(self.config.maker_fee_bps);
        if !fee_total_fits(price, qty, bps) {
            return None;
        }
        reservation(price, qty, bps)
    }

    fn free_cash(&self) -> Amount {
        sub_or_zero(self.cash, self.reserved_cash())
    }

    /// The position of a market minus the remaining quantity of its open sells.
    fn free_position(&self, market: &MarketId) -> Qty {
        let held = self
            .positions
            .get(market)
            .map_or(Qty::ZERO, |position| position.qty);
        let selling = self
            .orders
            .values()
            .filter(|order| order.market() == market && order.side() == Side::Ask)
            .fold(Qty::ZERO, |sum, order| {
                sum.checked_add(order.remaining()).unwrap_or(Qty::MAX)
            });
        held.checked_sub(selling).unwrap_or(Qty::ZERO)
    }

    // ---- fills ---------------------------------------------------------------------------------

    /// Applies one fill to cash, position, statistics and the order, then emits `Filled` and adds an
    /// equity point.
    ///
    /// A buy pays what [`BuyCharges::charge`] returns. A sell receives `price * qty / 10^8` rounded
    /// down, minus `ceil(notional * bps / 10 000)` on the exact notional, the fee never more than the
    /// proceeds.
    fn fill(&mut self, pending: &PendingFill, liquidity: Liquidity, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let Some(open) = self.orders.get_mut(&pending.id) else {
            return;
        };
        let qty = pending.qty.min(open.remaining());
        if qty.is_zero() {
            return;
        }
        let price = pending.price;
        let side = open.side();
        let market = open.market().clone();
        let bps = match liquidity {
            Liquidity::Maker => self.config.maker_fee_bps,
            Liquidity::Taker => self.config.taker_fee_bps,
        };
        // Nothing changes unless the whole fill applies, so the position is worked on in a copy and
        // a market gets a position only when a fill applies.
        let mut position = self
            .positions
            .get(&market)
            .cloned()
            .unwrap_or_else(|| Position::new(market.clone()));
        let basis = self.basis.get(&market).copied().unwrap_or(0);
        let (fee, new_basis) = match side {
            Side::Bid => {
                let mut charges = open.charges.clone();
                let Some((cost, fee)) = charges.charge(price, qty, bps) else {
                    return;
                };
                let Some(new_basis) = position.buy(basis, price, qty, fee) else {
                    return;
                };
                open.charges = charges;
                self.cash = sub_or_zero(self.cash, add_or_max(cost, fee));
                self.stats.volume_quote = add_or_max(self.stats.volume_quote, cost);
                (fee, new_basis)
            }
            Side::Ask => {
                let Some(proceeds) = quote_amount(price, qty, Rounding::Down) else {
                    return;
                };
                let fee = exact_product(price, qty)
                    .and_then(|product| fee_on_product(product, bps))
                    .unwrap_or(proceeds)
                    .min(proceeds);
                let Some((realized, new_basis)) = position.sell(basis, price, qty, fee) else {
                    return;
                };
                self.cash = add_or_max(self.cash, sub_or_zero(proceeds, fee));
                self.stats.volume_quote = add_or_max(self.stats.volume_quote, proceeds);
                self.stats.realized_pnl = self
                    .stats
                    .realized_pnl
                    .checked_add(realized)
                    .filter(|total| pnl_in_range(*total))
                    .unwrap_or(self.stats.realized_pnl);
                self.stats.closing_fills = count_up(self.stats.closing_fills);
                if realized > Notional::ZERO {
                    self.stats.winning_fills = count_up(self.stats.winning_fills);
                }
                (fee, new_basis)
            }
        };
        self.positions.insert(market.clone(), position);
        self.basis.insert(market.clone(), new_basis);
        self.stats.fills = count_up(self.stats.fills);
        self.stats.fees_paid = add_or_max(self.stats.fees_paid, fee);

        open.order.filled = open.order.filled.checked_add(qty).unwrap_or(Qty::MAX);
        open.order.remaining = open.order.remaining.checked_sub(qty).unwrap_or(Qty::ZERO);
        let done = open.order.remaining.is_zero();
        if done {
            open.order.status = PaperOrderStatus::Filled;
            open.queue = None;
        }
        open.refresh_view();
        let fill = PaperFill {
            order_id: pending.id,
            market,
            side,
            price,
            qty,
            fee,
            liquidity,
            trade_through: pending.trade_through,
            estimated: open.order.estimated,
            time_ms: now_ms,
        };
        let order = open.order.clone();
        if done {
            self.orders.remove(&pending.id);
        }
        self.emit(PaperEvent::Filled { fill, order }, now_ms, out);
        self.record_equity(now_ms);
    }

    /// Removes an open order and emits `Cancelled`. Its reservation goes with it.
    fn close(&mut self, id: OrderId, reason: PaperCancelReason, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let Some(mut open) = self.orders.remove(&id) else {
            return;
        };
        open.order.status = PaperOrderStatus::Cancelled;
        open.queue = None;
        open.refresh_view();
        self.emit(
            PaperEvent::Cancelled {
                order: open.order,
                reason,
            },
            now_ms,
            out,
        );
    }

    // ---- window, journal, equity ---------------------------------------------------------------

    /// Rule 5 for every open order of the market, and the queue views.
    fn check_window(&mut self, market: &MarketId, book: &Book, now_ms: u64, out: &mut Vec<PaperEvent>) {
        let Some(book_len) = self.markets.get(market).map(|state| state.spec.book_len) else {
            return;
        };
        let credits = self.markets.get(market).map(|state| &state.credits);
        let mut events = Vec::new();
        for order in self.orders.values_mut() {
            if order.deferred {
                continue;
            }
            let Some((side, price)) = order.rests_at(market) else {
                continue;
            };
            let inside = in_window(book, side, price, book_len);
            if inside == order.order.estimated {
                let credit = credits.map_or(Amount::ZERO, |credits| credits.trade_at(side, price));
                order.join(book, book_len, credit);
                events.push(PaperEvent::EstimatedChanged {
                    order_id: order.id(),
                    estimated: !inside,
                });
            } else {
                order.refresh_view();
            }
        }
        for event in events {
            self.emit(event, now_ms, out);
        }
    }

    /// Journals an event and hands it to the caller. Past `MAX_SEQ` the event is no longer
    /// journaled, so no seq is written twice and every snapshot stays one `restore` accepts.
    fn emit(&mut self, event: PaperEvent, now_ms: u64, out: &mut Vec<PaperEvent>) {
        if self.next_seq <= MAX_SEQ {
            self.journal.push(JournalEntry {
                seq: self.next_seq,
                time_ms: now_ms,
                event: event.clone(),
            });
            self.next_seq = self.next_seq.saturating_add(1);
        }
        out.push(event);
    }

    fn record_equity(&mut self, now_ms: u64) {
        let equity = self.equity();
        self.curve.push(EquityPoint {
            time_ms: now_ms,
            equity,
        });
        self.peak = self.peak.max(equity);
        let drawdown = sub_or_zero(self.peak, equity);
        self.stats.max_drawdown = self.stats.max_drawdown.max(drawdown);
    }
}

/// Times above 2^53 - 1 would make the snapshot fail to encode.
fn clamp_time(now_ms: u64) -> u64 {
    now_ms.min(MAX_SAFE)
}

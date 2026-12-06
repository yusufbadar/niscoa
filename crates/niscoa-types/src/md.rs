//! Market data: the values a feed produces and a book, a paper engine and a web client consume.
//!
//! The types are venue-neutral. `niscoa-feed` builds them from Bitfinex frames, `niscoa-node` builds
//! them for devnet markets, and `niscoa-book` and `niscoa-paper` read them without knowing which of
//! the two they came from. A stream for one market is a sequence of [`MarketEvent`]s.
//!
//! One market can have several streams: a book, trades, a ticker, and candles in one or more
//! timeframes. The book, the trades and each candle timeframe start with a snapshot event
//! ([`MarketEvent::BookSnapshot`], [`MarketEvent::TradeSnapshot`], [`MarketEvent::CandleSnapshot`])
//! that carries what already existed, and continue with separate events for what happens afterwards,
//! so a consumer can always tell the two apart. The market has a single [`FeedState`], which says how
//! far its data can be trusted; its documentation states which stream the state describes and where a
//! [`MarketEvent::Status`] sits among the other events.
//!
//! # JSON
//!
//! JSON is the contract with other processes and with TypeScript, and the shapes are fixed:
//!
//! - Field names are `camelCase` (`takerSide`, `openTimeMs`, `volume24h`).
//! - [`MarketEvent`] and [`L3Delta`] are objects with a `"type"` field that names the variant in
//!   `snake_case` (`"book_snapshot"`, `"set"`). The other fields of the variant sit beside it.
//! - Prices, quantities and volumes are decimal strings, as everywhere in this crate. Order ids, trade
//!   ids and sequence numbers are decimal strings as well, in digits only.
//! - Times are JSON numbers: whole milliseconds since the Unix epoch, at most 2^53 - 1
//!   ([`MAX_SAFE_INTEGER`](crate::wire::MAX_SAFE_INTEGER)). Writing or reading a larger time is an
//!   error. Basis points and the book depth are JSON numbers too.
//! - Words are lower case: `"buy"` / `"sell"`, `"1m"` .. `"1w"`, `"live"`.
//! - An optional field with no value is written as `null`. A reader also accepts its absence, and
//!   ignores fields it does not know.
//!
//! ```
//! use niscoa_types::md::{FeedState, MarketEvent};
//!
//! let event = MarketEvent::Status {
//!     market: "BTC-USD".parse().unwrap(),
//!     state: FeedState::Resyncing,
//!     reason: Some("checksum_mismatch".into()),
//! };
//! let json = r#"{"type":"status","market":"BTC-USD","state":"resyncing","reason":"checksum_mismatch"}"#;
//! assert_eq!(serde_json::to_string(&event).unwrap(), json);
//! assert_eq!(serde_json::from_str::<MarketEvent>(json).unwrap(), event);
//! ```
//!
//! # Binary formats
//!
//! [`L3Order`], [`BookMeta`], [`Trade`], [`Ticker`], [`Candle`] and [`FeedState`] also work with a
//! binary serde format, where numbers are raw integers and enums are variant indices. [`MarketEvent`]
//! and [`L3Delta`] do not: a value with its tag inside the object can only be read back by a
//! self-describing format (JSON, JavaScript objects), and postcard is not one. Store events as JSON.
//!
//! # From venue numbers to these types
//!
//! Order and trade prices and quantities are read exactly, with [`Price::parse`] and
//! [`Qty::parse_signed`](crate::Qty::parse_signed); a token that does not fit the scale is an error
//! for the caller to act on, never something to round. Volumes are totals a venue computes in floating
//! point and may carry more decimals than the scale holds; read those with
//! [`Amount::parse_rounded`]. No step needs a float.
//!
//! ```
//! use niscoa_types::md::{L3Delta, L3Order};
//! use niscoa_types::{OrderId, Price, Qty, Side};
//!
//! // A Bitfinex raw-book entry, `[250730916181,43799,-0.08760772]`: a negative amount is an ask.
//! let (id, price, amount) = (250_730_916_181, "43799", "-0.08760772");
//! let (negative, qty) = Qty::parse_signed(amount)?;
//! assert!(!qty.is_zero()); // an amount of zero has no side: a feed treats it as a malformed entry
//! let side = if negative { Side::Ask } else { Side::Bid };
//! let delta = L3Delta::Set(L3Order { id: OrderId(id), side, price: Price::parse(price)?, qty });
//! assert_eq!(
//!     serde_json::to_string(&delta).unwrap(),
//!     r#"{"type":"set","id":"250730916181","side":"sell","price":"43799","qty":"0.08760772"}"#,
//! );
//! # Ok::<(), niscoa_types::FixedError>(())
//! ```

use serde::{Deserialize, Serialize};

use crate::fixed::{Amount, Price, Qty};
use crate::ids::{MarketId, OrderId};
use crate::market::{Side, Timeframe};

/// One resting order in a level-3 (order by order) book.
///
/// JSON: `{"id":"250730916188","side":"buy","price":"43770","qty":"0.14024627"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct L3Order {
    /// The source's id for the order, unique within one book.
    pub id: OrderId,
    /// Which side of the book the order rests on.
    pub side: Side,
    /// The order's limit price.
    pub price: Price,
    /// The quantity resting in the book.
    pub qty: Qty,
}

/// One change to a level-3 book.
///
/// JSON is an object tagged with `"type"`:
///
/// - `{"type":"set","id":"250730916181","side":"sell","price":"43799","qty":"0.08760772"}`
/// - `{"type":"remove","id":"250730915814","side":"buy"}`
///
/// The tag limits this type to self-describing formats such as JSON; see the
/// [module documentation](self#binary-formats).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum L3Delta {
    /// The order with this id now has this side, price and quantity.
    ///
    /// It is an addition when the book does not hold the id and a change when it does. Sources such as
    /// Bitfinex send one message for both, so telling them apart is the book's job. A change may move
    /// the order to another price.
    Set(L3Order),
    /// The order with this id is no longer in the book.
    ///
    /// The cause is not known: the order may have been cancelled, filled, or pushed out of the window
    /// of orders the source publishes.
    Remove {
        /// The id of the order that left.
        id: OrderId,
        /// The side it rested on, as the source reports it.
        side: Side,
    },
}

/// What a source says about one book snapshot or one batch of book changes.
///
/// Every field is optional because sources differ in what they provide; `BookMeta::default()` knows
/// nothing.
///
/// JSON: `{"seq":"7","venueTimeMs":1796509872157,"recvTimeMs":1796509872201,"verified":true}`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookMeta {
    /// The source's sequence number for this message, when it numbers them.
    ///
    /// What the numbers count is up to the source. Bitfinex numbers every message on a connection
    /// across all of its channels, so the values one market sees have gaps; continuity is for the
    /// producer to check before it emits anything. A decimal string in JSON.
    #[serde(default, with = "crate::wire::option_u64_text")]
    pub seq: Option<u64>,
    /// When the source stamped the message, in milliseconds since the Unix epoch.
    #[serde(default, with = "crate::wire::option_u64_number")]
    pub venue_time_ms: Option<u64>,
    /// When the receiving process read the message, in milliseconds since the Unix epoch, on its own
    /// clock. `None` when the producer and the source are the same process.
    #[serde(default, with = "crate::wire::option_u64_number")]
    pub recv_time_ms: Option<u64>,
    /// Whether the book this message belongs to has been checked against the source's checksum.
    ///
    /// - `Some(true)`: since the last snapshot of this book the producer has compared at least one
    ///   checksum from the source with its own state, and every one compared has matched.
    /// - `Some(false)`: the producer checks checksums, but none has covered this book since its last
    ///   snapshot.
    /// - `None`: the source sends no checksum, or the producer does not check it.
    ///
    /// A mismatch is never reported here. The producer drops the book and reports
    /// [`FeedState::Resyncing`], followed by a new snapshot.
    pub verified: Option<bool>,
}

/// One executed trade.
///
/// JSON:
/// `{"id":"2026653341","timeMs":1796509872009,"price":"43788","qty":"0.00113109","takerSide":"buy"}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade {
    /// The source's id for the trade, unique within one market. It is the key for merging a
    /// [`MarketEvent::TradeSnapshot`] into trades a consumer already holds. Ids are not promised to
    /// rise with time. A decimal string in JSON.
    #[serde(with = "crate::wire::u64_text")]
    pub id: u64,
    /// When the trade happened according to the source, in milliseconds since the Unix epoch.
    #[serde(with = "crate::wire::u64_number")]
    pub time_ms: u64,
    /// The price the trade executed at.
    pub price: Price,
    /// The quantity traded. Never negative: the direction is in `taker_side`.
    pub qty: Qty,
    /// The side of the order that took liquidity. [`Side::Bid`] means the taker bought.
    pub taker_side: Side,
}

/// A market's headline numbers: the best bid and ask, the last trade price, and the figures of the
/// last 24 hours.
///
/// JSON: `{"bid":"43801","ask":"43826","last":"43801","volume24h":"8546.80672249","high24h":"47515",`
/// `"low24h":"41310","change24h":"-3714","change24hBps":-782}`.
///
/// Only `volume_24h` is always a number. Every other figure is `None`, `null` in JSON, when the market
/// has nothing to report for it. A producer never fills such a gap with zero, and a consumer shows a
/// missing figure as missing, not as a price of zero. A market in which orders rest on both sides and
/// nobody has traded yet, as on a new devnet, is
///
/// ```json
/// {"bid":"0.995","ask":"1.005","last":null,"volume24h":"0","high24h":null,"low24h":null,"change24h":null,"change24hBps":null}
/// ```
///
/// What a producer that computes the figures itself reports, following the field definitions below:
///
/// | The market | `last` | `high_24h`, `low_24h` | `volume_24h` | `change_24h`, `change_24h_bps` |
/// |---|---|---|---|---|
/// | has never traded | `None` | `None` | zero | `None` |
/// | first traded less than 24 hours ago | known | known | above zero | `None` |
/// | last traded more than 24 hours ago | known | `None` | zero | zero |
/// | traded both before and within the last 24 hours | known | known | above zero | known |
///
/// A producer that reads a venue's own ticker, as `niscoa-feed` does with Bitfinex, passes on the
/// venue's figures as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ticker {
    /// The best bid price, or `None` when there is no bid.
    pub bid: Option<Price>,
    /// The best ask price, or `None` when there is no ask.
    pub ask: Option<Price>,
    /// The price of the most recent trade, however long ago it happened. `None` when the market has
    /// never traded.
    pub last: Option<Price>,
    /// The quantity of the base asset traded in the last 24 hours. Zero when nothing traded.
    ///
    /// An [`Amount`], not a [`Qty`]: a day's volume in a low-priced asset can pass the largest `Qty`
    /// (about 1.8e11 units). A source that sums in floating point makes this a rounded figure.
    pub volume_24h: Amount,
    /// The highest trade price in the last 24 hours. `None` when no trade happened in that time.
    pub high_24h: Option<Price>,
    /// The lowest trade price in the last 24 hours. `None` when no trade happened in that time.
    pub low_24h: Option<Price>,
    /// `last` minus the reference price, in quote units. Negative when the price fell, zero when it
    /// has not moved.
    ///
    /// The reference price is what `last` was 24 hours ago: the price of the most recent trade that
    /// is at least that old. `None` when there is no such trade, because the market has never traded
    /// or first traded less than 24 hours ago; there is then nothing to compare with.
    pub change_24h: Option<Price>,
    /// The same change as a proportion of the reference price, in basis points (hundredths of a
    /// percent): `-782` is a fall of 7.82%.
    ///
    /// `None` whenever `change_24h` is `None`, and when the reference price is zero. The producer
    /// rounds to a whole basis point and clamps a move beyond the `i32` range. A venue that reports
    /// the change as a fraction is read with [`parse_fixed_rounded`](crate::parse_fixed_rounded) at
    /// scale 4. A JSON number.
    pub change_24h_bps: Option<i32>,
}

/// One candle: open, high, low and close prices and the volume of one interval.
///
/// JSON: `{"openTimeMs":1796509860000,"timeframe":"1m","open":"43806","high":"43810","low":"43781",`
/// `"close":"43788","volume":"0.06831744"}`.
///
/// The type does not check that `low` is the lowest and `high` the highest of the four prices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candle {
    /// When the candle's interval starts, in milliseconds since the Unix epoch. Together with
    /// `timeframe` it identifies the candle within a market.
    #[serde(with = "crate::wire::u64_number")]
    pub open_time_ms: u64,
    /// The length of the interval.
    pub timeframe: Timeframe,
    /// The price of the first trade in the interval.
    pub open: Price,
    /// The highest trade price in the interval.
    pub high: Price,
    /// The lowest trade price in the interval.
    pub low: Price,
    /// The price of the last trade in the interval so far.
    pub close: Price,
    /// The quantity of the base asset traded in the interval so far.
    ///
    /// An [`Amount`] for the reason given on [`Ticker::volume_24h`], and a rounded figure when the
    /// source sums in floating point.
    pub volume: Amount,
}

/// How far the data for one market can be trusted right now.
///
/// JSON is the variant name in lower case: `"connecting"`, `"subscribing"`, `"live"`, `"resyncing"`,
/// `"stale"`, `"closed"`.
///
/// A market has one state, however many streams it has: a book, trades, a ticker, and candles in one
/// or more timeframes. The producer sets the state and reports every change with a
/// [`MarketEvent::Status`]. Until the first one arrives, a market is not `Live`.
///
/// # What the state covers
///
/// - **A market with a book stream:** the state is the state of the book stream. That is the
///   connection that carries the book ([`Connecting`](Self::Connecting), [`Stale`](Self::Stale),
///   [`Closed`](Self::Closed)) and the book itself ([`Subscribing`](Self::Subscribing),
///   [`Resyncing`](Self::Resyncing), [`Live`](Self::Live)).
/// - **Trade, ticker and candle streams have no state of their own.** Starting or ending one, for
///   example another candle timeframe, never changes the state of a market that has a book stream.
///   Their data announces itself: a [`MarketEvent::TradeSnapshot`] or a
///   [`MarketEvent::CandleSnapshot`] when such a stream starts or restarts, and the first
///   [`MarketEvent::Ticker`].
/// - **A market without a book stream**, such as a watchlist entry that has only a ticker: the state
///   describes its streams together. It is `Subscribing` until the first data event of any of them
///   and `Live` after it, whichever of them start or end later, and it is never `Resyncing`. When a
///   book stream is added, the state becomes the book's: `Subscribing` until that book's snapshot
///   has arrived. When a book stream ends and other streams remain, the state stays as it is and
///   describes those from then on.
///
/// # Where a `Status` sits among the other events
///
/// - `Live` comes after the data that justifies it, never before. For a market with a book stream
///   the producer sends the [`MarketEvent::BookSnapshot`] first and the `Status` with `Live` after
///   it. From that `Status` until the next one, the book a consumer has built from the snapshot and
///   the batches after it is the source's book.
/// - Any other state comes before whatever follows from it. From a `Status` with `Connecting`,
///   `Subscribing` or `Resyncing` onwards the book a consumer holds for the market is void; the next
///   `BookSnapshot` replaces it and `Live` follows that snapshot.
/// - `Live` after `Stale` with no `BookSnapshot` between them means that nothing was missed: the
///   book the consumer holds is still good.
/// - No order is promised between a `Status` and the events of the trade, ticker and candle streams.
///   [`MarketEvent::Trade`] events arrive whenever the connection delivers them, whether or not the
///   book is usable at that moment.
///
/// The events of one market with a book stream, from its start through one resynchronisation:
///
/// ```text
/// status          subscribing
/// book_snapshot
/// status          live          the book is usable from here
/// book_batch
/// book_batch
/// status          resyncing     the book is void from here
/// book_snapshot
/// status          live          usable again
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedState {
    /// There is no connection to the source: one is being opened, or a retry is pending.
    Connecting,
    /// The connection is up and the market has been requested, but the data that makes it usable has
    /// not arrived: the book's snapshot when the market has a book stream, otherwise the first data
    /// event of any of its streams.
    Subscribing,
    /// The market's data is current. With a book stream: the book has had its snapshot and every
    /// change since. Without one: data has arrived and the connection is healthy.
    Live,
    /// The book held for this market was thrown away, for example after a checksum mismatch, and a
    /// fresh one has been requested over the same connection. The book is unusable until the next
    /// [`MarketEvent::BookSnapshot`]; the market's other streams carry on. Only a market with a book
    /// stream is ever in this state.
    Resyncing,
    /// The connection is up but the data may be out of date: nothing has arrived for too long, or the
    /// source has announced maintenance. A book is kept, not thrown away.
    Stale,
    /// The streams the state describes have ended and will not resume by themselves.
    Closed,
}

/// One message in the market-data stream of one market.
///
/// JSON is an object tagged with `"type"`, with the market beside it. One example of each variant:
///
/// ```json
/// {"type":"book_snapshot","market":"BTC-USD","meta":{…},"depth":25,"orders":[{…},{…}]}
/// {"type":"book_batch","market":"BTC-USD","meta":{…},"deltas":[{"type":"remove",…},{"type":"set",…}]}
/// {"type":"trade","market":"BTC-USD","trade":{…}}
/// {"type":"trade_snapshot","market":"BTC-USD","trades":[{…},{…}]}
/// {"type":"ticker","market":"BTC-USD","ticker":{…}}
/// {"type":"candle","market":"BTC-USD","candle":{…}}
/// {"type":"candle_snapshot","market":"BTC-USD","timeframe":"1m","candles":[{…},{…}]}
/// {"type":"status","market":"BTC-USD","state":"resyncing","reason":"checksum_mismatch"}
/// ```
///
/// The nested objects are [`BookMeta`], [`L3Order`], [`L3Delta`], [`Trade`], [`Ticker`] and
/// [`Candle`]. The tag limits this type to self-describing formats such as JSON; see the
/// [module documentation](self#binary-formats).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum MarketEvent {
    /// The whole book as the source shows it. It replaces whatever the consumer held for the market.
    ///
    /// When the market is not [`FeedState::Live`], a [`Status`](Self::Status) with `Live` follows the
    /// snapshot, and the book counts as usable from that `Status` on.
    BookSnapshot {
        /// The market the book belongs to.
        market: MarketId,
        /// What the source says about this snapshot.
        meta: BookMeta,
        /// The most orders per side the source keeps in this book, when it publishes only a window of
        /// the best ones (the `len` of a Bitfinex raw book). `None` when the source sends every order.
        ///
        /// Inside a window a [`L3Delta::Remove`] can also mean the order was pushed out by better
        /// ones, and an order can return later.
        depth: Option<u32>,
        /// Every order the source shows. Orders that share a side and a price keep the order the
        /// source listed them in; a book takes that as queue order, earliest in the list first.
        orders: Vec<L3Order>,
    },
    /// Changes to the book that belong together. A consumer applies all of them before it reads the
    /// book: partway through a batch the book can be in a state the source's book was never in.
    BookBatch {
        /// The market the book belongs to.
        market: MarketId,
        /// What the source says about this batch.
        meta: BookMeta,
        /// The changes, in the order to apply them.
        deltas: Vec<L3Delta>,
    },
    /// A trade has just happened: a new print, which a tape appends and a paper engine may act on.
    ///
    /// The producer sends each trade as this event at most once, in the order the source reported
    /// them, and never sends one it has already delivered in a
    /// [`TradeSnapshot`](Self::TradeSnapshot). A consumer needs no de-duplication of its own for
    /// these events.
    Trade {
        /// The market the trade happened in.
        market: MarketId,
        /// The trade.
        trade: Trade,
    },
    /// Trades that had already happened when the trade stream of the market started or restarted:
    /// history for a tape, never new prints.
    ///
    /// The producer sends one when the trade stream starts and one after every reconnection. A later
    /// one can repeat trades the consumer already has, from an earlier snapshot or from
    /// [`Trade`](Self::Trade) events, and can hold trades that happened while the stream was down. A
    /// consumer merges it into its tape by [`Trade::id`], or replaces the tape with it.
    ///
    /// A consumer that acts on trades as they happen, such as a paper engine that fills orders against
    /// prints, does not act on these: no trade in a snapshot advances a queue or fills an order,
    /// including an order that rested while the stream was down.
    TradeSnapshot {
        /// The market the trades happened in.
        market: MarketId,
        /// The trades, oldest first. Empty when the source has no history for the market.
        trades: Vec<Trade>,
    },
    /// The market's headline numbers changed.
    Ticker {
        /// The market the numbers describe.
        market: MarketId,
        /// The current numbers. They replace the previous ticker as a whole.
        ticker: Ticker,
    },
    /// One candle changed or opened. It replaces the candle with the same timeframe and open time, or
    /// is new.
    Candle {
        /// The market the candle belongs to.
        market: MarketId,
        /// The candle as it stands now.
        candle: Candle,
    },
    /// Candle history for one timeframe. It replaces whatever the consumer held for that market and
    /// timeframe.
    CandleSnapshot {
        /// The market the candles belong to.
        market: MarketId,
        /// The timeframe of every candle in `candles`. Stated here as well so that an empty history
        /// still says what it answers.
        timeframe: Timeframe,
        /// The candles, oldest first.
        candles: Vec<Candle>,
    },
    /// The state of this market changed. A market has one state, not one per stream; [`FeedState`]
    /// says which stream it describes and where this event sits relative to a
    /// [`BookSnapshot`](Self::BookSnapshot).
    Status {
        /// The market the state applies to.
        market: MarketId,
        /// The new state.
        state: FeedState,
        /// A short reason for people, such as `checksum_mismatch`, for a log line or a status
        /// tooltip. The wording is not stable: programs act on `state`, not on this text.
        reason: Option<String>,
    },
}

impl MarketEvent {
    /// The market this event belongs to.
    #[must_use]
    pub const fn market(&self) -> &MarketId {
        match self {
            Self::BookSnapshot { market, .. }
            | Self::BookBatch { market, .. }
            | Self::Trade { market, .. }
            | Self::TradeSnapshot { market, .. }
            | Self::Ticker { market, .. }
            | Self::Candle { market, .. }
            | Self::CandleSnapshot { market, .. }
            | Self::Status { market, .. } => market,
        }
    }
}

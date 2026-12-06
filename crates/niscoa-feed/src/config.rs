//! Configuration, subscriptions, the output buffer and the errors of the public API.

use niscoa_types::md::MarketEvent;
use niscoa_types::{MarketId, Timeframe};

/// Tunables of one session. Times are in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionConfig {
    /// Orders per side of each raw book: 1, 25, 100 or 250. Any other value is raised to the next of
    /// these, and values above 250 become 250.
    pub book_len: u16,
    /// Send a ping when nothing was sent for this long. Values below 1 000 become 1 000.
    pub ping_ms: u64,
    /// Treat the connection as stalled when no frame arrived for this long. Values below 1 000
    /// become 1 000.
    pub stall_ms: u64,
    /// First reconnect delay. Zero becomes 1.
    pub backoff_min_ms: u64,
    /// Largest reconnect delay. Values below `backoff_min_ms` become `backoff_min_ms`.
    pub backoff_max_ms: u64,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            book_len: 250,
            ping_ms: 20_000,
            stall_ms: 30_000,
            backoff_min_ms: 1_000,
            backoff_max_ms: 30_000,
        }
    }
}

impl SessionConfig {
    /// The book length Bitfinex accepts that is closest to `book_len` from above.
    pub(crate) fn normalized_book_len(&self) -> u16 {
        match self.book_len {
            0 | 1 => 1,
            2..=25 => 25,
            26..=100 => 100,
            _ => 250,
        }
    }
}

/// One stream of a market.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Channel {
    /// The raw (order by order) book.
    Book,
    /// Executed trades.
    Trades,
    /// The ticker.
    Ticker,
    /// Candles of one timeframe.
    Candles(Timeframe),
}

/// A request for one stream of one market.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Subscription {
    /// The market the events are labelled with.
    pub market: MarketId,
    /// The symbol as Bitfinex writes it: `tBTCUSD`, `tDOGE:USD`.
    pub symbol: String,
    /// The stream.
    pub channel: Channel,
}

/// What one call into the session produced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Text frames to write to the socket, in order.
    pub send: Vec<String>,
    /// Market events, in order.
    pub events: Vec<MarketEvent>,
}

/// Why `subscribe` or `unsubscribe` refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, thiserror::Error)]
pub enum FeedError {
    /// The session already holds [`MAX_SUBSCRIPTIONS`](crate::MAX_SUBSCRIPTIONS) subscriptions.
    #[error("subscription limit reached")]
    SubscriptionLimit,
    /// The market already has this channel, or another market already uses this symbol and channel.
    #[error("already subscribed")]
    AlreadySubscribed,
    /// The market does not have this channel.
    #[error("not subscribed")]
    NotSubscribed,
    /// The symbol is not a Bitfinex trading symbol.
    #[error("invalid symbol")]
    InvalidSymbol,
}

/// A trading symbol: `t` followed by upper-case letters and digits, with at most one colon between
/// two non-empty codes.
pub(crate) fn is_valid_symbol(symbol: &str) -> bool {
    let Some(codes) = symbol.strip_prefix('t') else {
        return false;
    };
    if codes.len() > 32 {
        return false;
    }
    let code_ok =
        |code: &str| !code.is_empty() && code.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    match codes.split_once(':') {
        Some((base, quote)) => code_ok(base) && code_ok(quote),
        None => code_ok(codes),
    }
}

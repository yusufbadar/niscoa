//! Bitfinex WebSocket v2 public market data as a sans-I/O state machine.
//!
//! The caller owns the socket. Text frames and the time go into a [`BitfinexSession`]. Text frames
//! to send and [`MarketEvent`](niscoa_types::md::MarketEvent)s come out in an [`Output`]. The
//! default build opens no socket, spawns no task and reads no clock, and it compiles for
//! `wasm32-unknown-unknown`. The `native` feature adds a tokio runner in [`native`].
//!
//! Prices and amounts are read from the raw JSON tokens, never through a float.
#![forbid(unsafe_code)]

mod book;
mod candles;
mod checksum;
mod config;
mod mirror;
mod session;
mod ticker;
mod trades;
mod wire;

#[cfg(feature = "native")]
pub mod native;

pub use checksum::raw_book_checksum;
pub use config::{Channel, FeedError, Output, SessionConfig, Subscription};
pub use session::BitfinexSession;

/// The public Bitfinex WebSocket v2 endpoint.
pub const BITFINEX_WS_URL: &str = "wss://api-pub.bitfinex.com/ws/2";

/// TIMESTAMP 32768 + SEQ_ALL 65536 + OB_CHECKSUM 131072 + BULK_UPDATES 536870912.
pub const CONF_FLAGS: u32 = 537_100_288;

/// The most subscriptions one session holds.
pub const MAX_SUBSCRIPTIONS: usize = 25;

/// The longest text frame the session reads, in bytes: 2 MiB.
///
/// The largest frame the session accepts is a raw-book snapshot of 10 000 orders (the most one book
/// holds). With 20-digit ids and price and amount tokens at the 64-byte cap, that is about 1.5 MiB.
/// A real venue frame is tens of KiB: 250 orders per side of short tokens. `on_text` drops a longer
/// frame unread, as it drops any frame it cannot parse, and the native runner refuses the message
/// at the socket. A transport SHOULD refuse a longer message before copying it.
pub const MAX_FRAME_BYTES: usize = 2 << 20;

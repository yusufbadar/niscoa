//! Niscoa paper account: queue-aware simulated fills, positions, P&L, journal and statistics.
//!
//! [`PaperAccount`] simulates one account against live L3 books that the caller keeps with
//! `niscoa-book`. The account reads a [`Book`](niscoa_book::Book) and never changes it. Time enters as
//! `now_ms`. Every fill is an estimate: the model does not know the venue's true time priority inside
//! a level, hidden orders, or anything outside the window of orders the feed delivers.
//!
//! The caller drives the account from the market-data stream of each market:
//!
//! | Event | Call |
//! |---|---|
//! | `BookSnapshot` | apply it to the book, then [`PaperAccount::on_book_reset`] |
//! | `BookBatch` | apply it to the book, then [`PaperAccount::on_book_changes`] with the changes |
//! | `Trade` | [`PaperAccount::on_trade`] |
//! | `TradeSnapshot` | nothing: snapshot trades never fill (fill rule 12) |
//! | `Status` | [`PaperAccount::on_state`] |
//! | a timer, about once a second | [`PaperAccount::on_time`] |
//!
//! Amounts are exact integers at the scale of `niscoa-types`. No floating point is used.
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

mod account;
mod config;
mod credits;
mod events;
mod hash;
mod journal;
mod market;
mod money;
mod orders;
mod positions;
mod price;
mod queue;
mod snapshot;
mod stats;
mod taking;
mod wire;

pub use account::PaperAccount;
pub use config::{PaperConfig, PaperMarket};
pub use credits::CREDIT_TTL_MS;
pub use events::{
    Liquidity, PaperCancelReason, PaperEvent, PaperFill, PaperOrder, PaperOrderRequest, PaperOrderStatus,
    PaperReject,
};
pub use journal::{JOURNAL_CAPACITY, JournalEntry};
pub use positions::Position;
pub use snapshot::{PaperError, PaperSnapshot, SNAPSHOT_VERSION};
pub use stats::{EQUITY_CURVE_CAPACITY, EQUITY_INTERVAL_MS, EquityPoint, PaperStats};

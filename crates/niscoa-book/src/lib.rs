//! Niscoa L3 order book and matching engine.
//!
//! [`Book`] holds a level-3 (order by order) book. In the browser it mirrors a Bitfinex raw book from
//! [`L3Delta`](niscoa_types::md::L3Delta)s. [`MatchingBook`] wraps a book with price-time matching for
//! a devnet market on the node.
//!
//! The crate knows no accounts, venues or clocks, does no I/O and uses no floating point.
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

mod book;
mod depth;
mod error;
mod hash;
mod level;
mod matching;
mod slab;
mod views;

pub use book::{Book, BookChange};
pub use depth::DepthLevel;
pub use error::{BookError, CancelError};
pub use level::LevelView;
pub use matching::{CancelReason, MatchEvent, MatchFill, MatchingBook, NewOrder, RejectReason};
pub use views::QueuePosition;
